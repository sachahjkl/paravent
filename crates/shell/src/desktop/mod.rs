//! The desktop of each screen (the wallpaper and desktop layers of `shell.qml`): the picture, the
//! icons, the sticky notes made on that screen and, on the main screen, the gadgets.
//!
//! The desktop is a background layer that asks for no blur (`no_blur`). It takes the keyboard when
//! clicked, for Delete, F2, Return and Ctrl+A, and holds it while an icon is renamed or a note is
//! typed in. Its right-click menu opens in an overlay layer of its own, kept mapped over the work
//! area: see `src/md/features/desktop-menu.md`.

mod file_actions;
mod file_types;
pub(crate) mod files;
pub(crate) mod gadgets;
mod icons;
mod notes;
mod open_with;
mod preview;
mod properties;
mod recycle;
pub(crate) mod transfers;
pub mod wallpaper;

use crate::catcher::{self, Reach};
use crate::settings::settings;
use crate::theme::bar_at_top;
use crate::ui::popup_menu_sized;
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use icons::{Desk, ICONS_MIME, IconDrag, dragged_icons, end_drag};

/// Opens the desktop of `output`. Call it for each output, from the shell's root (as
/// `for_each_output` does): the first call starts what every desktop shares (the folder's
/// watcher, the notes, the slide show) in roots of their own.
pub fn open(output: Output) {
    files::install();
    file_types::install();
    // The clipboard is watched from now: the menu's Paste reads what it holds at once.
    let _ = clipboard();
    notes::install();
    wallpaper::install_slideshow();

    let desk = Desk::new(output.name.clone());
    let layer = open_layer(
        LayerOptions::background()
            .output(&output)
            .namespace("no_blur")
            .keyboard(Keyboard::OnDemand),
        move || view(desk),
    );
    // The keyboard stays with the desktop while an icon is renamed or a note is typed in. Only
    // the desktop of the screen that shows them asks: with two layers that ask for it at once,
    // the compositor gives it to one of them, often the other screen's.
    let screen = output.name.clone();
    let holds = memo(move || desk.rename_key.with(|k| !k.is_empty()) || notes::editing_on(&screen));
    effect(move || {
        layer.set_keyboard(if holds.get() {
            Keyboard::Exclusive
        } else {
            Keyboard::OnDemand
        });
    });

    // The menu's layer stays mapped, with no input and no keyboard while no menu is open: an
    // opening then draws in the next frame, with no new surface to configure first. It keeps out
    // of the bar's room, so the menu placed inside it never covers the taskbar.
    let menu_open = memo(move || desk.menu.with(Option::is_some));
    let menu = open_layer(
        LayerOptions::new()
            .layer(Layer::Overlay)
            .anchor(Anchor::ALL)
            .exclusive(Exclusive::None)
            .keyboard(Keyboard::None)
            .input_region(InputRegion::Empty)
            .output(&output)
            .namespace("no_blur"),
        move || menu_layer(desk),
    );
    effect(move || {
        let open = menu_open.get();
        menu.set_input_region(if open {
            InputRegion::Full
        } else {
            InputRegion::Empty
        });
        menu.set_keyboard(if open {
            Keyboard::Exclusive
        } else {
            Keyboard::None
        });
    });
    // A press on the bar, which the menu's layer leaves out, closes it too.
    let screen = output.name.clone();
    catcher::claim(
        move |on| on == screen && menu_open.get(),
        Reach::Screen,
        move || desk.close_menu(),
    );
}

/// Where a menu `size` asked for at `point` goes in a work area `area`, all in logical pixels:
/// below and to the right of the point, to its left when it has no room on the right, above it
/// when it has no room below, then kept inside the area.
fn menu_place(point: (f32, f32), size: (f32, f32), area: (f32, f32)) -> (f32, f32) {
    let ((x, y), (w, h)) = (point, size);
    let x = if x + w > area.0 && x - w >= 0.0 {
        x - w
    } else {
        x
    };
    let y = if y + h > area.1 && y - h >= 0.0 {
        y - h
    } else {
        y
    };
    (x.min(area.0 - w).max(0.0), y.min(area.1 - h).max(0.0))
}

/// The main screen: the one `primary_screen` (else `SHOJIWM_DESKTOP_PRIMARY_SCREEN`) names, when it
/// is connected, else the first output. It is not the screen with the focus: it is where the
/// shell puts what has no screen of its own (the gadgets, the icons without a place). Reading
/// it tracks the settings and the outputs.
pub fn primary_output_name() -> String {
    let mut wanted = settings().with(|s| s.primary_screen.clone());
    if wanted.is_empty() {
        wanted = std::env::var("SHOJIWM_DESKTOP_PRIMARY_SCREEN").unwrap_or_default();
    }
    let list = outputs();
    if !wanted.is_empty() && list.iter().any(|o| o.name == wanted) {
        return wanted;
    }
    list.into_iter().next().map(|o| o.name).unwrap_or_default()
}

/// A point of a drop, from window physical pixels to the desktop's logical ones.
fn logical(position: PointF) -> (f32, f32) {
    let scale = untrack(|| window_scale().as_f32());
    (position.x / scale, position.y / scale)
}

