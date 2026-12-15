use crate::settings::settings;
use crate::theme::{Theme, launcher_is_i3, launcher_is_kernel, start_is_i3, start_is_kernel};
use crate::ui::{MenuRowStyle, aero_scroll};
use anti_webui::prelude::*;

#[derive(Clone, Copy)]
pub(super) enum Surface {
    Launcher,
    Start,
}

impl Surface {
    pub fn rows(self) -> MenuRowStyle {
        match self {
            Self::Launcher => MenuRowStyle {
                theme: launcher::theme,
                scheme: launcher::scheme,
                corner: launcher::corner,
                selected_text: || launcher_is_i3().then_some(I3_SELECTION_TEXT),
                match_text: || launcher_is_i3().then_some(I3_MATCH_TEXT),
            },
            Self::Start => MenuRowStyle {
                theme: start::theme,
                scheme: start::scheme,
                corner: start::corner,
                selected_text: || start_is_i3().then_some(I3_SELECTION_TEXT),
                match_text: || start_is_i3().then_some(I3_MATCH_TEXT),
            },
        }
    }

    pub fn scroll(self, content: impl IntoView) -> Div {
        let flat = match self {
            Self::Launcher => launcher_is_i3(),
            Self::Start => start_is_i3(),
        };
        if flat {
            div()
                .min_w(0.0)
                .min_h(0.0)
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .dyn_style(move |s| s.scrollbar_color((self.rows().scheme)().text_muted))
                .child(div().flex_none().flex().flex_col().child(content))
        } else {
            aero_scroll(content)
        }
    }
}

pub(super) const I3_SELECTED_TEXT: Color = Color::WHITE;
const I3_SELECTION_TEXT: (Color, Color) = (I3_SELECTED_TEXT, rgb(0xdeebfa));
const I3_MATCH_TEXT: Color = rgb(0xaedaff);

fn font_for(t: Theme) -> FontFamily {
    FontFamily(format!("{}, {}", t.font_family, t.font_fallback).into())
}

fn radius(radius: f32, square: bool) -> f32 {
    if square || settings().with(|s| s.square_corners) {
        0.0
    } else {
        radius
    }
}

pub(super) mod launcher {
    use super::*;
    pub use crate::theme::launcher_scheme as scheme;

    pub fn theme() -> Theme {
        let t = crate::theme::launcher_theme();
        if launcher_is_i3() {
            Theme {
                menu_row_height: 32.0,
                menu_row_height_small: 30.0,
                menu_padding: 0.0,
                heading_caps: false,
                heading_spacing: 0.0,
                ..t
            }
        } else {
            t
        }
    }

    pub fn font() -> FontFamily {
        font_for(theme())
    }

    pub fn corner(value: f32) -> f32 {
        radius(value, launcher_is_i3() || launcher_is_kernel())
    }
}

pub(super) mod start {
    use super::*;
    pub use crate::theme::start_scheme as scheme;

    pub fn theme() -> Theme {
        let t = crate::theme::start_theme();
        if start_is_i3() {
            Theme {
                menu_width: 440.0,
                menu_programs_width: 274.0,
                menu_height: 436.0,
                menu_height_small: 392.0,
                menu_row_height: 26.0,
                menu_row_height_small: 22.0,
                menu_padding: 4.0,
                menu_tile_size: 38.0,
                menu_glass_border: 4.0,
                heading_caps: false,
                heading_spacing: 0.0,
                ..t
            }
        } else {
            t
        }
    }

    pub fn font() -> FontFamily {
        font_for(theme())
    }

    pub fn corner(value: f32) -> f32 {
        radius(value, start_is_i3() || start_is_kernel())
    }

    pub fn row(
        icon: impl IntoTextSource,
        label: impl IntoTextSource,
        look: crate::ui::RowLook,
        selected: impl Fn() -> bool + 'static,
    ) -> Div {
        crate::ui::menu_row_with(Surface::Start.rows(), icon, label, look, selected)
    }
}
