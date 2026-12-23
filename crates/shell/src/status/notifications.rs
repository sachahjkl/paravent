//! The notifications of this session (QML `NotificationHistory`, `NotificationIcon`,
//! `NotificationPanel`), and Hokum's Do not disturb.
//!
//! Hokum draws the notifications and keeps live default actions. `busctl` watches the `Notify` calls
//! programs make on the session bus and prints each one as a line of JSON. Notifications that
//! only show a level (volume, brightness: the `x-canonical-private-synchronous` or
//! `x-dunst-stack-tag` hints) and the transient ones stay out of the list. The list is kept in
//! `$XDG_STATE_HOME/paravent/notifications.json`, so it outlives a restart of the shell
//! and a new session.

use super::{
    Panel, bar_cell, bar_picture, body_text, footer, icon_width, is_open, one_line, panel_link,
    panel_popup, small_text,
};
use crate::paths::{asset, state_dir};
use crate::theme::{Align, item_radius, scheme, theme};
use crate::ui::{
    MenuLine, bar_menu_options, cp_check, font, popup_menu, resolved_icon, themed_scroll,
    vertical_gradient,
};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SendError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zbus::blocking::{Connection, connection::Builder};

/// How many notifications the list keeps.
const KEEP: usize = 100;
/// The longest the list grows before it scrolls.
const LIST_HEIGHT: f32 = 380.0;
/// The red count on the bell: its gradient and its outline (QML).
const COUNT_TOP: Color = rgb(0xf46a5e);
const COUNT_BOTTOM: Color = rgb(0xc4271b);
const COUNT_OUTLINE: Color = rgba(0x00000080);
const COUNT_SIZE: f32 = 9.0;
/// A notification's text shows at most this many lines.
const BODY_LINES: f32 = 3.0;

/// A notification as the list keeps it.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: u64,
    app: String,
    desktop_entry: String,
    icon: String,
    summary: String,
    body: String,
    critical: bool,
    /// When it came, in milliseconds since 1970.
    time: i64,
    action: Option<ActionKey>,
}

