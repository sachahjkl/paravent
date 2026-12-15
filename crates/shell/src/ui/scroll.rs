//! A scrollable viewport with the bar drawn in the shell's look.
//!
//! The bar stands beside the viewport so its gutter can stay reserved when the content fits.

use super::gradient::horizontal_gradient;
use crate::settings::appearance::{Look, Part, resolved};
use crate::settings::{dark, settings};
use crate::theme_values::{I3_SCHEME, MODUS_SCHEME};
use anti_webui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// The width of the bar and the height of each arrow button.
const THICKNESS: f32 = 17.0;
/// The shortest the thumb gets, as a fraction of the track (Qt's `minimumSize`).
const MINIMUM_THUMB: f32 = 0.08;
/// A held arrow starts to repeat after this, then steps at the second interval.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(60);
/// An arrow steps a tenth of the content, as Qt's `increase()` does.
const STEP: f32 = 0.1;

/// The QML bar's colours, which are its own (`Scheme` has none for it).
struct BarColours {
    trough: [Color; 3],
    trough_border: Color,
    /// The border of an arrow while the bar is lit, and of the thumb at rest.
    lit_border: Color,
    thumb_border: Color,
    /// The border of what is under the pointer.
    hot_border: Color,
    arrow_lit: [Color; 2],
    arrow_hot: [Color; 2],
    arrow_pressed: [Color; 2],
    glyph: Color,
    glyph_hot: Color,
    thumb_rest: [Color; 4],
    thumb_hot: [Color; 4],
    thumb_pressed: [Color; 4],
    thumb_line: Color,
    grip: Color,
    grip_lit: Color,
}

const LIGHT: BarColours = BarColours {
    trough: [rgb(0xe3e3e3), rgb(0xf1f1f1), rgb(0xe3e3e3)],
    trough_border: rgb(0xd7d7d7),
    lit_border: rgb(0x9da8b2),
    thumb_border: rgb(0x9b9b9b),
    hot_border: rgb(0x3c7fb1),
    arrow_lit: [rgb(0xf3f3f3), rgb(0xdcdcdc)],
    arrow_hot: [rgb(0xe3f4fc), rgb(0xc6e8fa)],
    arrow_pressed: [rgb(0xc2e4f6), rgb(0xa9d9f2)],
    glyph: rgb(0x606060),
    glyph_hot: rgb(0x1c5180),
    thumb_rest: [rgb(0xf3f3f3), rgb(0xe8e8e8), rgb(0xd9d9d9), rgb(0xcdcdcd)],
    thumb_hot: [rgb(0xe3f4fc), rgb(0xd0ecfa), rgb(0xbde4f8), rgb(0xa9dcf6)],
    thumb_pressed: [rgb(0xcde9f8), rgb(0xb4def4), rgb(0x9fd4f0), rgb(0x8ccaec)],
    thumb_line: rgba(0xffffff66),
    grip: rgb(0x8e8e8e),
    grip_lit: rgb(0x3c7fb1),
};

const DARK: BarColours = BarColours {
    trough: [rgb(0x26303a), rgb(0x2c3743), rgb(0x26303a)],
    trough_border: rgb(0x1b232b),
    lit_border: rgb(0x56687a),
    thumb_border: rgb(0x56687a),
    hot_border: rgb(0x4b8fd0),
    arrow_lit: [rgb(0x3a4855), rgb(0x313e4a)],
    arrow_hot: [rgb(0x2a4660), rgb(0x223c53)],
    arrow_pressed: [rgb(0x2d5578), rgb(0x244a6b)],
    glyph: rgb(0xa7b4c0),
    glyph_hot: rgb(0xcfe6fa),
    thumb_rest: [rgb(0x4a5967), rgb(0x43515e), rgb(0x3c4955), rgb(0x36424d)],
    thumb_hot: [rgb(0x365b7d), rgb(0x305273), rgb(0x2a4968), rgb(0x25415d)],
    thumb_pressed: [rgb(0x3c6890), rgb(0x355f85), rgb(0x2e5579), rgb(0x284d6f)],
    thumb_line: rgba(0xffffff1f),
    grip: rgb(0x22303c),
    grip_lit: rgb(0x9cc8ee),
};

