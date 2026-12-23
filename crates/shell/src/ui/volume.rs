//! The volume controls of the volume panel and the Sound window, as Windows 7 draws them: a
//! vertical slider (a sunken track, a colored level, a thumb), its horizontal form for
//! lists, the balance slider, and the mute button (the speaker, with the red mark when muted).
//! Each works on a [`VolumeControl`]: a device, a program, or a group of streams.

use super::{dark_look, horizontal_gradient, vertical_gradient};
use crate::paths::asset;
use crate::theme::{button_radius, corner, scheme};
use anti_webui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// A notch of the wheel changes the volume by this many percent, as Windows 7 steps it.
const NOTCH_PERCENT: f64 = 2.0;
/// A touchpad moves this far for one notch.
const TOUCHPAD_STEP: f32 = 40.0;
/// The room above and below the track.
const TRACK_MARGIN: f32 = 5.0;
/// The sunken track of the slider, on dark and on light colours.
const TRACK_DARK: Color = rgb(0x1a232c);
const TRACK_LIGHT: Color = rgb(0xe8edf2);
/// The width of the slider and of the mute button.
const CONTROL_WIDTH: f32 = 30.0;

/// One cue drives the speaker and the meter. Mute takes priority over boost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VolumeCue {
    Unavailable,
    Silent,
    Low,
    Medium,
    High,
    Boosted,
}

impl VolumeCue {
    fn from_reading(reading: Option<(f64, bool)>) -> Self {
        let Some((volume, muted)) = reading else {
            return Self::Unavailable;
        };
        let percent = (volume * 100.0).round() as i64;
        if muted || percent <= 0 {
            Self::Silent
        } else if volume > 1.0 {
            Self::Boosted
        } else if percent < 34 {
            Self::Low
        } else if percent < 67 {
            Self::Medium
        } else {
            Self::High
        }
    }

    fn waves(self) -> usize {
        match self {
            Self::Unavailable | Self::Silent => 0,
            Self::Low => 1,
            Self::Medium => 2,
            Self::High | Self::Boosted => 3,
        }
    }

    fn ink(self, dark: bool) -> Color {
        let (light, dark_ink) = match self {
            Self::Unavailable => return scheme().placeholder,
            Self::Silent => (0xb3222e, 0xff6666),
            Self::Boosted => (0x995200, 0xffd75f),
            Self::Low | Self::Medium | Self::High => (0x496a39, 0x88aa70),
        };
        rgb(if dark { dark_ink } else { light })
    }

    pub(crate) fn panel_ink(self) -> Color {
        match self {
            Self::Low | Self::Medium | Self::High => scheme().text,
            _ => self.ink(dark_look()),
        }
    }
}

/// What a volume control shows and changes. `read` gives the volume (1 for 100 %) and whether
/// it is muted, or None when there is nothing to control; reading tracks.
#[derive(Clone)]
pub struct VolumeControl {
    read: Rc<dyn Fn() -> Option<(f64, bool)>>,
    set_volume: Rc<dyn Fn(f64)>,
    set_muted: Rc<dyn Fn(bool)>,
}

impl VolumeControl {
    pub fn new(
        read: impl Fn() -> Option<(f64, bool)> + 'static,
        set_volume: impl Fn(f64) + 'static,
        set_muted: impl Fn(bool) + 'static,
    ) -> Self {
        Self {
            read: Rc::new(read),
            set_volume: Rc::new(set_volume),
            set_muted: Rc::new(set_muted),
        }
    }

    /// There is something to control.
    pub fn ready(&self) -> bool {
        (self.read)().is_some()
    }

    /// The volume, 1 for 100 %; 0 when there is nothing to control.
    pub fn volume(&self) -> f64 {
        (self.read)().map_or(0.0, |(v, _)| v)
    }

    pub fn muted(&self) -> bool {
        (self.read)().is_some_and(|(_, m)| m)
    }

    /// The volume as a whole percentage.
    pub fn percent(&self) -> i64 {
        (self.volume() * 100.0).round() as i64
    }

