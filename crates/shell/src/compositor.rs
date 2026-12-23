//! The shell's line to the compositor, for what the shell alone cannot do: Aero Peek, the
//! show-desktop toggle that brings the windows back, the screens' modes, and the settings the
//! window frames are drawn with and the windows behave by (theme, corners, glass, animations,
//! programs, window tabs).
//!
//! `src/peek.tsx` listens and hands the path to the shell in `$PARAVENT_SOCKET` when it starts
//! it. The wire format is ShojiWM's: one JSON object per line, `{ "method", "params" }`, and
//! `{ "id", "method", "params" }` for a request, answered by `{ "id", "result" }`.
//!
//! The line lives on a thread of its own. The compositor can be reloaded, which closes its end;
//! until the shell sends its settings again, the new configuration runs with its defaults (window
//! tabs everywhere, the default look). So the close is seen at once (the reader's end of file),
//! the socket is tried again as soon as it is made again (inotify on its folder, with a short
//! bounded backoff for a socket made but not listening yet), and the settings the frames are
//! drawn with go first on the new line.

use crate::settings::{animations, settings};
use crate::watch::Watch;
use anti_webui::prelude::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// Where the answer to a request goes.
type Answer = Box<dyn FnOnce(Option<Value>) + Send>;

/// What goes to the line's thread.
enum Out {
    /// A message, and for a request its id and where its answer goes.
    Line(String, Option<(u64, Answer)>),
    /// The compositor closed connection number `n`: told by its reader, so that the line's thread,
    /// which waits on this channel, knows at once.
    Closed(u64),
}

/// The first wait between two tries of the socket, doubled after each failure up to [`LAST_RETRY`].
/// The socket's creation wakes the wait before its end.
const FIRST_RETRY: Duration = Duration::from_millis(10);
const LAST_RETRY: Duration = Duration::from_millis(250);

pub const WORKSPACE_COUNT: usize = 10;

#[derive(Clone, Default, PartialEq)]
struct Layout {
    tiling: bool,
    active: Option<usize>,
    occupied: [bool; WORKSPACE_COUNT],
    outputs: HashMap<String, usize>,
    owners: [Option<String>; WORKSPACE_COUNT],
}

impl Layout {
    fn from_event(state: &Value) -> Self {
        let index = |value: &Value| {
            value
                .as_u64()
                .filter(|&n| n < WORKSPACE_COUNT as u64)
                .map(|n| n as usize)
        };
        let mut occupied = [false; WORKSPACE_COUNT];
        if let Some(items) = state["occupied"].as_array() {
            for i in items.iter().filter_map(index) {
                occupied[i] = true;
            }
        }
        let outputs = state["outputs"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, value)| Some((name.clone(), index(value)?)))
            .collect();
        let owners =
            std::array::from_fn(|i| state["owners"][i.to_string()].as_str().map(str::to_owned));
        Self {
            tiling: state["tiling"] == true,
            active: index(&state["workspace"]),
            occupied,
            outputs,
            owners,
        }
    }

    fn workspaces_on(&self, output: &str) -> Vec<usize> {
        let active = self.outputs.get(output).copied();
        (0..WORKSPACE_COUNT)
            .filter(|&i| {
                active == Some(i) || (self.occupied[i] && self.owners[i].as_deref() == Some(output))
            })
            .collect()
    }

    fn empty_workspace_on(&self, output: &str) -> Option<usize> {
        let active = *self.outputs.get(output)?;
        (1..WORKSPACE_COUNT)
            .map(|offset| (active + offset) % WORKSPACE_COUNT)
            .find(|&i| !self.occupied[i] && !self.outputs.values().any(|&visible| visible == i))
    }
}

struct Line {
    out: Sender<Out>,
    up: SharedSignal<bool>,
    layout: SharedSignal<Layout>,
    next_id: Mutex<u64>,
    /// What the frames are drawn with, as last sent: sent again when the line comes up.
    latest: Mutex<Vec<(String, Value)>>,
}