impl Entry {
    fn from_notify(message: &Value, data: &[Value]) -> Option<Self> {
        let hints = data.get(6)?;
        if hints.pointer("/transient/data") == Some(&Value::Bool(true))
            || hints.get("x-canonical-private-synchronous").is_some()
            || hints.get("x-dunst-stack-tag").is_some()
        {
            return None;
        }
        let s = |i: usize| data[i].as_str().unwrap_or("").to_owned();
        let summary = s(3);
        let body = strip_markup(data[4].as_str().unwrap_or(""));
        if summary.is_empty() && body.is_empty() {
            return None;
        }
        // busctl prints each hint variant as its D-Bus type and value.
        let critical = hints.pointer("/urgency/type").and_then(Value::as_str) == Some("y")
            && hints.pointer("/urgency/data").and_then(Value::as_u64) == Some(2);
        Some(Self {
            id: next_id(),
            app: s(0),
            desktop_entry: hints
                .pointer("/desktop-entry/data")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            icon: s(2),
            summary,
            body,
            critical,
            time: now_ms(),
            action: ActionKey::from_notify(message, &data[5]),
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let time = v.get("time")?.as_f64()? as i64;
        Some(Self {
            id: next_id(),
            app: s("app"),
            desktop_entry: s("desktop_entry"),
            icon: s("icon"),
            summary: s("summary"),
            body: s("body"),
            critical: v.get("critical").and_then(Value::as_bool).unwrap_or(false),
            time,
            action: None,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "app": self.app,
            "desktop_entry": self.desktop_entry,
            "icon": self.icon,
            "summary": self.summary,
            "body": self.body,
            "critical": self.critical,
            "time": self.time,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ActionKey {
    sender: String,
    cookie: u32,
}

impl ActionKey {
    fn from_notify(message: &Value, actions: &Value) -> Option<Self> {
        let has_default = actions
            .as_array()?
            .as_chunks::<2>()
            .0
            .iter()
            .any(|[key, label]| key.as_str() == Some("default") && label.is_string());
        if !has_default {
            return None;
        }
        let sender = message.get("sender")?.as_str()?;
        let cookie = u32::try_from(message.get("cookie")?.as_u64()?).ok()?;
        (sender.starts_with(':') && cookie != 0).then(|| Self {
            sender: sender.to_owned(),
            cookie,
        })
    }

    fn request(&self, bus: &Connection, activate: bool) -> zbus::Result<bool> {
        bus.call_method(
            Some("org.freedesktop.Notifications"),
            "/app/hokum/Daemon",
            Some("app.hokum.Daemon"),
            "HistoryAction",
            &(self.sender.as_str(), self.cookie, activate),
        )?
        .body()
        .deserialize()
    }
}

struct WindowIdentity {
    app: String,
    desktop_entry: String,
}

enum ActionRequest {
    Open {
        key: ActionKey,
        window: WindowIdentity,
    },
    Dismiss(Vec<ActionKey>),
}

/// The list, newest first; how many came since the panel was last opened; Do not disturb.
#[derive(Clone, Copy)]
struct History {
    entries: Signal<Vec<Entry>>,
    unread: Signal<u32>,
    do_not_disturb: Signal<bool>,
    presenting: Signal<bool>,
    transition: Signal<bool>,
    presentation_error: Signal<String>,
}

/// How long the list stays unchanged before it is written: a burst of notifications makes one
/// write.
const SAVE_DELAY: Duration = Duration::from_millis(300);

thread_local! {
    static HISTORY: Cell<Option<History>> = const { Cell::new(None) };
    static ACTION_REQUESTS: RefCell<Option<Sender<ActionRequest>>> = const { RefCell::new(None) };
    static END_PRESENTATION: RefCell<Option<Sender<()>>> = const { RefCell::new(None) };
    /// The file has been read: until then, nothing is written over it.
    static LOADED: Cell<bool> = const { Cell::new(false) };
    /// Before the file has been read: (Clear all was chosen, the panel was opened).
    static EARLY: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    /// The write waiting for the list to stay unchanged.
    static PENDING_SAVE: RefCell<Option<Timeout>> = const { RefCell::new(None) };
    /// The line to the thread that writes the file, made at the first write.
    static WRITER: RefCell<Option<Sender<Saved>>> = const { RefCell::new(None) };
}

fn next_id() -> u64 {
    // The file reader and the UI thread both create cards.
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn file() -> std::path::PathBuf {
    state_dir().join("notifications.json")
}

/// The history, made empty the first time; a worker reads the file and adds what it held.
fn history() -> History {
    HISTORY.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (h, _) = untrack(|| {
                create_root(|| {
                    let h = History {
                        entries: signal(Vec::new()),
                        unread: signal(0),
                        do_not_disturb: signal(false),
                        presenting: signal(false),
                        transition: signal(false),
                        presentation_error: signal(String::new()),
                    };
                    let path = file();
                    task(move || {
                        std::fs::read_to_string(path)
                            .map(|text| parse_saved(&text))
                            .unwrap_or_default()
                    })
                    .then(move |saved| loaded(h, saved));
                    h
                })
            });
            cell.set(Some(h));
            h
        })
    })
}

/// The file's list comes after the notifications that came while it was read. A Clear all
/// before drops it; an open panel before drops its unseen count.
fn loaded(h: History, (saved, unread): (Vec<Entry>, u32)) {
    LOADED.with(|l| l.set(true));
    let (cleared, seen) = EARLY.with(Cell::take);
    let saved = if cleared { Vec::new() } else { saved };
    let unread = if cleared || seen { 0 } else { unread };
    let changed_before = cleared || seen || h.entries.with_untracked(|e| !e.is_empty());
    if !saved.is_empty() || unread != 0 {
        batch(|| {
            h.entries.update(|e| {
                e.extend(saved);
                e.truncate(KEEP);
            });
            h.unread.update(|n| *n += unread);
        });
    }
    if changed_before {
        save();
    }
}

/// The list and the unseen count of the file's text.
fn parse_saved(text: &str) -> (Vec<Entry>, u32) {
    let Ok(saved) = serde_json::from_str::<Value>(text) else {
        return (Vec::new(), 0);
    };
    let entries = saved
        .get("entries")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Entry::from_json)
                .take(KEEP)
                .collect()
        })
        .unwrap_or_default();
    let unread = saved.get("unread").and_then(Value::as_u64).unwrap_or(0) as u32;
    (entries, unread)
}

/// The text of the file for a list and an unseen count.
fn saved_text(entries: &[Entry], unread: u32) -> String {
    let entries: Vec<Value> = entries.iter().map(Entry::to_json).collect();
    json!({ "unread": unread, "entries": entries }).to_string() + "\n"
}

/// What the writer thread writes: the list and the unseen count.
type Saved = (Vec<Entry>, u32);