    /// Sets the volume, between 0 and 1. A volume above 0 ends the mute.
    pub fn set(&self, value: f64) {
        let Some((_, muted)) = untrack(|| (self.read)()) else {
            return;
        };
        let value = value.clamp(0.0, 1.0);
        (self.set_volume)(value);
        if muted && value > 0.0 {
            (self.set_muted)(false);
        }
    }

    /// Changes the volume by a number of percent.
    pub fn step(&self, percent_change: f64) {
        let now = untrack(|| self.percent()) as f64;
        self.set((now + percent_change).round() / 100.0);
    }

    pub fn toggle_mute(&self) {
        if let Some((_, muted)) = untrack(|| (self.read)()) {
            (self.set_muted)(!muted);
        }
    }

    pub(crate) fn cue(&self) -> VolumeCue {
        VolumeCue::from_reading((self.read)())
    }

    pub(crate) fn speaker(&self, size: impl Fn() -> f32 + Copy + 'static, on_glass: bool) -> Div {
        speaker(size, on_glass, volume_cue(self))
    }
}

/// The notches of the wheel in a scroll event: one per notch of a mouse wheel, one per
/// [`TOUCHPAD_STEP`] of a touchpad, the rest kept in `rest`. Up is positive.
pub fn wheel_steps(e: &ScrollEvent, rest: &Cell<f32>) -> i32 {
    if e.source == ScrollSource::Wheel {
        return -(e.delta_y.signum() as i32);
    }
    let total = rest.get() + e.delta_y;
    let steps = (total / TOUCHPAD_STEP).trunc();
    rest.set(total - steps * TOUCHPAD_STEP);
    -(steps as i32)
}

fn volume_cue(control: &VolumeControl) -> Memo<VolumeCue> {
    let control = control.clone();
    memo(move || control.cue())
}

fn track_surface(track: Div, vertical: bool) -> Div {
    let gradient = if vertical {
        horizontal_gradient
    } else {
        vertical_gradient
    };
    track
        .border(1.0_f32)
        .fill(move || {
            let base = if dark_look() { TRACK_DARK } else { TRACK_LIGHT };
            gradient(&[
                (0.0, base.mix(Color::BLACK, 0.30)),
                (0.55, base),
                (1.0, base.mix(Color::WHITE, 0.36)),
            ])
        })
        .dyn_style(|s| s.rounded(corner(2.0)).border_color(scheme().field_border))
        .pointer_events_none()
}

fn level_surface(cue: Memo<VolumeCue>, vertical: bool) -> Div {
    let gradient = if vertical {
        horizontal_gradient
    } else {
        vertical_gradient
    };
    div().absolute().rounded(corner(1.0)).fill(move || {
        let color = cue.get().ink(dark_look());
        gradient(&[
            (0.0, color.mix(Color::WHITE, 0.18)),
            (0.38, color),
            (1.0, color.mix(Color::BLACK, 0.25)),
        ])
    })
}

fn slider_thumb(thumb: Div, ui: Interaction, ready: impl Fn() -> bool + Copy + 'static) -> Div {
    thumb
        .border(1.0_f32)
        .pointer_events_none()
        .fill(move || {
            let c = scheme();
            let (top, bottom) = if !ready() {
                (
                    c.button_top.mix(c.placeholder, 0.20),
                    c.button_bottom.mix(c.placeholder, 0.30),
                )
            } else if ui.pressed() {
                (rgb(0x747574), rgb(0xb9bab7))
            } else if ui.hovered() {
                (rgb(0xf4f3ed), rgb(0xb8bab9))
            } else {
                (rgb(0xc9cac7), rgb(0x919392))
            };
            vertical_gradient(&[
                (
                    0.0,
                    top.mix(Color::WHITE, if ready() { 0.38 } else { 0.12 }),
                ),
                (0.44, top),
                (0.54, bottom),
                (1.0, bottom.mix(Color::BLACK, 0.18)),
            ])
        })
        .dyn_style(move |s| {
            let c = scheme();
            s.rounded(corner(2.0))
                .border_color(if ready() && (ui.pressed() || ui.hovered()) {
                    c.text_muted
                } else {
                    c.field_border
                })
        })
}

