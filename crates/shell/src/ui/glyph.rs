//! Small marks drawn as vector shapes, in the colour of the text around them: the arrows of the
//! menus, the tick, the cross, the grip of a note, the lock and the microphone.
//!
//! They are shapes and not font glyphs: a glyph that the shell's font lacks falls back to a font
//! the system may not have (the minimal DejaVu, a symbol or an emoji font), and then shows as an
//! empty box. A shape draws the same everywhere and follows `text_color`, as a glyph would.

use anti_webui::prelude::*;

/// Where an arrow points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// The box of a mark, `size` logical pixels square, drawn in a 10 by 10 view box.
fn mark(size: f32) -> Svg {
    svg()
        .view_box(0.0, 0.0, 10.0, 10.0)
        .flex_none()
        .w(size)
        .h(size)
}

/// A filled triangle that points `direction`.
pub fn arrow(direction: Direction, size: f32) -> Svg {
    let points = match direction {
        Direction::Right => [(3.0, 1.5), (8.0, 5.0), (3.0, 8.5)],
        Direction::Left => [(7.0, 1.5), (2.0, 5.0), (7.0, 8.5)],
        Direction::Down => [(1.5, 3.0), (8.5, 3.0), (5.0, 8.0)],
        Direction::Up => [(1.5, 7.0), (8.5, 7.0), (5.0, 2.0)],
    };
    mark(size).child(svg::polygon(points).fill_current())
}

/// A tick, as a check box or a menu line shows it.
pub fn tick(size: f32) -> Svg {
    mark(size).child(
        svg::polyline([(1.5, 5.5), (4.0, 8.0), (8.5, 2.0)])
            .fill_none()
            .stroke(SvgPaint::CurrentColor)
            .stroke_width(1.8_f32)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round),
    )
}

/// A cross, as the mark of a broken link.
pub fn cross(size: f32) -> Svg {
    mark(size).child(
        svg::group()
            .fill_none()
            .stroke(SvgPaint::CurrentColor)
            .stroke_width(1.8_f32)
            .line_cap(LineCap::Round)
            .child(svg::line(2.0, 2.0, 8.0, 8.0))
            .child(svg::line(8.0, 2.0, 2.0, 8.0)),
    )
}

/// The triangle in the lower right corner of a box that can be resized.
pub fn grip(size: f32) -> Svg {
    mark(size).child(svg::polygon([(10.0, 1.0), (10.0, 10.0), (1.0, 10.0)]).fill_current())
}

/// A padlock: a network that asks for a key.
pub fn lock(size: f32) -> Svg {
    mark(size).child(
        svg::group()
            .child(svg::rounded_rect(1.5, 4.5, 7.0, 5.0, 1.0).fill_current())
            .child(
                svg::path("M3 4.5 V3.2 A2 2 0 0 1 7 3.2 V4.5")
                    .fill_none()
                    .stroke(SvgPaint::CurrentColor)
                    .stroke_width(1.3_f32),
            ),
    )
}

/// A microphone: a device that records sound.
pub fn microphone(size: f32) -> Svg {
    mark(size).child(
        svg::group()
            .child(svg::rounded_rect(3.5, 0.5, 3.0, 5.5, 1.5).fill_current())
            .child(
                svg::path("M2 4.5 A3 3 0 0 0 8 4.5 M5 7.5 V9.5 M3.2 9.5 H6.8")
                    .fill_none()
                    .stroke(SvgPaint::CurrentColor)
                    .stroke_width(1.0_f32)
                    .line_cap(LineCap::Round),
            ),
    )
}