static LINE: OnceLock<Arc<Line>> = OnceLock::new();

fn path() -> Option<String> {
    std::env::var("PARAVENT_SOCKET")
        .ok()
        .filter(|p| !p.is_empty())
}

fn line() -> &'static Arc<Line> {
    LINE.get_or_init(|| {
        let (out, rx) = channel();
        let line = Arc::new(Line {
            out,
            up: shared_signal(false),
            layout: shared_signal(Layout::default()),
            next_id: Mutex::new(0),
            latest: Mutex::new(Vec::new()),
        });
        if let Some(path) = path() {
            let thread_line = line.clone();
            std::thread::Builder::new()
                .name("paravent-shell compositor".into())
                .spawn(move || run(path, rx, thread_line))
                .expect("a thread for the compositor's line");
        }
        line
    })
}

type Pending = Arc<Mutex<HashMap<u64, Answer>>>;

/// Connects to `path`, trying again when the socket is made and after a short backoff.
fn connect(path: &str, rx: &Receiver<Out>, watch: &mut Option<Watch>) -> UnixStream {
    let mut retry = FIRST_RETRY;
    loop {
        if let Ok(stream) = UnixStream::connect(path) {
            return stream;
        }
        // Messages sent while the line is down are lost, as the QML shell's were; the settings
        // are sent again when it comes up.
        while let Ok(out) = rx.try_recv() {
            if let Out::Line(_, Some((_, answer))) = out {
                answer(None);
            }
        }
        // An event left from an earlier wait only costs one more try.
        match watch.as_mut().map(|w| w.wait(Some(retry))) {
            Some(Ok(_)) => {}
            Some(Err(_)) => {
                *watch = None;
                std::thread::sleep(retry);
            }
            None => std::thread::sleep(retry),
        }
        retry = (retry * 2).min(LAST_RETRY);
    }
}

fn run(path: String, rx: Receiver<Out>, line: Arc<Line>) {
    let pending: Pending = Arc::default();
    let mut watch = Watch::files(&[Path::new(&path)]).ok();
    let mut connection: u64 = 0;
    loop {
        let stream = connect(&path, &rx, &mut watch);
        connection += 1;
        line.up.set(true);
        let reader = stream.try_clone().ok();
        let answers = pending.clone();
        let closed = line.out.clone();
        let layout = line.layout.clone();
        let this = connection;
        if let Some(r) = reader {
            std::thread::spawn(move || {
                for text in BufReader::new(r).lines() {
                    let Ok(text) = text else { break };
                    let Ok(v) = serde_json::from_str::<Value>(&text) else {
                        continue;
                    };
                    match v.get("event").and_then(Value::as_str) {
                        Some("alt-tab") => {
                            crate::dialogs::alt_tab_event(v.get("payload"));
                            continue;
                        }
                        Some("layout") => {
                            layout.set(Layout::from_event(&v["payload"]));
                            continue;
                        }
                        Some("title-menu") => {
                            crate::taskbar::title_menu_event(v.get("payload"));
                            continue;
                        }
                        _ => {}
                    }
                    let Some(id) = v.get("id").and_then(Value::as_u64) else {
                        continue;
                    };
                    if let Some(answer) = answers.lock().unwrap().remove(&id) {
                        answer(v.get("result").cloned());
                    }
                }
                let _ = closed.send(Out::Closed(this));
            });
        }
        let mut writer = stream;
        let resend: Vec<String> = line
            .latest
            .lock()
            .unwrap()
            .iter()
            .map(|(m, p)| json!({ "method": m, "params": p }).to_string())
            .collect();
        let mut ok = resend.iter().all(|m| writeln!(writer, "{m}").is_ok());
        while ok {
            match rx.recv() {
                Ok(Out::Line(text, request)) => {
                    if let Some((id, answer)) = request {
                        pending.lock().unwrap().insert(id, answer);
                    }
                    ok = writeln!(writer, "{text}")
                        .and_then(|_| writer.flush())
                        .is_ok();
                }
                // A close of an earlier connection, told after this one came up, is no news.
                Ok(Out::Closed(n)) => ok = n != connection,
                Err(_) => return,
            }
        }
        line.up.set(false);
        crate::taskbar::title_menu_event(None);
        // Ends the reader when a write failed first.
        let _ = writer.shutdown(Shutdown::Both);
        for (_, answer) in pending.lock().unwrap().drain() {
            answer(None);
        }
    }
}