/// Writes the list and the unseen count to the file once they stay unchanged for
/// [`SAVE_DELAY`], on the writer thread. Nothing is written before the file has been read.
fn save() {
    if !LOADED.with(Cell::get) {
        return;
    }
    let timer = set_timeout(SAVE_DELAY, || {
        PENDING_SAVE.with(|p| p.borrow_mut().take());
        let h = history();
        let saved = (h.entries.get_untracked(), h.unread.get_untracked());
        WRITER.with(|w| {
            let mut w = w.borrow_mut();
            let sender = w.get_or_insert_with(start_writer);
            if let Err(SendError(saved)) = sender.send(saved) {
                // The writer has gone: a new one takes the list.
                let _ = w.insert(start_writer()).send(saved);
            }
        });
    });
    if let Some(old) = PENDING_SAVE.with(|p| p.borrow_mut().replace(timer)) {
        old.cancel();
    }
}

/// The thread that writes the file, in the order the lists come; it writes only the last of
/// the lists that wait.
fn start_writer() -> Sender<Saved> {
    let (sender, received) = std::sync::mpsc::channel::<Saved>();
    let _ = std::thread::Builder::new()
        .name("paravent-shell notifications".into())
        .spawn(move || {
            while let Ok(mut saved) = received.recv() {
                while let Ok(newer) = received.try_recv() {
                    saved = newer;
                }
                let path = file();
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(path, saved_text(&saved.0, saved.1));
            }
        });
    sender
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The text without the markup the specification allows in a body.
fn strip_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// A `Notify` call as `busctl monitor --json=short` prints it: the arguments are
/// `app, replaces_id, icon, summary, body, actions, hints, timeout`.
fn add(line: &str) {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return;
    };
    let Some(data) = message.pointer("/payload/data").and_then(Value::as_array) else {
        return;
    };
    let Some(entry) = Entry::from_notify(&message, data) else {
        return;
    };
    let hints = &data[6];
    let h = history();
    if data[1].as_u64() == Some(0)
        && hints.pointer("/suppress-sound/data") != Some(&Value::Bool(true))
        && hints.get("sound-file").is_none()
        && hints.get("sound-name").is_none()
    {
        crate::sound::cue(crate::sound::Cue::Notification);
    }
    h.entries.update(|e| {
        e.insert(0, entry);
        e.truncate(KEEP);
    });
    h.unread.update(|n| *n += 1);
    save();
}

fn remove(id: u64) {
    let removed = history().entries.update(|entries| {
        let index = entries.iter().position(|entry| entry.id == id)?;
        Some(entries.remove(index))
    });
    if let Some(entry) = removed {
        dismiss(entry.action.into_iter().collect());
        save();
    }
}

fn clear() {
    let h = history();
    if !LOADED.with(Cell::get) {
        EARLY.with(|e| e.set((true, e.get().1)));
    }
    let removed = batch(|| {
        let removed = h.entries.update(std::mem::take);
        h.unread.set(0);
        removed
    });
    dismiss(
        removed
            .into_iter()
            .filter_map(|entry| entry.action)
            .collect(),
    );
    save();
}

fn open_card(id: u64) {
    let target = history().entries.with_untracked(|entries| {
        let entry = entries.iter().find(|entry| entry.id == id)?;
        let window = WindowIdentity {
            app: entry.app.clone(),
            desktop_entry: entry.desktop_entry.clone(),
        };
        Some((entry.action.clone(), window))
    });
    if let Some((action, window)) = target {
        super::close(Panel::Notifications);
        if let Some(key) = action {
            request_action(ActionRequest::Open { key, window });
        } else {
            focus_window(&window);
        }
    }
}

fn dismiss(actions: Vec<ActionKey>) {
    if !actions.is_empty() {
        request_action(ActionRequest::Dismiss(actions));
    }
}

fn request_action(request: ActionRequest) {
    let result = ACTION_REQUESTS.with(|slot| {
        let slot = slot.borrow();
        match slot.as_ref() {
            Some(sender) => sender.send(request),
            None => Err(SendError(request)),
        }
    });
    if let Err(SendError(ActionRequest::Open { window, .. })) = result {
        focus_window(&window);
    }
}

fn start_action_worker() {
    let fallback = ui_channel(|window| focus_window(&window));
    let (send, receive) = std::sync::mpsc::channel();
    ACTION_REQUESTS.with(|slot| *slot.borrow_mut() = Some(send));
    let _ = std::thread::Builder::new()
        .name("paravent-shell history actions".into())
        .spawn(move || {
            let connect = || {
                Builder::session()?
                    .method_timeout(Duration::from_secs(2))
                    .build()
            };
            // Handle an activation before any later dismissal of the same card.
            while let Ok(request) = receive.recv() {
                match request {
                    ActionRequest::Open { key, window } => {
                        let activated =
                            matches!(connect().and_then(|bus| key.request(&bus, true)), Ok(true));
                        if !activated {
                            fallback.send(window);
                        }
                    }
                    ActionRequest::Dismiss(keys) => {
                        if let Ok(bus) = connect() {
                            for key in keys {
                                let _ = key.request(&bus, false);
                            }
                        }
                    }
                }
            }
        });
}

