//! The theme chosen in the Control Panel (`settings().theme`), read the way the surfaces need it:
//! its sizes and colours ([`theme`]), the colour tokens for light or dark ([`scheme`]), its
//! corners, and the side of the screen the bar stands on (a setting of its own).
//!
//! Every function here reads the settings, so a view that calls it in a reactive closure
//! (`dyn_style`, `text(move || ..)`, `memo`) follows a change of theme at once.

use crate::settings::appearance::{Look, Part, resolved};
use crate::settings::{dark, settings};
use crate::theme_values::{I3, I3_SCHEME};
use anti_webui::prelude::*;

pub use crate::theme_values::{AERO, AERO_DARK, AERO_LIGHT, MODUS, MODUS_SCHEME, Scheme, Theme};

pub fn is_modus() -> bool {
    resolved(Part::Controls) != Look::Aero
}

/// The sizes, colours, faces and timings of the theme in use.
pub fn theme() -> Theme {
    part_theme(Part::Controls)
}

fn part_theme(part: Part) -> Theme {
    match resolved(part) {
        Look::I3 if part == Part::Controls => Theme {
            font_family: MODUS.font_family,
            font_fallback: MODUS.font_fallback,
            ..I3
        },
        Look::I3 if part == Part::Launcher => Theme {
            font_size: 14.0,
            font_size_small: 13.0,
            ..I3
        },
        Look::I3 => I3,
        Look::Aero => AERO,
        Look::Modus => modus_accent().map_or(MODUS, Theme::with_modus_accent),
    }
}

pub fn scheme() -> Scheme {
    part_scheme(Part::Controls)
}

fn part_scheme(part: Part) -> Scheme {
    match resolved(part) {
        Look::I3 if matches!(part, Part::Start | Part::Launcher) => Scheme {
            text: Color::WHITE,
            text_muted: rgb(0xc8c8c8),
            placeholder: rgb(0xbcbcbc),
            start_glass_outline: I3_SCHEME.selection_border,
            ..I3_SCHEME
        },
        Look::I3 => I3_SCHEME,
        Look::Modus => modus_accent().map_or(MODUS_SCHEME, Scheme::with_modus_accent),
        Look::Aero if dark() => AERO_DARK,
        Look::Aero => AERO_LIGHT,
    }
}

fn modus_accent() -> Option<Color> {
    settings().with(|s| parse_hex(&s.modus_accent))
}

pub fn bar_theme() -> Theme {
    if bar_is_i3() && !crate::compositor::layout_mode() {
        return Theme {
            taskbar_height: MODUS.taskbar_height,
            task_button_height: MODUS.task_button_height,
            task_icon_size: MODUS.task_icon_size,
            tray_icon_size: MODUS.tray_icon_size,
            ..I3
        };
    }
    part_theme(Part::Bar)
}
pub fn bar_scheme() -> Scheme {
    part_scheme(Part::Bar)
}
pub fn bar_is_i3() -> bool {
    resolved(Part::Bar) == Look::I3
}
pub fn bar_is_modus() -> bool {
    resolved(Part::Bar) == Look::Modus
}
pub fn start_theme() -> Theme {
    part_theme(Part::Start)
}
pub fn start_scheme() -> Scheme {
    part_scheme(Part::Start)
}
pub fn start_is_i3() -> bool {
    resolved(Part::Start) == Look::I3
}
pub fn start_is_modus() -> bool {
    resolved(Part::Start) == Look::Modus
}
pub fn launcher_theme() -> Theme {
    part_theme(Part::Launcher)
}
pub fn launcher_scheme() -> Scheme {
    part_scheme(Part::Launcher)
}
pub fn launcher_is_i3() -> bool {
    resolved(Part::Launcher) == Look::I3
}
pub fn launcher_is_modus() -> bool {
    resolved(Part::Launcher) == Look::Modus
}

/// A corner's radius: `radius` in Aero, 0 in its square variant, 0 in Modus (square everywhere). Every
/// rounded corner goes through it; a circle does not.
pub fn corner(radius: f32) -> f32 {
    if is_modus() || settings().with(|s| s.square_corners) {
        0.0
    } else {
        radius
    }
}

pub fn popup_radius() -> f32 {
    corner(4.0)
}
pub fn item_radius() -> f32 {
    corner(3.0)
}
pub fn field_radius() -> f32 {
    corner(2.0)
}
pub fn button_radius() -> f32 {
    corner(3.0)
}

/// The bar stands at the top of the screen, not the bottom (`settings().taskbar_side`).
pub fn bar_at_top() -> bool {
    settings().with(|s| s.taskbar_side == "top")
}

/// The room the bar takes at the top of the screen and at its bottom: what is placed on the
/// desktop (icons, gadgets) keeps out of it.
pub fn bar_above() -> f32 {
    if bar_at_top() {
        bar_theme().taskbar_height
    } else {
        0.0
    }
}
pub fn bar_below() -> f32 {
    if bar_at_top() {
        0.0
    } else {
        bar_theme().taskbar_height
    }
}

/// How far the account picture stands over the Start menu's top edge. None with the bar at
/// the top: the menu hangs from the bar there, and a picture over its edge would leave a gap.
pub fn menu_tile_overhang() -> f32 {
    if bar_at_top() {
        0.0
    } else {
        start_theme().menu_tile_overhang
    }
}

/// Where a popup opened from something on the bar goes: away from the bar, lined up with
/// that thing's start, end or middle.
pub fn away_from_bar(align: Align) -> Placement {
    match (bar_at_top(), align) {
        (true, Align::Start) => Placement::BelowStart,
        (true, Align::End) => Placement::BelowEnd,
        (true, Align::Center) => Placement::BelowCenter,
        (false, Align::Start) => Placement::AboveStart,
        (false, Align::End) => Placement::AboveEnd,
        (false, Align::Center) => Placement::AboveCenter,
    }
}

/// Which side of the thing a popup lines up with ([`away_from_bar`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    End,
    Center,
}

/// `"#rrggbb"` or `"#aarrggbb"` (Qt's order, as the settings keep glass colours) to a colour.
pub fn parse_hex(hex: &str) -> Option<Color> {
    let h = hex.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(rgb(v)),
        8 => Some(rgba(v.rotate_left(8))),
        _ => None,
    }
}