/// The desktop: the picture, the icons, the notes and the gadgets. Whatever is dropped on it
/// lands here: the shell's own icons from this screen (an [`IconDrag`]) or another
/// ([`ICONS_MIME`]), and files from other programs.
fn view(desk: Desk) -> Div {
    let screen = desk.screen.get_untracked();
    let on_primary = move || primary_output_name() == screen;
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(wallpaper::BACKDROP)
        .on_resized(move |w, h| desk.area.set_if_changed((w, h)))
        // The bar's popups close on a press here: their grab only sees presses outside the shell.
        .on_pointer_down(|_| crate::taskbar::close_all_popups())
        // A note keeps the keyboard until the pointer goes to a window or a panel: the desktop
        // is then under it no more.
        .on_hover(|inside| {
            if !inside {
                notes::stop_editing();
            }
        })
        .drop_target(move |drag: &IconDrag, e: &DropEvent| {
            let (x, y) = logical(e.position);
            desk.drop_icons(drag, x, y, e.action == DragAction::Copy);
            end_drag();
        })
        .on_drop_data(ICONS_MIME, move |_, e| {
            if let Some(drag) = dragged_icons() {
                let (x, y) = logical(e.position);
                desk.drop_icons(&drag, x, y, e.action == DragAction::Copy);
            }
            end_drag();
        })
        .on_drop_files(move |paths, e| {
            let (x, y) = logical(e.position);
            let paths: Vec<String> = paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            desk.drop_files(&paths, x, y, e.action == DragAction::Copy);
        })
        .on_drag_over(move |_: &IconDrag, e: &DropEvent| {
            let (x, y) = logical(e.position);
            desk.drag_moved(x, y);
        })
        .on_drag_over(move |_: &ExternalDrag, e: &DropEvent| {
            let (x, y) = logical(e.position);
            desk.drag_moved(x, y);
        })
        .on_drag_hover(move |inside| {
            if !inside {
                desk.drag_left();
            }
        })
        .child(wallpaper::view(desk.screen.get_untracked()))
        .child(icons::view(desk))
        .child(notes::view(desk))
        .child(show(on_primary, move || gadgets::view(desk.area)))
}

/// The layer of the desktop's menu: the menu where the pointer was pressed. A press outside of
/// it closes it.
fn menu_layer(desk: Desk) -> Div {
    // The layer's size: the work area. The desktop's point is moved by the bar's room above.
    let work = signal((0.0f32, 0.0f32));
    let size = signal(None::<(f32, f32)>);
    let at = signal(None::<RectI>);
    let root = node_ref();
    effect(move || {
        let Some(point) = desk.menu.with(|m| m.as_ref().map(|m| m.point)) else {
            // The next menu measures itself again.
            size.set_if_changed(None);
            at.set_if_changed(None);
            return;
        };
        let (width, height) = work.get();
        let above = desk.area.get().1 - height;
        let above = if bar_at_top() { above.max(0.0) } else { 0.0 };
        let point = (point.0, point.1 - above);
        let (x, y) = match size.get() {
            Some(size) => menu_place(point, size, (width, height)),
            None => point,
        };
        // The anchor in window pixels, one pixel high, just above the menu's top.
        let scale = window_scale().as_f32();
        let (px, py) = ((x * scale).round() as i32, (y * scale).round() as i32);
        at.set_if_changed(Some(RectI::new(px, py - 1, 1, 1)));
    });
    // The menu has no grab (`PopupKind::Bubble`): a press anywhere else on this layer, which
    // covers the work area, closes it. The backdrop stands beside the menu, not around it, so a
    // press in the menu does not reach it.
    let backdrop = div()
        .absolute()
        .inset(0.0)
        .on_pointer_down(move |_| desk.close_menu())
        .on_aux_click(move |_| desk.close_menu());
    div()
        .size_full()
        .relative()
        .on_resized(move |w, h| work.set_if_changed((w, h)))
        // The layer has the keyboard while a menu is open, and holds the focus for Escape.
        .focusable()
        .node_ref(root)
        .on_key_down(move |e| {
            if e.key == Key::Named(NamedKey::Escape) {
                desk.close_menu();
                e.prevent_default();
            }
        })
        .child(backdrop)
        .child(popup_menu_sized(
            move || desk.menu.with(Option::is_some) && at.with(Option::is_some),
            move || desk.close_menu(),
            // Inside this layer, which takes every press around the menu: no grab, which the layer
            // could not make anyway, never having had a press of its own.
            MenuOptions::new().at(at).kind(PopupKind::Bubble),
            move || desk.menu_lines(),
            move |w, h| {
                size.set_if_changed(Some((w, h)));
                // The menu takes the focus as it opens, and a bubble has no key handling of its
                // own: the layer takes it back once the menu is laid out, which is after that.
                root.focus();
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::menu_place;

    #[test]
    fn a_menu_opens_below_and_right_of_the_pointer_when_it_fits() {
        assert_eq!(
            menu_place((100.0, 100.0), (200.0, 300.0), (1920.0, 1040.0)),
            (100.0, 100.0)
        );
    }

    #[test]
    fn a_menu_without_room_opens_left_of_and_above_the_pointer() {
        assert_eq!(
            menu_place((1900.0, 1000.0), (200.0, 300.0), (1920.0, 1040.0)),
            (1700.0, 700.0)
        );
    }

    #[test]
    fn a_menu_with_room_on_no_side_stays_inside_the_work_area() {
        assert_eq!(
            menu_place((150.0, 200.0), (200.0, 300.0), (300.0, 400.0)),
            (100.0, 100.0)
        );
    }
}
