//! The shared frame of shell dialogs drawn over a screen.

use crate::settings::appearance::{Look, Part, resolved};
use crate::settings::settings;
use crate::theme::{scheme, theme};
use crate::ui::{font, title_band};
use anti_webui::prelude::*;

fn radius() -> f32 {
    if resolved(Part::Frames) == Look::Aero && !settings().with(|s| s.square_corners) {
        7.0
    } else {
        0.0
    }
}

/// Draw the page directly below the title so the dialog has one outline.
pub fn dialog_frame(caption: impl IntoTextSource, width: f32, page: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(width)
        .border(1.0_f32)
        .select_none()
        .dyn_style(|s| {
            let c = scheme();
            s.rounded(radius())
                .bg(c.page)
                .border_color(c.popup_outline)
                .font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text)
        })
        .child(
            title_band()
                .dyn_style(|s| {
                    let (height, padding): (f32, f32) = match resolved(Part::Frames) {
                        Look::Aero => (30.0, 9.0),
                        Look::Modus => (28.0, 9.0),
                        Look::I3 => (17.0, 2.0),
                    };
                    s.h(height).px(padding).rounded_t((radius() - 1.0).max(0.0))
                })
                .child(text(caption)),
        )
        .child(page)
}

pub fn dialog_page() -> Div {
    div().relative().flex().flex_col()
}

pub fn button_band(buttons: impl IntoView) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .justify_end()
        .gap(8.0_f32)
        .h(44.0)
        .pr(12.0_f32)
        .dyn_style(|s| s.bg(scheme().side_top).rounded_b((radius() - 1.0).max(0.0)))
        .child(buttons)
}