fn focus_window(target: &WindowIdentity) {
    let index = untrack(crate::apps::program_index);
    let windows = untrack(|| toplevels().all());
    for identity in [&target.desktop_entry, &target.app] {
        let identity = identity.trim();
        if identity.is_empty() {
            continue;
        }
        let program = index.find(identity);
        let window = windows
            .iter()
            .filter_map(|window| {
                let rank = if same_app_id(&window.app_id, identity) {
                    2
                } else if program.is_some_and(|program| {
                    index.find(&window.app_id).map(|p| &p.entry.id) == Some(&program.entry.id)
                }) {
                    1
                } else {
                    return None;
                };
                Some((window, rank))
            })
            .max_by_key(|(window, rank)| (*rank, window.activated && !window.minimized));
        if let Some((window, _)) = window {
            if window.minimized {
                let _ = window.set_minimized(false);
            }
            let _ = window.activate();
            return;
        }
    }
}

fn same_app_id(app_id: &str, identity: &str) -> bool {
    app_id
        .trim_end_matches(".desktop")
        .eq_ignore_ascii_case(identity.trim_end_matches(".desktop"))
}

fn mark_read() {
    let h = history();
    if !LOADED.with(Cell::get) {
        EARLY.with(|e| e.set((e.get().0, true)));
    }
    if h.unread.get_untracked() != 0 {
        h.unread.set(0);
        save();
    }
}

pub(crate) fn do_not_disturb() -> bool {
    history().do_not_disturb.get()
}

fn set_do_not_disturb(on: bool) {
    if presenting() || history().transition.get_untracked() {
        return;
    }
    crate::programs::run_helper(if on { "hokum dnd on" } else { "hokum dnd off" });
}

pub(crate) fn presenting() -> bool {
    history().presenting.get()
}

/// This process runs under logind's inhibitor. EOF restores notifications even
/// when the shell exits before the user ends the presentation.
pub(crate) fn presentation_guard() -> std::io::Result<()> {
    use std::io::{self, Write};
    use std::process::Command;
    fn dnd(args: &[&str]) -> io::Result<String> {
        let output = Command::new("hokum").arg("dnd").args(args).output()?;
        if !output.status.success() {
            return Err(io::Error::other("Hokum did not change notification mode."));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }
    let restore = match dnd(&[])?.as_str() {
        "off" => {
            dnd(&["on"])?;
            true
        }
        "on" => false,
        _ => return Err(io::Error::other("Unknown notification mode.")),
    };
    let result =
        writeln!(io::stdout(), "ready").and_then(|_| io::copy(&mut io::stdin(), &mut io::sink()));
    if restore {
        dnd(&["off"])?;
    }
    result.map(|_| ())
}

fn set_presentation(on: bool) {
    let h = history();
    if h.transition.get_untracked() || h.presenting.get_untracked() == on {
        return;
    }
    h.transition.set(true);
    h.presentation_error.set(String::new());
    if !on {
        END_PRESENTATION.with(|slot| slot.borrow_mut().take());
        return;
    }
    let (end, wait) = std::sync::mpsc::channel::<()>();
    END_PRESENTATION.with(|slot| *slot.borrow_mut() = Some(end));
    let updates = PRESENTATION_UPDATES
        .with(|s| s.borrow().clone())
        .expect("notification service");
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        let run = || -> Result<(), String> {
            // The helper inherits the inhibitor only after logind grants it. Its
            // stdin closes even if the desktop exits without sending a stop event.
            let mut child = Command::new("systemd-inhibit")
                .args([
                    "--what=idle:sleep",
                    "--mode=block",
                    "--who=Paravent",
                    "--why=Presentation",
                ])
                .arg(std::env::current_exe().map_err(|e| e.to_string())?)
                .arg("presentation-guard")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            let mut ready = String::new();
            let mut out = BufReader::new(child.stdout.take().unwrap());
            if out.read_line(&mut ready).is_ok() && ready.trim() == "ready" {
                updates.send(Ok(true));
                let _ = wait.recv();
            }
            drop(child.stdin.take());
            let status = child.wait().map_err(|e| e.to_string())?;
            if !status.success() || ready.trim() != "ready" {
                return Err(
                    "Cannot start presentation mode. Check sleep permissions and notifications."
                        .into(),
                );
            }
            Ok(())
        };
        updates.send(run().map(|()| false));
    });
}

