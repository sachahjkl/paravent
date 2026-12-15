//! Ease of Access: the system's animation switch and both window motion profiles.

#[path = "ease_motion.rs"]
mod editor;

use super::common::{control_row, flow_row, form_label, page_column, section};
use crate::control_panel::{heading, note};
use crate::settings::motion::{Preset, Profile, SPEED_MAX, SPEED_MIN, SPEED_STEP};
use crate::settings::{animations, change, set_animations, settings};
use crate::theme::{corner, scheme, theme};
use crate::ui::{cp_check, cp_combo, cp_link, font, vertical_gradient};
use anti_webui::prelude::*;

/// The slider's track, and the room at each end where the pointer still reaches its ends.
const TRACK_WIDTH: f32 = 136.0;
const TRACK_INSET: f32 = 6.0;
const SLIDER_HEIGHT: f32 = 24.0;
/// The slider's thumb.
const THUMB_WIDTH: f32 = 10.0;
const THUMB_HEIGHT: f32 = 20.0;
const PROFILE_LABEL: f32 = 54.0;

pub fn page() -> Div {
    let off = Binding::new(|| !animations(), |on: bool| set_animations(!on));
    page_column(24.0)
        .child(heading("Accessibility"))
        .child(
            section("Pointer")
                .child(cp_check(
                    "Locate the pointer by tapping Ctrl twice",
                    Binding::new(
                        || settings().with(|s| s.locate_pointer),
                        |on| change(|s| s.locate_pointer = on),
                    ),
                )),
        )
        .child(
            section("Reduce motion")
                .child(cp_check("Turn off nonessential animations", off))
                .child(note(
                    "Shell and window animations stop at once. GTK, libadwaita and apps that read the settings portal also follow this setting.",
                )),
        )
        .child(profile_controls())
}

#[derive(Clone, Copy)]
struct ProfileEditor {
    selected: Signal<Option<bool>>,
}

impl ProfileEditor {
    fn tiling(self) -> bool {
        self.selected.get().unwrap_or_else(|| {
            if crate::compositor::available() {
                crate::compositor::layout_mode()
            } else {
                settings().with(|s| s.tiling)
            }
        })
    }

    fn profile(self) -> Profile {
        let tiling = self.tiling();
        settings().with(|s| {
            if tiling {
                s.motion_tiling.clone()
            } else {
                s.motion_desktop.clone()
            }
        })
    }

    fn update(self, update: impl FnOnce(&mut Profile)) {
        let tiling = self.tiling();
        change(|s| {
            if tiling {
                update(&mut s.motion_tiling);
            } else {
                update(&mut s.motion_desktop);
            }
        });
    }

    fn default_preset(self) -> Preset {
        if self.tiling() {
            Preset::Off
        } else {
            Preset::Classic
        }
    }
}

fn profile_controls() -> Div {
    let editor = ProfileEditor {
        selected: signal(None),
    };
    let mode = Binding::new(
        move || usize::from(editor.tiling()),
        move |index| editor.selected.set(Some(index == 1)),
    );
    let preset = Binding::new(
        move || editor.profile().preset as usize,
        move |index: usize| editor.update(|profile| profile.select(Preset::ALL[index])),
    );
    let speed = Binding::new(
        move || editor.profile().speed as f32,
        move |value| editor.update(|profile| profile.speed = f64::from(value)),
    );
    let disabled = move || !animations() || editor.profile().preset == Preset::Off;
    section("Animation profiles")
        .child(note(
            "Choose a mode to edit its profile without moving windows.",
        ))
        .child(
            control_row(8.0)
                .child(form_label("Mode", PROFILE_LABEL))
                .child(cp_combo(vec!["Desktop".into(), "Tiling".into()], mode).w(156.0)),
        )
        .child(
            control_row(8.0)
                .child(form_label("Preset", PROFILE_LABEL))
                .child(
                    cp_combo(
                        Preset::ALL.map(|preset| preset.label().into()).to_vec(),
                        preset,
                    )
                    .w(156.0),
                ),
        )
        .child(
            flow_row()
                .child(
                    control_row(8.0)
                        .child(form_label("Speed", PROFILE_LABEL))
                        .child(speed_slider(speed).disabled(disabled))
                        .child(
                            text(move || format!("{:.2}×", editor.profile().speed)).dyn_style(
                                |s| {
                                    s.font_family(font())
                                        .text_size(theme().font_size)
                                        .text_color(scheme().text)
                                },
                            ),
                        ),
                )
                .child(
                    cp_link("Reset speed", false, move || {
                        editor.update(|profile| profile.speed = 1.0);
                    })
                    .disabled(disabled),
                ),
        )
        .child(editor::controls(editor))
}

/// A track from 0.25x to 3x in steps of 0.25x, with a tick at 1x and the thumb of a push
/// button, which lights up under the pointer.
fn speed_slider(speed: Binding<f32>) -> Div {
    let options = SliderOptions::new().step(SPEED_STEP).inset(TRACK_INSET);
    slider_with(speed, SPEED_MIN, SPEED_MAX, options, |s| {
        let lit = move || s.hovered() || s.dragging();
        let track = div()
            .absolute()
            .left(TRACK_INSET)
            .top((SLIDER_HEIGHT - 4.0) / 2.0)
            .w(TRACK_WIDTH)
            .h(4.0)
            .border(1.0_f32)
            .dyn_style(|st| {
                let c = scheme();
                st.rounded(corner(2.0))
                    .bg(c.field)
                    .border_color(c.field_border)
            });
        let one = (1.0 - SPEED_MIN) / (SPEED_MAX - SPEED_MIN);
        let tick = div()
            .absolute()
            .left(TRACK_INSET + one * TRACK_WIDTH - 0.5)
            .top(SLIDER_HEIGHT - 5.0)
            .w(1.0)
            .h(5.0)
            .dyn_style(|st| st.bg(scheme().field_border));
        let thumb = div()
            .absolute()
            .top((SLIDER_HEIGHT - THUMB_HEIGHT) / 2.0)
            .w(THUMB_WIDTH)
            .h(THUMB_HEIGHT)
            .border(1.0_f32)
            .fill(move || {
                let c = scheme();
                let (top, bottom) = if lit() {
                    (c.button_hot_top, c.button_hot_bottom)
                } else {
                    (c.button_top, c.button_bottom)
                };
                vertical_gradient(&[(0.0, top), (1.0, bottom)])
            })
            .dyn_style(move |st| {
                let c = scheme();
                st.left(TRACK_INSET + s.fraction() * TRACK_WIDTH - THUMB_WIDTH / 2.0)
                    .rounded(corner(2.0))
                    .border_color(if lit() { c.field_focus } else { c.field_border })
            });
        div()
            .relative()
            .flex_none()
            .w(TRACK_WIDTH + 2.0 * TRACK_INSET)
            .h(SLIDER_HEIGHT)
            .child(track)
            .child(tick)
            .child(thumb)
    })
}
