//! The Start menu and the launcher (QML `StartMenu`, `Launcher`, `StartMenuState`,
//! `StartMenuIpc` and their layers in `shell.qml`).
//!
//! One piece of state serves the whole shell: the menu has a layer on each screen, but only one
//! of them is open at a time. The launcher (Super+Shift+D) is the menu's search alone, on the
//! focused screen. The menu and the launcher are never open together.
//!
//! The layers:
//!
//! - the click-catcher of each screen ([`crate::catcher`]), under the menu and over the bar,
//!   which closes the menu and the launcher;
//! - the menu of each screen, on the bar's side, mapped at all times and empty while closed: as
//!   the catcher, it is not unmapped;
//! - while the launcher is open: the launcher's panel.

mod appearance;
mod launcher;
mod menu;
mod places;
pub mod power;
mod search;
mod user_tile;

pub use user_tile::{user_picture, user_tile};

use crate::settings::settings;
use crate::theme::{Theme, bar_at_top, bar_theme, menu_tile_overhang, start_is_i3};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use std::cell::Cell;

/// Which screen shows what, by connector name.
#[derive(Clone, Copy)]
struct State {
    /// The screen that shows the Start menu; "" for none.
    open_on: Signal<String>,
    launcher_open: Signal<bool>,
    /// The screen of the launcher (the focused one).
    launcher_screen: Signal<String>,
}

thread_local! {
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
}

fn state() -> State {
    STATE.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (s, _) = create_root(|| State {
                open_on: signal(String::new()),
                launcher_open: signal(false),
                launcher_screen: signal(String::new()),
            });
            cell.set(Some(s));
            s
        })
    })
}

/// The screen named, or the main screen for "".
fn screen_or_main(output_name: &str) -> String {
    if output_name.is_empty() {
        crate::desktop::primary_output_name()
    } else {
        output_name.to_owned()
    }
}

/// Opens the Start menu on a screen, by name ("": the main screen). The launcher closes.
pub fn open_on(output_name: &str) {
    let s = state();
    s.launcher_open.set(false);
    s.open_on.set(screen_or_main(output_name));
}

/// Closes the Start menu, wherever it is open.
pub fn close() {
    state().open_on.set(String::new());
}

/// Opens the Start menu on a screen, by name ("": the main screen), or closes it there.
pub fn toggle_on(output_name: &str) {
    let name = screen_or_main(output_name);
    if untrack(|| is_open_on(&name)) {
        close();
    } else {
        open_on(&name);
    }
}

/// The Start menu is open on that screen. Reading it tracks it.
pub fn is_open_on(output_name: &str) -> bool {
    state().open_on.with(|o| o == output_name)
}

/// Opens the launcher on a screen, by name ("": the main screen). The Start menu closes.
pub fn open_launcher(output_name: &str) {
    let s = state();
    s.open_on.set(String::new());
    s.launcher_screen.set(screen_or_main(output_name));
    s.launcher_open.set(true);
}

pub fn close_launcher() {
    state().launcher_open.set(false);
}

pub fn toggle_launcher(output_name: &str) {
    if state().launcher_open.get_untracked() {
        close_launcher();
    } else {
        open_launcher(output_name);
    }
}

/// The height of a row of the menu, large or compact (the "large icons" setting).
fn row_height(t: Theme) -> f32 {
    if settings().with(|s| s.start_menu_large_icons) {
        t.menu_row_height
    } else {
        t.menu_row_height_small
    }
}

/// The height of the menu's glass, large or compact.
fn menu_height() -> f32 {
    let t = appearance::start::theme();
    if settings().with(|s| s.start_menu_large_icons) {
        t.menu_height
    } else {
        t.menu_height_small
    }
}

/// The IPC targets, the click-catcher and the menu's layers on each screen, and the launcher's.
/// Call once, from the root, after the taskbars have opened: the click-catcher must stand over
/// the bar.
pub fn install() {
    let _ = state();
    ipc();
    // Every screen's catcher: a press on any screen closes the menu. The bar closes it itself on
    // a press on it (taskbar::close_start_menu_from_bar).
    crate::catcher::claim(
        |_| state().open_on.with(|o| !o.is_empty()),
        crate::catcher::Reach::OutsideBar,
        close,
    );
    // The launcher is not the bar's: a press on the bar closes it too.
    crate::catcher::claim(
        |screen| state().launcher_open.get() && launcher_output().is_some_and(|o| o.name == screen),
        crate::catcher::Reach::Screen,
        close_launcher,
    );
    for_each_output(|output| {
        // Before the menu's layer, to stand under it.
        crate::catcher::open(&output);
        menu_layer(output);
    });
    launcher_layers();
}

