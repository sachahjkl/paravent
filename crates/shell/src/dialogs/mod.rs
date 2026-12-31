//! The dialogs and the full-screen layers of the shell: the Run dialog (Super+R), "Shut Down
//! Windows" (Alt+F4 on the desktop, Super+Shift+E), the Start orb's menu (a right click on the
//! orb, Super+X), the titles of the compositor's Alt+Tab panel, the Mystify screen saver, and
//! "Share your screen" (the screen-cast portal's picker).
//!
//! Which screen shows each dialog is kept here, by connector name, in shared signals: any UI
//! thread can open or close one. The layers themselves live on the thread that called
//! [`install`], one set per screen, each opened while its dialog is open on that screen. The Run
//! dialog is a normal window instead, which the compositor places (`run::follow`).

mod admin_menu;
mod alt_tab;
mod close_group;
mod frame;
mod indicators;
mod run;
mod screen_saver;
mod screen_share;
mod shutdown;

pub use alt_tab::alt_tab_event;

use crate::ipc;
use crate::settings::settings;
use anti_webui::prelude::*;
use anti_webui::shell::lock_state;
use anti_webui::shell::prelude::*;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

static RUN_ON: OnceLock<SharedSignal<String>> = OnceLock::new();
static SHUTDOWN_ON: OnceLock<SharedSignal<String>> = OnceLock::new();
static ADMIN_MENU_ON: OnceLock<SharedSignal<String>> = OnceLock::new();
static SAVER_PREVIEW: OnceLock<SharedSignal<bool>> = OnceLock::new();
static SAVER_SHOWN: OnceLock<SharedSignal<bool>> = OnceLock::new();
/// "Close all tabs?": the screen it shows on ("" closed) and the windows of the group.
static CLOSE_GROUP: OnceLock<SharedSignal<(String, close_group::Place, Vec<String>)>> =
    OnceLock::new();

fn close_group_slot() -> &'static SharedSignal<(String, close_group::Place, Vec<String>)> {
    CLOSE_GROUP
        .get_or_init(|| shared_signal((String::new(), close_group::Place::default(), Vec::new())))
}

/// The screen showing a dialog, by connector name; "" when it is closed.
fn slot(cell: &'static OnceLock<SharedSignal<String>>) -> &'static SharedSignal<String> {
    cell.get_or_init(|| shared_signal(String::new()))
}

/// The screen saver shows now, for the Control Panel's Preview; not kept.
fn saver_preview() -> &'static SharedSignal<bool> {
    SAVER_PREVIEW.get_or_init(|| shared_signal(false))
}

/// The screen saver's layers are asked for now, on every screen.
fn saver_shown() -> &'static SharedSignal<bool> {
    SAVER_SHOWN.get_or_init(|| shared_signal(false))
}

/// Whether the screen saver or the lock screen covers the desktop now. What moves on the desktop
/// stops while it does: nobody sees it (`src/md/features/desktop-gadgets.md`).
pub fn desktop_covered() -> bool {
    saver_shown().get() || !matches!(lock_state(), LockState::Unlocked | LockState::Refused)
}

/// `name`, or the main screen when it is "".
fn screen_or_primary(name: &str) -> String {
    if name.is_empty() {
        crate::desktop::primary_output_name()
    } else {
        name.to_owned()
    }
}

// ----- the Run dialog ----------------------------------------------------------------------------

/// Opens the Run dialog. The screen, by name ("": the main screen), only says that it is open:
/// the compositor places the window. The Start menu and the orb's menu close.
pub fn run_open_on(output_name: &str) {
    crate::start_menu::close();
    admin_menu_close();
    slot(&RUN_ON).set(screen_or_primary(output_name));
}

pub fn run_close() {
    slot(&RUN_ON).set(String::new());
}

/// Opens the Run dialog on a screen, or closes it wherever it is open.
pub fn run_toggle_on(output_name: &str) {
    if slot(&RUN_ON).with_untracked(|on| on.is_empty()) {
        run_open_on(output_name);
    } else {
        run_close();
    }
}

// ----- Shut Down Windows -------------------------------------------------------------------------

/// Opens "Shut Down Windows" on a screen, by name ("": the main screen). The Start menu closes.
pub fn shutdown_open_on(output_name: &str) {
    crate::start_menu::close();
    slot(&SHUTDOWN_ON).set(screen_or_primary(output_name));
}

pub fn shutdown_close() {
    slot(&SHUTDOWN_ON).set(String::new());
}

// ----- the Start orb's menu ----------------------------------------------------------------------

/// Opens the orb's menu on a screen, by name ("": the main screen), or closes it when it is open
/// there. The Start menu closes.
pub fn admin_menu_toggle_on(output_name: &str) {
    let name = screen_or_primary(output_name);
    crate::start_menu::close();
    let on = slot(&ADMIN_MENU_ON);
    let open_here = on.with_untracked(|o| *o == name);
    on.set(if open_here { String::new() } else { name });
}

pub fn admin_menu_close() {
    slot(&ADMIN_MENU_ON).set(String::new());
}