fn colours() -> &'static BarColours {
    if dark() { &DARK } else { &LIGHT }
}

fn aero_corner(radius: f32) -> f32 {
    if settings().with(|s| s.square_corners) {
        0.0
    } else {
        radius
    }
}

/// Where the thumb is, in logical pixels from the top of the bar.
#[derive(Clone, Copy, PartialEq)]
struct Thumb {
    top: f32,
    length: f32,
    /// How far the content scrolls for a pixel the thumb moves.
    ratio: f32,
}

/// Scroll vertically when the content is taller than the viewport.
pub fn themed_scroll(content: impl IntoView) -> Div {
    themed_scroll_for(content, Part::Controls)
}

pub(crate) fn themed_scroll_for(content: impl IntoView, part: Part) -> Div {
    scroll(content, move || resolved(part), false, |_| None)
}

/// Keep the content width stable when the scrollbar appears or disappears.
pub fn themed_scroll_gutter(content: impl IntoView) -> Div {
    scroll(content, controls_look, true, |_| None)
}

/// Restore the offset once layout gives the viewport its bounds.
pub(crate) fn themed_scroll_gutter_restore(
    content: Div,
    start: f32,
    mounted: impl FnOnce(NodeRef) + 'static,
) -> Div {
    let mounted = Cell::new(Some(mounted));
    scroll(content, controls_look, true, move |view| {
        let mounted = mounted.take()?;
        if start > 0.0 {
            view.scroll_to(0.0, start);
        }
        mounted(view);
        Some(view.scroll_offset().y)
    })
}

fn controls_look() -> Look {
    resolved(Part::Controls)
}

fn scroll(
    content: impl IntoView,
    look: impl Fn() -> Look + 'static,
    gutter: bool,
    restore: impl Fn(NodeRef) -> Option<f32> + 'static,
) -> Div {
    let view = node_ref();
    let offset = signal(0.0f32);
    let view_height = signal(0.0f32);
    let content_height = signal(0.0f32);
    let viewport = div()
        .flex_1()
        .min_w(0.0)
        .min_h(0.0)
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .scrollbar_color(Color::TRANSPARENT)
        .node_ref(view)
        .on_scrolled(move |p| offset.set(p.y))
        .on_resized(move |_, h| {
            view_height.set(h);
            if let Some(restored) = restore(view) {
                offset.set_if_changed(restored);
            }
        })
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .on_resized(move |_, h| content_height.set(h))
                .child(content),
        );
    let overflows = memo(move || content_height.get() > view_height.get() + 0.5);
    let look = memo(look);
    let shown_bar = show(
        move || overflows.get(),
        move || dyn_view(move || bar(look.get(), view, offset, view_height, content_height)),
    );
    let side = if gutter {
        // A row: the bar, when it shows, takes the gutter's height.
        div()
            .flex_none()
            .w(THICKNESS)
            .flex()
            .flex_row()
            .child(shown_bar)
            .into_view()
    } else {
        shown_bar.into_view()
    };
    div()
        .flex()
        .flex_row()
        .min_h(0.0)
        .child(viewport)
        .child(side)
}