fn ipc() {
    crate::ipc::handle("startmenu", |function, args| {
        let screen = args.first().map(String::as_str).unwrap_or("");
        match function {
            "open" => open_on(""),
            "openOn" => open_on(screen),
            "close" | "closeOn" => close(),
            "toggle" => toggle_on(""),
            "toggleOn" => toggle_on(screen),
            _ => return Err(format!("no function {function}")),
        }
        Ok(String::new())
    });
    crate::ipc::handle("launcher", |function, args| {
        let screen = args.first().map(String::as_str).unwrap_or("");
        match function {
            "open" => open_launcher(""),
            "openOn" => open_launcher(screen),
            "close" => close_launcher(),
            "toggle" => toggle_launcher(""),
            "toggleOn" => toggle_launcher(screen),
            _ => return Err(format!("no function {function}")),
        }
        Ok(String::new())
    });
}

/// Where the menu's layer stands: on the bar's side, by the screen's left edge, past the bar.
fn menu_place() -> (Anchor, Margin) {
    let t = appearance::start::theme();
    let past_bar = (bar_theme().taskbar_height + t.menu_margin).round() as i32;
    let margin = Margin {
        top: if bar_at_top() { past_bar } else { 0 },
        bottom: if bar_at_top() { 0 } else { past_bar },
        left: t.menu_margin.round() as i32,
        right: 0,
    };
    let edge = if bar_at_top() {
        Anchor::TOP
    } else {
        Anchor::BOTTOM
    };
    (edge | Anchor::LEFT, margin)
}

/// The menu's size: room above the glass for the account picture, which stands over its top
/// edge.
fn menu_size() -> (i32, i32) {
    let t = appearance::start::theme();
    (
        t.menu_width.round() as i32,
        (menu_height() + menu_tile_overhang()).round() as i32,
    )
}

/// The menu's layer on a screen: mapped at all times, empty and letting clicks through while
/// the menu is closed. Closed, it is one pixel: the compositor masks the glass to what the
/// layer draws, but it still blurs the layer's whole area each time what is under it changes
/// (a program animating under a closed menu cost a blur per frame).
fn menu_layer(output: Output) {
    let name = output.name.clone();
    let open = memo(move || is_open_on(&name));
    let (anchor, margin) = untrack(menu_place);
    let content_name = output.name.clone();
    let layer = open_layer(
        LayerOptions::new()
            .layer(Layer::Top)
            .anchor(anchor)
            .margin(margin)
            .size(1, 1)
            .exclusive(Exclusive::Ignore)
            .keyboard(Keyboard::None)
            .input_region(InputRegion::Empty)
            .output(&output)
            .namespace("paravent-start"),
        move || {
            let i3 = memo(start_is_i3);
            div().size_full().child(show(
                move || open.get(),
                move || {
                    let name = content_name.clone();
                    dyn_view(move || {
                        i3.get();
                        untrack(|| menu::start_menu(name.clone()))
                    })
                },
            ))
        },
    );
    effect(move || {
        let (anchor, margin) = menu_place();
        let (width, height) = if open.get() { menu_size() } else { (1, 1) };
        layer.set_anchor(anchor);
        layer.set_margin(margin);
        layer.set_size(LayerSize::Fixed(width), LayerSize::Fixed(height));
        if open.get() {
            layer.set_input_region(InputRegion::Full);
            layer.set_keyboard(Keyboard::OnDemand);
        } else {
            layer.set_input_region(InputRegion::Empty);
            layer.set_keyboard(Keyboard::None);
        }
    });
}

/// The screen of the launcher: the one asked for, else the first. Reading it tracks it.
fn launcher_output() -> Option<Output> {
    let wanted = state().launcher_screen.get();
    let all = outputs();
    all.iter()
        .find(|o| o.name == wanted)
        .or_else(|| all.first())
        .cloned()
}

/// The launcher's panel while it is open, as tall as it ever gets so that it is not resized at
/// each key. Its screen's catcher closes it on a press outside it.
fn launcher_layers() {
    effect(|| {
        if !state().launcher_open.get() {
            return;
        }
        let Some(output) = launcher_output() else {
            return;
        };
        untrack(move || {
            let (width, height) = launcher::window_size(&output);
            let content_output = output.clone();
            let layer = open_layer(
                LayerOptions::new()
                    .layer(Layer::Overlay)
                    .anchor(Anchor::TOP)
                    .margin(launcher::window_margin(&output))
                    .size(width, height)
                    .exclusive(Exclusive::Ignore)
                    .keyboard(Keyboard::Exclusive)
                    .output(&output)
                    .namespace("paravent-launcher"),
                move || launcher::launcher(content_output),
            );
            effect(move || {
                let (width, height) = launcher::window_size(&output);
                layer.set_margin(launcher::window_margin(&output));
                layer.set_size(LayerSize::Fixed(width), LayerSize::Fixed(height));
            });
        });
    });
}