// ----- "Close all tabs?" -------------------------------------------------------------------------

/// Asks on a screen ("": the main screen) whether the windows named by `identifiers` (a group's
/// tabs) should all close.
pub fn close_group_ask(output_name: &str, window: close_group::Place, identifiers: Vec<String>) {
    crate::start_menu::close();
    close_group_slot().set((screen_or_primary(output_name), window, identifiers));
}

pub fn close_group_close() {
    close_group_slot().set((String::new(), close_group::Place::default(), Vec::new()));
}

// ----- the screen saver --------------------------------------------------------------------------

/// Shows the screen saver now, until the mouse moves: the Control Panel's Preview button.
pub fn preview_screen_saver() {
    saver_preview().set(true);
}

// ----- the layers --------------------------------------------------------------------------------

/// Opens a layer over all of `output` while `open` says so, with `view` in it.
fn layer_while<V: IntoView>(
    output: &Output,
    open: impl Fn() -> bool + 'static,
    options: impl Fn() -> LayerOptions + 'static,
    view: impl Fn(Output) -> V + 'static,
) {
    let shown = memo(open);
    let output = output.clone();
    let view = Rc::new(view);
    // Opened in the effect, the layer closes when the effect runs again, as the dialog closes.
    effect(move || {
        if !shown.get() {
            return;
        }
        let inside = output.clone();
        let view = view.clone();
        let options = untrack(&options).output(&output);
        open_layer(options, move || view(inside));
    });
}

/// A layer over the whole screen, over everything, for a dialog that takes the keyboard.
fn dialog_layer(namespace: &'static str) -> LayerOptions {
    LayerOptions::new()
        .layer(Layer::Overlay)
        .anchor(Anchor::ALL)
        .exclusive(Exclusive::Ignore)
        .keyboard(Keyboard::Exclusive)
        .namespace(namespace)
}

/// A layer over the whole screen, over everything, that takes no keys.
fn overlay_layer() -> LayerOptions {
    LayerOptions::new()
        .layer(Layer::Overlay)
        .anchor(Anchor::ALL)
        .exclusive(Exclusive::Ignore)
        .keyboard(Keyboard::None)
        .namespace("no_blur")
}

/// Opens the dialogs' layers on every screen as they are asked for, follows the idle time for the
/// screen saver, and answers the IPC targets `run`, `shutdown`, `adminmenu` and `screensaver`.
/// Call once, from the root.
pub fn install() {
    install_ipc();
    let idle_now = follow_idle();
    let saver_wanted = memo(move || {
        let chosen = settings().with(|s| s.screensaver != "none");
        let unlocked = matches!(lock_state(), LockState::Unlocked | LockState::Refused);
        chosen && (idle_now.get() || saver_preview().get()) && unlocked
    });
    effect(move || {
        let shown = saver_wanted.get();
        if saver_shown().with_untracked(|s| *s != shown) {
            saver_shown().set(shown);
        }
    });
    run::follow(|| slot(&RUN_ON).with(|on| !on.is_empty()));
    let indicator = indicators::install(saver_wanted);
    for_each_output(move |output| {
        let name = output.name.clone();

        layer_while(
            &output,
            move || indicator.with(Option::is_some),
            || overlay_layer().input_region(InputRegion::Empty),
            move |_| indicators::view(indicator),
        );

        let here = name.clone();
        layer_while(
            &output,
            move || slot(&SHUTDOWN_ON).with(|o| *o == here),
            || dialog_layer("paravent-shutdown"),
            |_| shutdown::view(),
        );

        let here = name.clone();
        layer_while(
            &output,
            move || close_group_slot().with(|(on, _, _)| *on == here),
            || dialog_layer("paravent-closegroup"),
            |_| {
                let (_, window, ids) = close_group_slot().with_untracked(Clone::clone);
                close_group::view(window, ids)
            },
        );

        let here = name.clone();
        layer_while(
            &output,
            move || screen_share::shown_on(&here),
            || dialog_layer("paravent-screenshare"),
            screen_share::view,
        );

        let here = name.clone();
        layer_while(
            &output,
            move || slot(&ADMIN_MENU_ON).with(|o| *o == here),
            || dialog_layer("paravent-adminmenu"),
            |output| admin_menu::view(output.name),
        );

        let here = name.clone();
        layer_while(
            &output,
            move || alt_tab::shown_on(&here),
            // The panel's grab has the keyboard and the pointer.
            || overlay_layer().input_region(InputRegion::Empty),
            |output| alt_tab::view(output.name),
        );

        layer_while(
            &output,
            move || saver_wanted.get(),
            overlay_layer,
            screen_saver::view,
        );
    });
}

fn game_window(app_id: &str, minimized: bool) -> bool {
    !minimized
        && (app_id == "gamescope"
            || app_id.strip_prefix("steam_app_").is_some_and(|id| {
                id.bytes().all(|b| b.is_ascii_digit()) && id.bytes().any(|b| b != b'0')
            }))
}