fn bar(
    look: Look,
    view: NodeRef,
    offset: Signal<f32>,
    view_height: Signal<f32>,
    content_height: Signal<f32>,
) -> Div {
    let bar_ui = Interaction::new();
    let dragging = signal(false);
    let drag_from = signal(0.0f32);
    let arrow_height = if look == Look::Aero { THICKNESS } else { 0.0 };
    let thumb = memo(move || {
        let (view_h, content_h) = (view_height.get(), content_height.get());
        let track = (view_h - 2.0 * arrow_height).max(0.0);
        let length = (track * view_h / content_h.max(1.0))
            .max(track * MINIMUM_THUMB)
            .min(track);
        let range = (content_h - view_h).max(0.0);
        let room = (track - length).max(0.0);
        let top = arrow_height
            + if range > 0.0 {
                room * offset.get() / range
            } else {
                0.0
            };
        Thumb {
            top,
            length,
            ratio: if room > 0.0 { range / room } else { 0.0 },
        }
    });
    let scroll_by = move |by: f32| {
        view.scroll_to(0.0, offset.get_untracked() + by);
    };
    // A press on the trough pages towards it.
    let page = move |e: &PointerEvent| {
        let y = e.local.y / window_scale().as_f32();
        let t = untrack(|| thumb.get());
        let page = view_height.get_untracked();
        if y < t.top {
            scroll_by(-page);
        } else if y > t.top + t.length {
            scroll_by(page);
        }
    };
    let border = if look == Look::I3 { 0.0_f32 } else { 1.0 };
    // Measure the thumb from the bar's outer edge, including its border.
    let thumb_box = div()
        .absolute()
        .left(-border)
        .w(THICKNESS)
        .flex()
        .items_center()
        .justify_center()
        .grab_threshold(0.0)
        .on_click(|e| e.stop_propagation())
        .on_grab(move |e| match e.phase {
            GrabPhase::Start => {
                drag_from.set(offset.get_untracked());
                dragging.set(true);
            }
            GrabPhase::Move => {
                let to = drag_from.get_untracked() + e.total.y * untrack(|| thumb.get()).ratio;
                view.scroll_to(0.0, to);
            }
            GrabPhase::End | GrabPhase::Cancel => dragging.set(false),
        })
        .dyn_style(move |s| {
            let t = thumb.get();
            s.top(t.top - border).h(t.length)
        });
    let track = div()
        .relative()
        .flex_none()
        .w(THICKNESS)
        .border(border)
        .select_none()
        .interaction(bar_ui)
        .on_click(page);

    let (scheme, rest, hover, pressed) = match look {
        Look::Aero => {
            return aero_bar(
                track,
                thumb_box,
                thumb,
                bar_ui,
                dragging,
                content_height,
                scroll_by,
            );
        }
        Look::Modus => (
            MODUS_SCHEME,
            MODUS_SCHEME.text_muted,
            MODUS_SCHEME.link,
            MODUS_SCHEME.text,
        ),
        Look::I3 => (
            I3_SCHEME,
            I3_SCHEME.field_focus,
            I3_SCHEME.link,
            I3_SCHEME.text,
        ),
    };
    let thumb_ui = Interaction::new();
    track
        .bg(scheme.field)
        .border_color(scheme.field_border)
        .child(
            thumb_box.interaction(thumb_ui).child(
                div()
                    .w(THICKNESS - 6.0)
                    .h_full()
                    .pointer_events_none()
                    .dyn_style(move |s| {
                        s.bg(if dragging.get() {
                            pressed
                        } else if thumb_ui.hovered() {
                            hover
                        } else {
                            rest
                        })
                    }),
            ),
        )
}

fn aero_bar(
    track: Div,
    thumb_box: Div,
    thumb: Memo<Thumb>,
    bar_ui: Interaction,
    dragging: Signal<bool>,
    content_height: Signal<f32>,
    scroll_by: impl Fn(f32) + Copy + 'static,
) -> Div {
    let lit = move || bar_ui.hovered() || dragging.get();
    let grip = div()
        .flex()
        .flex_col()
        .gap(1.0_f32)
        .dyn_style(move |s| {
            if thumb.get().length > 20.0 {
                s
            } else {
                s.hidden()
            }
        })
        .children((0..4).map(move |_| {
            div().w(7.0).h(1.0).dyn_style(move |s| {
                let c = colours();
                s.bg(if lit() { c.grip_lit } else { c.grip })
            })
        }));
    let thumb_box = thumb_box
        .border(1.0_f32)
        .fill(move || {
            let c = colours();
            let stops = if dragging.get() {
                c.thumb_pressed
            } else if bar_ui.hovered() {
                c.thumb_hot
            } else {
                c.thumb_rest
            };
            horizontal_gradient(&[
                (0.0, stops[0]),
                (0.45, stops[1]),
                (0.55, stops[2]),
                (1.0, stops[3]),
            ])
        })
        .dyn_style(move |s| {
            let c = colours();
            s.rounded(aero_corner(3.0))
                .border_color(if lit() { c.hot_border } else { c.thumb_border })
                .shadow(BoxShadow {
                    spread: 1.0,
                    color: c.thumb_line,
                    inset: true,
                    ..Default::default()
                })
        })
        .child(grip);
    let step = move || content_height.get_untracked() * STEP;
    track
        .fill(|| {
            let c = colours();
            horizontal_gradient(&[(0.0, c.trough[0]), (0.5, c.trough[1]), (1.0, c.trough[2])])
        })
        .dyn_style(|s| s.border_color(colours().trough_border))
        .child(arrow(false, lit, Rc::new(move || scroll_by(-step()))))
        .child(arrow(true, lit, Rc::new(move || scroll_by(step()))))
        .child(thumb_box)
}