/// Whether the line is up. Reading it tracks it. `false` when the shell was started some other
/// way: the callers then fall back to what the shell can do on its own.
pub fn available() -> bool {
    line().up.get()
}

/// The manager confirms both menu requests and keyboard changes on the same line.
pub fn layout_mode() -> bool {
    line().layout.with(|layout| layout.tiling)
}

pub fn active_workspace() -> Option<usize> {
    line().layout.with(|layout| layout.active)
}

pub fn focused_workspace_output() -> Option<String> {
    line().layout.with(|layout| {
        let active = layout.active?;
        layout
            .outputs
            .iter()
            .find(|(_, index)| **index == active)
            .map(|(output, _)| output.clone())
    })
}

pub fn active_workspace_on(output: &str) -> Option<usize> {
    line()
        .layout
        .with(|layout| layout.outputs.get(output).copied())
}

pub fn workspaces_on(output: &str) -> Vec<usize> {
    line().layout.with(|layout| layout.workspaces_on(output))
}

pub fn empty_workspace_on(output: &str) -> Option<usize> {
    line()
        .layout
        .with(|layout| layout.empty_workspace_on(output))
}

pub fn select_workspace(index: usize, output: &str) {
    send(
        "selectWorkspace",
        json!({ "index": index, "output": output }),
    );
}

pub fn step_workspace(steps: i32, output: &str) {
    send("stepWorkspace", json!({ "steps": steps, "output": output }));
}

/// Sends a message; lost when the line is down.
pub fn send(method: &str, params: Value) {
    let text = json!({ "method": method, "params": params }).to_string();
    let _ = line().out.send(Out::Line(text, None));
}

/// Asks the compositor; the answer (`None` when it fails or the line is down) comes back on the
/// UI thread that asked.
pub fn request(method: &str, params: Value) -> Task<Option<Value>> {
    let (task, done) = Task::pending();
    let line = line();
    let id = {
        let mut next = line.next_id.lock().unwrap();
        *next += 1;
        *next
    };
    let text = json!({ "id": id, "method": method, "params": params }).to_string();
    let answer: Answer = Box::new(move |v| done.complete(v));
    if let Err(e) = line.out.send(Out::Line(text, Some((id, answer)))) {
        let Out::Line(_, Some((_, answer))) = e.0 else {
            return task;
        };
        answer(None);
    }
    task
}

/// Sends a setting the frames are drawn with, and keeps it to send again when the line comes up.
fn send_kept(method: &str, params: Value) {
    {
        let mut latest = line().latest.lock().unwrap();
        latest.retain(|(m, _)| m != method);
        latest.push((method.to_owned(), params.clone()));
    }
    send(method, params);
}