thread_local! {
    static PRESENTATION_UPDATES: RefCell<Option<UiSender<Result<bool, String>>>> = const { RefCell::new(None) };
}

pub(crate) fn presentation_control() -> Div {
    let h = history();
    div()
        .flex()
        .flex_col()
        .gap(4.0_f32)
        .child(cp_check(
            "Presentation mode",
            Binding::new(presenting, set_presentation),
        ))
        .child(show(
            move || h.transition.get(),
            || crate::control_panel::note("Changing presentation mode…"),
        ))
        .child(show(
            move || !h.presentation_error.with(String::is_empty),
            move || crate::control_panel::note_text(move || h.presentation_error.get()),
        ))
}

/// Watches the session bus for notifications, and Hokum for its Do not disturb, for as long
/// as the shell runs.
pub fn install() {
    let h = history();
    start_action_worker();
    let updates = ui_channel(move |result: Result<bool, String>| {
        h.transition.set(false);
        match result {
            Ok(on) => h.presenting.set(on),
            Err(message) => {
                h.presenting.set(false);
                h.presentation_error.set(message);
            }
        }
    });
    PRESENTATION_UPDATES.with(|slot| *slot.borrow_mut() = Some(updates));
    crate::background::watch(
        "busctl",
        &[
            "--user",
            "monitor",
            "--json=short",
            "--match",
            "type='method_call',interface='org.freedesktop.Notifications',member='Notify'",
        ],
        |line| add(&line),
    );
    // Hokum prints its Do not disturb at start and at each change.
    crate::background::watch("hokum", &["dnd", "--watch", "--json"], move |line| {
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            h.do_not_disturb
                .set(v.get("dnd") == Some(&Value::Bool(true)));
        }
    });
}

/// "Just now", "5 min ago", the time for one of today, or the date for an older one.
fn age(time_ms: i64, now: &LocalTime) -> String {
    let minutes = (now.unix * 1000 - time_ms) / 60_000;
    if minutes < 1 {
        return "Just now".into();
    }
    if minutes < 60 {
        return format!("{minutes} min ago");
    }
    let then = LocalTime::at(time_ms / 1000);
    if (then.year, then.month, then.day) == (now.year, now.month, now.day) {
        then.format("%H:%M")
    } else {
        super::locale::plain_date(&then)
    }
}

/// The bell of the notification area: a red count shows the notifications not seen yet, a
/// slashed bell Do not disturb. A click opens the panel, a middle click switches Do not
/// disturb, a right click opens its menu.
pub fn icon(output_name: &str) -> Div {
    let name = output_name.to_owned();
    let anchor = node_ref();
    let menu = signal(false);
    let h = history();
    let active = {
        let name = name.clone();
        move || is_open(&name, Panel::Notifications)
    };
    let opener = name.clone();
    let lines_name = name.clone();
    let count = div()
        .absolute()
        .right(0.0)
        .top(2.0)
        .h(12.0)
        .min_w(12.0)
        .px(3.0_f32)
        .border(1.0_f32)
        .flex()
        .items_center()
        .justify_center()
        .pointer_events_none()
        .fill(|| vertical_gradient(&[(0.0, COUNT_TOP), (1.0, COUNT_BOTTOM)]))
        .dyn_style(move |s| {
            let s = s
                .rounded(6.0_f32)
                .border_color(COUNT_OUTLINE)
                .font_family(font())
                .text_size(COUNT_SIZE)
                .font_weight(FontWeight::BOLD)
                .text_color(Color::WHITE);
            if h.unread.get() > 0 && !h.do_not_disturb.get() {
                s
            } else {
                s.hidden()
            }
        })
        .child(text(move || {
            let n = h.unread.get();
            if n > 9 {
                "9+".to_owned()
            } else {
                n.to_string()
            }
        }));
    bar_cell(icon_width, 2.0, active)
        .node_ref(anchor)
        .child(bar_picture(bell_icon, 2.0))
        .child(count)
        .on_click(move |_| super::toggle(&opener, Panel::Notifications))
        .on_aux_click(move |e| match e.button {
            Some(PointerButton::Middle) => set_do_not_disturb(!untrack(do_not_disturb)),
            Some(PointerButton::Secondary) => menu.set(!menu.get_untracked()),
            _ => {}
        })
        .child(popup_menu(
            move || menu.get(),
            move || menu.set(false),
            bar_menu_options(anchor),
            move || {
                let name = lines_name.clone();
                let dnd = do_not_disturb();
                vec![
                    MenuLine::item("Open notifications", move || {
                        super::open(&name, Panel::Notifications);
                    }),
                    MenuLine::item("Clear all", clear)
                        .enabled(!history().entries.with(Vec::is_empty)),
                    MenuLine::separator(),
                    MenuLine::item("Do not disturb", move || set_do_not_disturb(!dnd))
                        .checked(dnd)
                        .enabled(!presenting()),
                    MenuLine::separator(),
                    MenuLine::item("Customize notification icons", || {
                        crate::control_panel::open_page("notifications");
                    }),
                ]
            },
        ))
        .child(panel_popup(
            &name,
            Panel::Notifications,
            Align::Center,
            panel,
        ))
}