/// The slider, `height` high. A press or a drag on it sets the volume there; the wheel steps
/// it.
pub fn volume_slider(control: VolumeControl, height: f32) -> Div {
    let ui = Interaction::new();
    let rest = Cell::new(0.0f32);
    // The length the level runs over: the track less its margins and its border.
    let span = height - TRACK_MARGIN * 2.0 - 2.0;
    let fraction = {
        let control = control.clone();
        memo(move || control.volume().clamp(0.0, 1.0) as f32)
    };
    let cue = volume_cue(&control);
    let grab_control = control.clone();
    // `local` and `rect` are in the same pixels: the ratio gives the logical place.
    let set_from = move |local_y: f32, rect_height: i32| {
        if rect_height <= 0 {
            return;
        }
        let y = local_y * height / rect_height as f32;
        grab_control.set(1.0 - ((y - TRACK_MARGIN - 1.0) / span) as f64);
    };
    let track = track_surface(
        div()
            .absolute()
            .top(TRACK_MARGIN)
            .bottom(TRACK_MARGIN)
            .left(12.5)
            .w(5.0),
        true,
    )
    .child(
        level_surface(cue, true)
            .left(0.0)
            .right(0.0)
            .bottom(0.0)
            .dyn_style(move |s| s.h((span * fraction.get()).max(0.0))),
    );
    let thumb = slider_thumb(div().absolute().left(4.0).w(22.0).h(10.0), ui, move || {
        cue.get() != VolumeCue::Unavailable
    })
    .dyn_style(move |s| s.top(1.0 + span * (1.0 - fraction.get())));
    div()
        .relative()
        .flex_none()
        .w(CONTROL_WIDTH)
        .h(height)
        .interaction(ui)
        .disabled(move || cue.get() == VolumeCue::Unavailable)
        .grab_threshold(0.0)
        .access(|a| a.role(Role::Slider).label("Volume"))
        .on_grab(move |e| set_from(e.local.y, e.rect.height))
        .on_scroll(move |e| {
            let steps = wheel_steps(e, &rest);
            if steps != 0 {
                e.stop_propagation();
                control.step(steps as f64 * NOTCH_PERCENT);
            }
        })
        .child(track)
        .child(thumb)
}

/// The slider lying down, `width` wide: the level fills from the left. A press or a drag sets the
/// volume there; the wheel steps it.
pub fn volume_bar(control: VolumeControl, width: f32) -> Div {
    let fraction = {
        let control = control.clone();
        memo(move || control.volume().clamp(0.0, 1.0) as f32)
    };
    let cue = volume_cue(&control);
    let rest = Cell::new(0.0f32);
    let wheel_control = control.clone();
    horizontal_slider(
        width,
        "Volume",
        move || fraction.get(),
        move |f| control.set(f as f64),
        Some(cue),
    )
    .on_scroll(move |e| {
        let steps = wheel_steps(e, &rest);
        if steps != 0 {
            e.stop_propagation();
            wheel_control.step(steps as f64 * NOTCH_PERCENT);
        }
    })
}

/// The balance slider, `width` wide: the thumb in the middle when both sides are as loud, at the
/// left end for the left side alone. `read` gives the balance from -1 to 1 (tracking); `set`
/// takes a new one. A mark shows the middle; the wheel steps it.
pub fn balance_bar(
    read: impl Fn() -> f64 + 'static,
    set: impl Fn(f64) + 'static,
    width: f32,
) -> Div {
    let read = Rc::new(read);
    let set = Rc::new(set);
    let rest = Cell::new(0.0f32);
    let (wheel_read, wheel_set) = (read.clone(), set.clone());
    let grab_set = set.clone();
    horizontal_slider(
        width,
        "Balance",
        move || ((read() + 1.0) / 2.0).clamp(0.0, 1.0) as f32,
        move |f| {
            // The middle holds the thumb a little, so that it can be put back even.
            let b = f as f64 * 2.0 - 1.0;
            grab_set(if b.abs() < 0.04 { 0.0 } else { b });
        },
        None,
    )
    .child(
        div()
            .absolute()
            .left(width / 2.0 - 0.5)
            .top(1.0)
            .w(1.0)
            .h(4.0)
            .pointer_events_none()
            .dyn_style(|s| s.bg(scheme().field_border)),
    )
    .on_scroll(move |e| {
        let steps = wheel_steps(e, &rest);
        if steps != 0 {
            e.stop_propagation();
            let now = untrack(|| wheel_read());
            wheel_set((now + steps as f64 * NOTCH_PERCENT / 100.0).clamp(-1.0, 1.0));
        }
    })
}