/// Sends the settings the frames are drawn with whenever they change, for as long as the shell
/// runs. Call once, from the root. Each message is a memo of the settings: a change of another
/// setting sends nothing.
pub fn share_settings() {
    share("input", || settings().with(|s| json!(s.input)));
    share("flip3D", || settings().with(|s| json!(s.flip_3d)));
    share("altTabCurrentWorkspaceOnly", || {
        settings().with(|s| json!(s.alt_tab_current_workspace_only))
    });
    share("locatePointer", || {
        settings().with(|s| json!(s.locate_pointer))
    });
    share("windowEffects", || {
        settings().with(|s| json!(s.window_effects))
    });
    share("nightLight", || {
        use anti_webui::shell::prelude::{Every, local_time};
        let (mode, strength) = settings().with(|s| (s.night_light.clone(), s.night_strength));
        let on = match mode.as_str() {
            "on" => true,
            "sun" => {
                let now = local_time(Every::Minute);
                crate::sun::today().is_some_and(|day| crate::sun::night(day, now.unix))
            }
            _ => false,
        };
        json!(if on { strength } else { 0 })
    });
    share("animations", || {
        json!({
            "on": animations(),
            "profiles": crate::settings::resolved_motion_profile(),
        })
    });
    // Send one policy so a reconnect cannot merge workspaces between two settings.
    share("layout", || {
        settings().with(|s| {
            json!({
                "tiling": s.tiling,
                "workspaces": s.virtual_desktops,
                "primaryScreen": s.preferred_primary_screen(),
                "focusFollowsMouse": s.tiling_focus_follows_mouse,
                "colors": s.tiling_colors.to_json(),
                "innerGap": s.tiling_inner_gap,
                "outerGap": s.tiling_outer_gap,
            })
        })
    });
    share("glass", || {
        let (level, colour, strength) =
            settings().with(|s| (s.glass_blur, s.glass_color.clone(), s.glass_color_strength));
        json!({ "level": level, "colour": colour, "strength": strength })
    });
    share("corners", || {
        let square = settings().with(|s| s.square_corners);
        json!({ "square": square })
    });
    share("placement", || {
        settings().with(|s| {
            json!({
                "corners": s.snap_corners,
                "columns": s.snap_columns,
                "suggestions": s.snap_suggestions,
                "weights": s.column_weights,
                "shake": s.shake_window,
                "move": s.move_between_screens,
            })
        })
    });
    share("tabs", || {
        let (everywhere, terminal) = settings().with(|s| (s.tabs_everywhere, s.terminal_tabs));
        json!({ "everywhere": everywhere, "terminal": terminal })
    });
    crate::settings::follow_look();
    share("theme", || {
        use crate::settings::appearance::{Part, resolved};
        json!({
            "name": resolved(Part::Frames).key(),
            "bar": resolved(Part::Bar).key(),
            "start": resolved(Part::Start).key(),
            "launcher": resolved(Part::Launcher).key(),
            "controls": resolved(Part::Controls).key(),
            "modusAccent": settings().with(|s| json!(s.modus_accent)),
        })
    });
    share("programs", crate::programs::compositor_programs);
    share("projectionShortcut", || {
        settings().with(|s| json!(s.projection_shortcut))
    });
    share("display", || {
        settings().with(|s| {
            json!({
                "choices": s.display_choices,
                "profiles": s.auto_profiles.then_some(&s.display_profiles),
            })
        })
    });
}

/// Sends `method` with what `params` makes, at once and each time it changes.
fn share(method: &'static str, params: impl Fn() -> Value + 'static) {
    let params = memo(params);
    effect(move || send_kept(method, params.get()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_output_layout() -> Layout {
        Layout::from_event(&json!({
            "workspace": 9,
            "occupied": [0, 3, 5],
            "outputs": { "DP-1": 9, "DP-2": 1 },
            "owners": { "0": "DP-1", "1": "DP-2", "3": "DP-1", "5": "DP-2", "9": "DP-1" },
        }))
    }

    #[test]
    fn each_strip_lists_its_visible_empty_workspace_and_its_occupied_workspaces() {
        let layout = two_output_layout();
        assert_eq!(layout.active, Some(9));
        assert_eq!(layout.workspaces_on("DP-1"), [0, 3, 9]);
        assert_eq!(layout.workspaces_on("DP-2"), [1, 5]);
        assert!(layout.workspaces_on("DP-3").is_empty());
    }

    #[test]
    fn an_empty_workspace_is_next_in_order_and_not_already_visible() {
        let mut layout = two_output_layout();
        assert_eq!(layout.empty_workspace_on("DP-1"), Some(2));
        assert_eq!(layout.empty_workspace_on("DP-2"), Some(2));
        assert_eq!(layout.empty_workspace_on("DP-3"), None);
        layout.occupied.fill(true);
        assert_eq!(layout.empty_workspace_on("DP-1"), None);
    }
}