fn bell_icon() -> std::path::PathBuf {
    asset(if do_not_disturb() {
        "bell-off.svg"
    } else {
        "bell.svg"
    })
}

/// The panel shows the newest notifications first. Hokum controls Do not disturb.
fn panel() -> Div {
    let h = history();
    untrack(mark_read);
    // The panel grows away from the bar, so a shorter list would move its far edge from under
    // the pointer. While it is open, it keeps the tallest height it had.
    let held = signal(0.0f32);
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .h(22.0)
        .mx(10.0)
        .mt(8.0)
        .child(super::tray_heading(bell_icon, "Notifications"))
        .child(panel_link("Clear all", true, clear).dyn_style(move |s| {
            if h.entries.with(Vec::is_empty) {
                s.hidden()
            } else {
                s
            }
        }));
    let list = dyn_view(move || {
        let entries = h.entries.get();
        div()
            .flex()
            .flex_col()
            .gap(2.0_f32)
            .children(entries.into_iter().map(card).collect::<Vec<_>>())
    });
    let empty = div()
        .flex()
        .items_center()
        .h(40.0)
        .pl(16.0_f32)
        .dyn_style(move |s| {
            if h.entries.with(Vec::is_empty) {
                s
            } else {
                s.hidden()
            }
        })
        .child(body_text("No new notifications.", || scheme().text_muted));
    super::tray_frame()
        .w(340.0)
        .on_resized(move |_, height| {
            if height > held.get_untracked() {
                held.set(height);
            }
        })
        .dyn_style(move |s| s.min_h(held.get()))
        .child(header)
        .child(
            themed_scroll(list)
                .mx(6.0)
                .mt(4.0)
                .max_h(LIST_HEIGHT)
                .dyn_style(move |s| {
                    if h.entries.with(Vec::is_empty) {
                        s.hidden()
                    } else {
                        s
                    }
                }),
        )
        .child(empty)
        .child(presentation_control().px(10.0_f32))
        .child(div().flex_1().min_h(8.0))
        .child(footer(
            32.0,
            false,
            show(
                || !presenting(),
                || {
                    cp_check(
                        "Do not disturb",
                        Binding::new(do_not_disturb, set_do_not_disturb),
                    )
                },
            ),
        ))
}

/// Keep a bundled program icon visible while the icon theme resolves the requested icon.
fn card_icon(entry: &Entry) -> Div {
    const SIZE: f32 = 24.0;
    let wanted = entry.icon.clone();
    let desktop_entry = entry.desktop_entry.clone();
    let app = entry.app.to_lowercase();
    let path = memo(move || {
        let pixels = (SIZE * window_scale().as_f32()).ceil().max(1.0) as u32;
        resolved_icon(&wanted, pixels)
            .or_else(|| {
                let index = crate::apps::program_index();
                let program = index.find(&desktop_entry).or_else(|| index.find(&app))?;
                resolved_icon(program.entry.icon.as_deref()?, pixels)
            })
            .or_else(|| resolved_icon(&app, pixels))
    });
    let fallback = asset("icons/run.png");
    div().flex_none().size(SIZE).child(dyn_view(move || {
        let path = path.get().unwrap_or_else(|| fallback.clone());
        let fallback = fallback.clone();
        let failed = signal(false);
        img(move || {
            if failed.get() {
                fallback.clone()
            } else {
                path.clone()
            }
        })
        .on_error(move |_| {
            if !failed.get_untracked() {
                failed.set(true);
            }
        })
        .size(SIZE)
        .object_fit(ObjectFit::Contain)
    }))
}