/// A slider lying down, `width` wide: a sunken track with a colored level when `cue`
/// is given, and a thumb. `value` is from 0 to 1 (tracking); `set`
/// takes the value where it is pressed or dragged.
fn horizontal_slider(
    width: f32,
    label: &'static str,
    value: impl Fn() -> f32 + 'static,
    set: impl Fn(f32) + 'static,
    cue: Option<Memo<VolumeCue>>,
) -> Div {
    let ui = Interaction::new();
    let value = memo(value);
    // The length the thumb's middle runs over: the track less its margins and its border.
    let span = width - TRACK_MARGIN * 2.0 - 2.0;
    let set_from = move |local_x: f32, rect_width: i32| {
        if rect_width <= 0 {
            return;
        }
        let x = local_x * width / rect_width as f32;
        set(((x - TRACK_MARGIN - 1.0) / span).clamp(0.0, 1.0));
    };
    let mut track = track_surface(
        div()
            .absolute()
            .left(TRACK_MARGIN)
            .right(TRACK_MARGIN)
            .top(12.5)
            .h(5.0),
        false,
    );
    if let Some(cue) = cue {
        track = track.child(
            level_surface(cue, false)
                .top(0.0)
                .bottom(0.0)
                .left(0.0)
                .dyn_style(move |s| s.w((span * value.get()).max(0.0))),
        );
    }
    let thumb = slider_thumb(div().absolute().top(4.0).w(10.0).h(22.0), ui, move || {
        cue.is_none_or(|cue| cue.get() != VolumeCue::Unavailable)
    })
    .dyn_style(move |s| s.left(1.0 + span * value.get()));
    div()
        .relative()
        .flex_none()
        .w(width)
        .h(CONTROL_WIDTH)
        .interaction(ui)
        .disabled(move || cue.is_some_and(|cue| cue.get() == VolumeCue::Unavailable))
        .grab_threshold(0.0)
        .access(move |a| a.role(Role::Slider).label(label))
        .on_grab(move |e| set_from(e.local.x, e.rect.width))
        .child(track)
        .child(thumb)
}

/// The mute button: the speaker, its waves for the level, the red mark when muted.
pub fn mute_button(control: VolumeControl) -> Div {
    let ui = Interaction::new();
    let cue = volume_cue(&control);
    let icon = speaker(|| 18.0, false, cue);
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(CONTROL_WIDTH)
        .h(26.0)
        .border(1.0_f32)
        .interaction(ui)
        .disabled(move || cue.get() == VolumeCue::Unavailable)
        .access(|a| a.role(Role::Button).label("Mute"))
        .on_click(move |_| control.toggle_mute())
        .fill(move || {
            let c = scheme();
            let (top, bottom) = if cue.get() == VolumeCue::Unavailable {
                (Color::TRANSPARENT, Color::TRANSPARENT)
            } else if ui.pressed() {
                (c.button_pressed_top, c.button_pressed_bottom)
            } else if ui.hovered() {
                (c.button_hot_top, c.button_hot_bottom)
            } else {
                (Color::TRANSPARENT, Color::TRANSPARENT)
            };
            vertical_gradient(&[(0.0, top), (1.0, bottom)])
        })
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.rounded(button_radius());
            if cue.get() == VolumeCue::Unavailable {
                s.border_color(Color::TRANSPARENT)
            } else if ui.pressed() {
                s.border_color(c.field_focus)
            } else if ui.hovered() {
                s.border_color(c.selection_border)
            } else {
                s.border_color(Color::TRANSPARENT)
            }
        })
        .child(icon)
}

