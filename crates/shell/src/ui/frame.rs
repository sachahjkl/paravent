//! The frame of the popups (the calendar, the network, the volume, Bluetooth, the
//! notifications, the Action Center, the menus) and of the tooltips.

use super::gradient::vertical_gradient;
use super::{clock_font, font};
use crate::theme::{is_kernel, item_radius, popup_radius, scheme, theme};
use anti_webui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// The drop shadow under a popup. The QML shell had none (Quickshell's popups could not);
/// this is Windows 7's soft one.
const POPUP_SHADOW: Color = rgba(0x00000047);

/// How long the pointer rests on something before its tooltip shows (the QML shell's).
const TOOLTIP_WAIT: Duration = Duration::from_millis(600);

/// The light line just inside the outline that every Windows 7 menu has, and the shadow.
fn frame_shadows(inner_line: Color) -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            spread: 1.0,
            color: inner_line,
            inset: true,
            ..Default::default()
        },
        BoxShadow {
            offset_y: 2.0,
            blur: 8.0,
            color: POPUP_SHADOW,
            ..Default::default()
        },
    ]
}

/// The box of a popup: a gradient from `popup_top` to `popup_bottom`, a 1 px `popup_outline`,
/// the `popup_inner_line` inside it, `popup_radius` corners and a drop shadow. A column; the
/// text in it has the theme's face, size and colour. The caller gives it its padding and
/// size, and puts it in a `popup()`.
pub fn popup_frame() -> Div {
    div()
        .flex()
        .flex_col()
        .border(1.0_f32)
        .select_none()
        .fill(|| {
            let c = scheme();
            vertical_gradient(&[(0.0, c.popup_top), (1.0, c.popup_bottom)])
        })
        .dyn_style(|s| {
            let c = scheme();
            s.rounded(popup_radius())
                .border_color(c.popup_outline)
                .shadows(frame_shadows(c.popup_inner_line))
                .font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text)
        })
}

/// The look of a tooltip: the popup's gradient with `item_radius` corners, outlined with the
/// accent in Kernel and with `popup_outline` in Aero, small text in the clock's face.
fn tooltip_box() -> Div {
    div()
        .flex()
        .flex_col()
        .border(1.0_f32)
        .select_none()
        .fill(|| {
            let c = scheme();
            vertical_gradient(&[(0.0, c.popup_top), (1.0, c.popup_bottom)])
        })
        .dyn_style(|s| {
            let c = scheme();
            let outline = if is_kernel() {
                c.selection_border
            } else {
                c.popup_outline
            };
            s.rounded(item_radius())
                .border_color(outline)
                .shadow(BoxShadow {
                    offset_y: 1.0,
                    blur: 4.0,
                    color: POPUP_SHADOW,
                    ..Default::default()
                })
                .font_family(clock_font())
                .text_size(theme().font_size_small)
                .text_color(c.text)
        })
}

/// The box of a tooltip ([`tooltip_box`]), its lines kept as they are. For a tooltip with more
/// than a line of text in it; see [`shell_tooltip`] for one of text.
pub fn tooltip_frame() -> Div {
    tooltip_box().px(8.0_f32).py(5.0_f32).whitespace_nowrap()
}

/// `target` with a tooltip of `label` (lines split by `\n`): it shows once the pointer has
/// rested on `target` for 600 ms, `placement` from it, and goes when the pointer leaves or
/// presses. For something on the bar, give `away_from_bar(Align::Center)`. The text is read
/// while the pointer rests there: an empty text opens no popup, and a text that turns empty
/// closes it. `target` is what comes back.
///
/// Not AntiWebUI's `tooltip_with`: it opens its popup whatever the look builds, so an empty
/// label still left an empty surface over the target (a running program's taskbar button,
/// between the button and its thumbnails).
pub fn shell_tooltip(
    target: Div,
    placement: Placement,
    label: impl Fn() -> String + 'static,
) -> Div {
    let label: Rc<dyn Fn() -> String> = Rc::new(label);
    let wanted = label.clone();
    on_rest(
        target,
        placement,
        move || !wanted().is_empty(),
        move || {
            let label = label.clone();
            tooltip_frame()
                .child(text(move || label()))
                .access(|a| a.role(Role::Tooltip))
        },
    )
}

/// `target` with a tooltip that `content` fills, in a tooltip's box that wraps its text and is
/// at most `max_width` wide. It shows and goes as [`shell_tooltip`]'s does; `content` runs
/// only once the pointer has rested on `target`.
pub fn rich_tooltip(
    target: Div,
    placement: Placement,
    max_width: f32,
    content: impl Fn() -> Div + 'static,
) -> Div {
    on_rest(
        target,
        placement,
        || true,
        move || {
            tooltip_box()
                .p(8.0_f32)
                .max_w(max_width)
                .child(content())
                .access(|a| a.role(Role::Tooltip))
        },
    )
}

/// The timer and the popup that both tooltips share: `build` makes the popup's box once the
/// pointer has rested on `target` and while `wanted` says so.
fn on_rest(
    target: Div,
    placement: Placement,
    wanted: impl Fn() -> bool + 'static,
    build: impl Fn() -> Div + 'static,
) -> Div {
    let build: Rc<dyn Fn() -> Div> = Rc::new(build);
    let gap = untrack(|| theme().popup_gap) as i32 + 2;
    let resting = signal(false);
    let wait: Rc<Cell<Option<Timeout>>> = Rc::default();
    let stop = {
        let wait = wait.clone();
        move || {
            if let Some(t) = wait.take() {
                t.cancel();
            }
        }
    };
    let hover_stop = stop.clone();
    target
        .on_hover(move |inside| {
            hover_stop();
            if inside {
                wait.set(Some(set_timeout(TOOLTIP_WAIT, move || {
                    // The target can be gone by then (a search's rows change under the pointer).
                    if resting.is_alive() {
                        resting.set(true);
                    }
                })));
            } else {
                resting.set(false);
            }
        })
        .on_pointer_down(move |_| {
            stop();
            resting.set(false);
        })
        // `wanted` is only read while the pointer rests: no work for the other targets.
        .child(show(
            move || resting.get() && wanted(),
            move || {
                popup()
                    .kind(PopupKind::Tooltip)
                    .placement(placement)
                    .gap(gap)
                    .child(build())
            },
        ))
}