/// A notification of the panel. The close button removes it without activating it.
fn card(entry: Entry) -> Div {
    let id = entry.id;
    let ui = Interaction::new();
    let cross = Interaction::new();
    let icon = card_icon(&entry);
    let title = if entry.summary.is_empty() {
        entry.app.clone()
    } else {
        entry.summary.clone()
    };
    let time = entry.time;
    let has_app_line = !entry.summary.is_empty() && !entry.app.is_empty();
    let body = entry.body.clone();
    let words = div()
        .flex_1()
        .min_w(0.0)
        .flex()
        .flex_col()
        .gap(1.0_f32)
        .child(
            div()
                .flex()
                .flex_row()
                .gap(6.0_f32)
                .child(
                    one_line(body_text(title, || scheme().text).font_weight(FontWeight::BOLD))
                        .flex_1(),
                )
                .children(entry.critical.then(|| {
                    small_text("Critical", || scheme().danger_text)
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex_none()
                }))
                .child(small_text(
                    move || age(time, &local_time(Every::Minute)),
                    || scheme().text_muted,
                )),
        )
        .children((!body.is_empty()).then(|| {
            div()
                .overflow_clip()
                .dyn_style(|s| {
                    let size = theme().font_size_small;
                    s.max_h((size * 1.4 * BODY_LINES).ceil())
                })
                .child(small_text(body, || scheme().text))
        }))
        .children(has_app_line.then(|| {
            text(entry.app.clone()).dyn_style(|s| {
                s.font_family(font())
                    .text_size(theme().font_size_small - 1.0)
                    .text_color(scheme().text_muted)
            })
        }));
    div()
        .relative()
        .flex()
        .flex_row()
        .items_start()
        .gap(8.0_f32)
        .min_h(44.0)
        .pl(8.0_f32)
        .pr(28.0_f32)
        .pt(7.0_f32)
        .pb(7.0_f32)
        .border(1.0_f32)
        .interaction(ui)
        .on_click(move |_| open_card(id))
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.rounded(item_radius());
            if ui.hovered() && ui.pressed() && !cross.pressed() {
                s.bg(c.selection).border_color(c.selection_border)
            } else if ui.hovered() {
                s.bg(c.hover).border_color(c.selection_border)
            } else {
                s.bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT)
            }
        })
        .child(icon.mt(1.0_f32))
        .child(words)
        .child(
            div()
                .absolute()
                .right(4.0)
                .top(4.0)
                .size(20.0)
                .flex()
                .items_center()
                .justify_center()
                .interaction(cross)
                .on_click(move |e| {
                    e.stop_propagation();
                    remove(id);
                })
                .dyn_style(move |s| {
                    let c = scheme();
                    let s = s.rounded(item_radius()).text_size(16.0_f32);
                    let s = if cross.hovered() {
                        s.bg(if cross.pressed() {
                            c.danger_selection
                        } else {
                            c.hover
                        })
                        .text_color(c.danger_text)
                    } else {
                        s.text_color(c.text_muted)
                    };
                    if ui.hovered() || cross.hovered() || cross.pressed() {
                        s
                    } else {
                        s.hidden()
                    }
                })
                .child("\u{00D7}"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(summary: &str, time: i64) -> Entry {
        Entry {
            id: next_id(),
            app: "mail".into(),
            desktop_entry: "org.example.Mail".into(),
            icon: String::new(),
            summary: summary.into(),
            body: "text".into(),
            critical: false,
            time,
            action: None,
        }
    }

    #[test]
    fn the_saved_text_reads_back_the_same() {
        let list = vec![entry("one", 2_000), entry("two", 1_000)];
        let text = saved_text(&list, 3);
        let (read, unread) = parse_saved(&text);
        assert_eq!(saved_text(&read, unread), text);
    }

    fn notify_with_hints(hints: Value) -> Option<Entry> {
        let message = json!({
            "type": "method_call",
            "sender": ":1.42",
            "cookie": 75,
            "payload": {
                "type": "susssasa{sv}i",
                "data": ["Mail", 0, "mail", "Summary", "<b>Body</b>", ["default", "Open"], hints, 1000],
            },
        });
        Entry::from_notify(&message, message["payload"]["data"].as_array().unwrap())
    }

    #[test]
    fn only_a_critical_byte_hint_marks_a_notify_entry() {
        for urgency in [
            json!({"type": "y", "data": 0}),
            json!({"type": "y", "data": 1}),
            json!({"type": "y", "data": 3}),
            json!({"type": "u", "data": 2}),
            json!({"type": "y", "data": "2"}),
        ] {
            assert!(
                !notify_with_hints(json!({"urgency": urgency}))
                    .unwrap()
                    .critical
            );
        }

        let entry = notify_with_hints(json!({"urgency": {"type": "y", "data": 2}})).unwrap();
        assert!(entry.critical);
        assert_eq!(entry.body, "Body");
        assert_eq!(entry.action.unwrap().cookie, 75);
    }

    #[test]
    fn missing_urgency_keeps_the_notify_entry_normal() {
        assert!(!notify_with_hints(json!({})).unwrap().critical);
        let entry = notify_with_hints(json!({
            "desktop-entry": {"type": "s", "data": "org.example.Mail"},
        }))
        .unwrap();
        assert!(!entry.critical);
        assert_eq!(entry.desktop_entry, "org.example.Mail");
    }

    #[test]
    fn critical_urgency_does_not_override_history_filters() {
        for (hint, value) in [
            ("transient", json!({"type": "b", "data": true})),
            (
                "x-canonical-private-synchronous",
                json!({"type": "s", "data": "volume"}),
            ),
            ("x-dunst-stack-tag", json!({"type": "s", "data": "volume"})),
        ] {
            let mut hints = json!({"urgency": {"type": "y", "data": 2}});
            hints[hint] = value;
            assert!(notify_with_hints(hints).is_none());
        }
    }

    #[test]
    fn saved_history_keeps_critical_urgency_and_defaults_to_normal() {
        let critical = notify_with_hints(json!({"urgency": {"type": "y", "data": 2}})).unwrap();
        let normal = notify_with_hints(json!({})).unwrap();
        let (read, _) = parse_saved(&saved_text(&[critical, normal], 0));
        assert!(read[0].critical);
        assert!(!read[1].critical);

        let (old, _) = parse_saved(r#"{"entries":[{"summary":"Before urgency","time":1000}]}"#);
        assert!(!old[0].critical);
    }

    #[test]
    fn a_broken_file_gives_an_empty_list() {
        assert_eq!(parse_saved("not json"), (Vec::new(), 0));
        assert_eq!(parse_saved("{}"), (Vec::new(), 0));
    }

    #[test]
    fn the_file_keeps_at_most_the_limit() {
        let list: Vec<Entry> = (0..KEEP as i64 + 5).map(|i| entry("n", i)).collect();
        let (read, _) = parse_saved(&saved_text(&list, 0));
        assert_eq!(read.len(), KEEP);
    }

    #[test]
    fn only_a_default_action_uses_the_notify_sender_and_cookie() {
        let message = json!({"sender": ":1.42", "cookie": 75, "reply_cookie": 12});
        assert_eq!(
            ActionKey::from_notify(&message, &json!(["reply", "Reply", "default", "Open"])),
            Some(ActionKey {
                sender: ":1.42".into(),
                cookie: 75
            }),
        );
        assert_eq!(
            ActionKey::from_notify(&message, &json!(["reply", "default"])),
            None
        );
        assert_eq!(ActionKey::from_notify(&message, &json!(["default"])), None);
        assert_eq!(
            ActionKey::from_notify(&json!({"cookie": 75}), &json!(["default", "Open"])),
            None,
        );
        assert_eq!(
            ActionKey::from_notify(&json!({"sender": ":1.42"}), &json!(["default", "Open"])),
            None,
        );
    }

    #[test]
    fn saved_cards_keep_the_desktop_entry_but_get_fresh_ids_and_no_action_key() {
        let mut live = entry("same title", 1000);
        live.action = Some(ActionKey {
            sender: ":1.42".into(),
            cookie: 75,
        });
        let text = saved_text(&[live.clone(), live.clone()], 0);
        assert!(!text.contains(":1.42"));
        assert!(!text.contains("cookie"));
        let (read, _) = std::thread::spawn(move || parse_saved(&text))
            .join()
            .unwrap();
        assert_ne!(read[0].id, live.id);
        assert_ne!(read[0].id, read[1].id);
        assert_eq!(read[0].action, None);
        assert_eq!(read[0].desktop_entry, live.desktop_entry);
    }

    #[test]
    fn a_card_without_a_desktop_entry_matches_tower_by_app_id() {
        let entry = Entry::from_json(&json!({"app": "Tower", "time": 1000})).unwrap();
        assert!(entry.desktop_entry.is_empty());
        assert!(same_app_id("tower", &entry.app));
        assert!(same_app_id("tower", "tower.desktop"));
        assert!(!same_app_id("org.example.tower", &entry.app));
    }
}