/// An arrow button at an end of the bar: `down` at the bottom. It steps once when clicked, and
/// again and again while it is held.
fn arrow(down: bool, bar_lit: impl Fn() -> bool + 'static, step: Rc<dyn Fn()>) -> Div {
    let bar_lit = Rc::new(bar_lit);
    let lit_for_border = bar_lit.clone();
    let ui = Interaction::new();
    let held = signal(false);
    let repeat = step.clone();
    let el = div().absolute().left(-1.0).w(THICKNESS).h(THICKNESS);
    let el = if down { el.bottom(-1.0) } else { el.top(-1.0) };
    el.border(1.0_f32)
        .flex()
        .items_center()
        .justify_center()
        .interaction(ui)
        .on_active(move |on| {
            held.set(on);
            if on {
                repeat_while(held, repeat.clone(), REPEAT_AFTER);
            }
        })
        .on_click(move |e| {
            e.stop_propagation();
            step();
        })
        .fill(move || {
            let c = colours();
            let stops = if ui.pressed() {
                c.arrow_pressed
            } else if ui.hovered() {
                c.arrow_hot
            } else if bar_lit() {
                c.arrow_lit
            } else {
                [Color::TRANSPARENT; 2]
            };
            horizontal_gradient(&[(0.0, stops[0]), (1.0, stops[1])])
        })
        .dyn_style(move |s| {
            let c = colours();
            let border = if ui.hovered() {
                c.hot_border
            } else if lit_for_border() {
                c.lit_border
            } else {
                Color::TRANSPARENT
            };
            s.rounded(aero_corner(2.0))
                .border_color(border)
                .text_color(if ui.hovered() { c.glyph_hot } else { c.glyph })
        })
        .child(text(if down { "\u{25BC}" } else { "\u{25B2}" }).text_size(7.0_f32))
}

/// Runs `step` after `wait`, then every [`REPEAT_EVERY`], for as long as `held` stays true.
fn repeat_while(held: Signal<bool>, step: Rc<dyn Fn()>, wait: Duration) {
    set_timeout(wait, move || {
        if held.is_alive() && held.get_untracked() {
            step();
            repeat_while(held, step, REPEAT_EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use anti_webui::core::Ui;
    use anti_webui::core::event::WindowEvent;
    use anti_webui::core::geometry::{PointF, SizeI};

    #[test]
    fn flat_thumb_drags_from_the_gutter_edge_and_track_pages() {
        for look in [Look::Modus, Look::I3] {
            let viewport = Rc::new(Cell::new(None));
            let mounted = viewport.clone();
            let mut ui = Ui::new(move || {
                scroll(
                    div().h(700.0),
                    move || look,
                    true,
                    move |view| {
                        mounted.set(Some(view));
                        None
                    },
                )
                .w_full()
                .h_full()
            });
            ui.handle_event(WindowEvent::Resized {
                size: SizeI::new(400, 200),
                scale: Scale::ONE,
            });
            ui.update();

            let point = |x, y| PointF::new(x, y);
            let button = |pressed, position| WindowEvent::PointerButton {
                position,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
                time: 0,
            };
            let view = viewport.get().expect("laid out viewport");
            assert_eq!(view.rect().unwrap().width, 383);

            // Start outside the painted thumb and cross over the content while dragging.
            ui.handle_event(button(true, point(384.0, 20.0)));
            ui.handle_event(WindowEvent::PointerMoved {
                position: point(360.0, 60.0),
                modifiers: Modifiers::default(),
            });
            ui.handle_event(button(false, point(360.0, 60.0)));
            ui.update();
            assert_eq!(view.scroll_offset().y, 140.0);

            let below_thumb = point(390.0, 160.0);
            ui.handle_event(button(true, below_thumb));
            ui.handle_event(button(false, below_thumb));
            ui.update();
            assert_eq!(view.scroll_offset().y, 340.0);
        }
    }
}