fn follow_idle() -> Signal<bool> {
    // Title and output changes must not restart the idle watch.
    let playing = memo(|| {
        toplevels()
            .active()
            .is_some_and(|window| game_window(&window.app_id, window.minimized))
    });
    watch_idle(
        move || {
            let (chosen, minutes) =
                settings().with(|s| (s.screensaver != "none", s.screensaver_minutes));
            (chosen && !crate::status::presenting() && !playing.get())
                .then(|| Duration::from_secs(minutes.max(1) as u64 * 60))
        },
        |delay| {
            let away = idle(delay);
            move || away.is_idle()
        },
    )
}

fn watch_idle<F: Fn() -> bool + 'static>(
    delay: impl Fn() -> Option<Duration> + 'static,
    start: impl Fn(Duration) -> F + 'static,
) -> Signal<bool> {
    let idle_now = signal(false);
    effect(move || {
        // Re-running this effect drops the child and its Idle before a new timeout starts.
        if let Some(delay) = delay() {
            let is_idle = start(delay);
            effect(move || idle_now.set(is_idle()));
        } else {
            idle_now.set(false);
        }
    });
    idle_now
}

fn first(args: &[String]) -> &str {
    args.first().map(String::as_str).unwrap_or("")
}

fn install_ipc() {
    ipc::handle("run", |function, args| {
        match function {
            "open" => run_open_on(""),
            "openOn" => run_open_on(first(args)),
            "toggleOn" => run_toggle_on(first(args)),
            "close" => run_close(),
            _ => return Err(format!("no function {function}")),
        }
        Ok(String::new())
    });
    ipc::handle("shutdown", |function, args| {
        match function {
            "openOn" => shutdown_open_on(first(args)),
            "close" => shutdown_close(),
            _ => return Err(format!("no function {function}")),
        }
        Ok(String::new())
    });
    ipc::handle("closegroup", |function, args| {
        match function {
            // The screen, the window's place on it (x, y, width, height), then the
            // identifiers of the group's windows.
            "ask" => {
                let number =
                    |i: usize| -> f32 { args.get(i).and_then(|v| v.parse().ok()).unwrap_or(0.0) };
                let window = close_group::Place {
                    x: number(1),
                    y: number(2),
                    width: number(3),
                    height: number(4),
                };
                close_group_ask(first(args), window, args.iter().skip(5).cloned().collect())
            }
            "close" => close_group_close(),
            _ => return Err(format!("no function {function}")),
        }
        Ok(String::new())
    });
    // The screen-cast portal's picker (`paravent-shell pick-source`): the request as one line of
    // JSON; the answer, once the user has chosen, is the chosen source's id.
    ipc::handle_later("screenshare", |function, args, reply| match function {
        "pick" => screen_share::ask(first(args), reply),
        _ => reply.send(Err(format!("no function {function}"))),
    });
    ipc::handle("adminmenu", |function, args| {
        match function {
            "toggle" => admin_menu_toggle_on(""),
            "toggleOn" => admin_menu_toggle_on(first(args)),
            "close" => admin_menu_close(),
            _ => return Err(format!("no function {function}")),
        }
        Ok(String::new())
    });
    ipc::handle("screensaver", |function, _| match function {
        "preview" => {
            preview_screen_saver();
            Ok(String::new())
        }
        _ => Err(format!("no function {function}")),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn visible_games_suspend_the_saver() {
        for id in ["steam_app_1426210", "gamescope"] {
            assert!(game_window(id, false));
            assert!(!game_window(id, true));
        }
        for id in [
            "gamescope-helper",
            "steam",
            "steam_app_",
            "steam_app_00",
            "steam_app_+1",
            "steam_app_1x",
        ] {
            assert!(!game_window(id, false), "{id}");
        }
    }

    #[test]
    fn leaving_a_game_replaces_the_idle_watch() {
        let (_, owner) = create_root(|| {
            let active = signal(Some("editor"));
            let playing = memo(move || active.get().is_some_and(|id| game_window(id, false)));
            let delay = Duration::from_secs(300);
            let timers = [signal(false), signal(false), signal(false)];
            let starts = Rc::new(Cell::new(0));
            let count = starts.clone();
            let away = watch_idle(
                move || (!playing.get()).then_some(delay),
                move |timeout| {
                    assert_eq!(timeout, delay);
                    let index = count.get();
                    count.set(index + 1);
                    move || timers[index].get()
                },
            );
            active.set(Some("browser"));
            assert_eq!(starts.get(), 1);
            for (index, next) in [Some("editor"), None].into_iter().enumerate() {
                timers[index].set(true);
                assert!(away.get());
                active.set(Some("steam_app_1426210"));
                active.set(Some("gamescope"));
                assert!(!away.get());
                assert_eq!(starts.get(), index + 1);
                active.set(next);
                assert_eq!(starts.get(), index + 2);
                assert!(!away.get());
                timers[index].set(false);
                timers[index].set(true);
                assert!(!away.get());
            }
            timers[2].set(true);
            assert!(away.get());
        });
        owner.dispose();
    }
}