fn speaker(size: impl Fn() -> f32 + Copy + 'static, on_glass: bool, cue: Memo<VolumeCue>) -> Div {
    let ink = move || match cue.get() {
        VolumeCue::Low | VolumeCue::Medium | VolumeCue::High => rgb(0xe4e1d7),
        state => state.ink(on_glass || dark_look()),
    };
    const RAYS: [&str; 3] = [
        "M11.5 7.4 Q13.3 9 11.5 10.6",
        "M13.5 5.7 Q16.4 9 13.5 12.3",
        "M15.2 4 Q18.2 9 15.2 14",
    ];

    div()
        .relative()
        .flex_none()
        .pointer_events_none()
        .dyn_style(move |s| {
            s.size(size())
                .opacity(if cue.get() == VolumeCue::Unavailable {
                    0.50
                } else {
                    1.0_f32
                })
        })
        .child(
            img(|| asset("speaker-tray.svg"))
                .w_full()
                .h_full()
                .object_fit(ObjectFit::Contain),
        )
        .child(
            svg()
                .absolute()
                .top(0.0)
                .left(0.0)
                .w_full()
                .h_full()
                .view_box(0.0, 0.0, 18.0, 18.0)
                .child(dyn_view(move || {
                    svg::group().children(RAYS[..cue.get().waves()].iter().map(|&ray| {
                        svg::group()
                            .fill_none()
                            .line_cap(LineCap::Round)
                            .child(
                                svg::path(ray)
                                    .stroke(SvgPaint::Color(rgb(0x343432)))
                                    .stroke_width(2.4_f32),
                            )
                            .child(
                                svg::path(ray)
                                    .stroke(SvgPaint::CurrentColor)
                                    .stroke_width(1.3_f32),
                            )
                    }))
                }))
                .dyn_style(move |s| s.text_color(ink())),
        )
        .child(show(
            move || cue.get() == VolumeCue::Silent,
            move || {
                div()
                    .absolute()
                    .right(0.0)
                    .bottom(0.0)
                    .flex()
                    .justify_center()
                    .items_center()
                    .dyn_style(move |s| s.size(size() * 0.48).rounded(size() * 0.24))
                    .border(1.0_f32)
                    .border_color(rgb(0x451421))
                    .fill(move || {
                        let color = ink();
                        vertical_gradient(&[
                            (0.0, color.mix(Color::WHITE, 0.20)),
                            (0.32, color),
                            (1.0, color.mix(Color::BLACK, 0.45)),
                        ])
                    })
                    .child(
                        svg().size(5.0).view_box(0.0, 0.0, 8.0, 8.0).child(
                            svg::path("M1.5 1.5 L6.5 6.5 M6.5 1.5 L1.5 6.5")
                                .fill_none()
                                .stroke(SvgPaint::Color(rgb(0xfff2ea)))
                                .stroke_width(2.0_f32)
                                .line_cap(LineCap::Round),
                        ),
                    )
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_cue_tracks_the_speaker_wave_boundaries() {
        for (volume, cue, waves) in [
            (0.0, VolumeCue::Silent, 0),
            (0.004, VolumeCue::Silent, 0),
            (0.005, VolumeCue::Low, 1),
            (0.334, VolumeCue::Low, 1),
            (0.335, VolumeCue::Medium, 2),
            (0.664, VolumeCue::Medium, 2),
            (0.665, VolumeCue::High, 3),
            (1.0, VolumeCue::High, 3),
            (1.001, VolumeCue::Boosted, 3),
        ] {
            assert_eq!(
                VolumeCue::from_reading(Some((volume, false))),
                cue,
                "{volume}"
            );
            assert_eq!(cue.waves(), waves, "{volume}");
        }
    }

    #[test]
    fn volume_cue_prioritizes_mute_over_boost_and_distinguishes_unavailable() {
        assert_eq!(VolumeCue::from_reading(None), VolumeCue::Unavailable);
        assert_eq!(
            VolumeCue::from_reading(Some((1.25, true))),
            VolumeCue::Silent
        );
        assert_eq!(
            VolumeCue::from_reading(Some((1.25, false))),
            VolumeCue::Boosted
        );
    }
}
