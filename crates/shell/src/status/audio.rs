//! The volume (QML `Audio`, `VolumeIcon`, `VolumePopup`): the default output of PipeWire, the
//! speaker of the notification area and the volume panel it opens, as Windows 7 shows it: the
//! device at the top, a vertical slider, the mute button, and the link to the Sound window.

use super::{
    Panel, StatusTone, bar_cell, compact_status, footer, icon_width, is_open, lit_row_style,
    one_line, panel_link, panel_popup, small_text, tray_frame,
};
use crate::sound::{device_picture_of, picture};
use crate::theme::{Align, bar_is_i3, bar_theme, scheme, theme};
use crate::ui::glyph::{self, Direction};
use crate::ui::{
    MenuLine, VolumeControl, bar_menu_options, font, mute_button, popup_menu, volume_slider,
    wheel_steps,
};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use std::cell::Cell;

/// What the speaker is called when its device has no name of its own.
const SPEAKERS: &str = "Speakers";
/// A notch of the wheel changes the volume by this many percent, as Windows 7 steps it.
const NOTCH_PERCENT: f64 = 2.0;
/// The height of the slider.
const SLIDER_HEIGHT: f32 = 150.0;
const MIN_WIDTH: f32 = 92.0;
const PLAYER_WIDTH: f32 = 220.0;
const MAX_WIDTH: f32 = 320.0;

thread_local! {
    static DEVICES_OPEN: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
}

/// The outputs are listed under the device's name in the panel.
fn devices_open_signal() -> Signal<bool> {
    DEVICES_OPEN.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (s, _) = create_root(|| signal(false));
            cell.set(Some(s));
            s
        })
    })
}

pub fn set_devices_open(on: bool) {
    devices_open_signal().set(on);
}

/// The default output, when PipeWire has one.
fn sink() -> Option<AudioDevice> {
    audio().default_sink()
}

/// The default output's volume, as the slider and the mute button change it.
fn control() -> VolumeControl {
    crate::sound::default_device_control(false)
}

fn ready() -> bool {
    control().ready()
}

fn muted() -> bool {
    control().muted()
}

/// The volume as a whole percentage.
fn percent() -> i64 {
    control().percent()
}

fn device_name() -> String {
    sink()
        .map(|s| s.description)
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| SPEAKERS.to_owned())
}

/// The outputs to choose from: PipeWire's sinks (a program's stream is not one).
fn outputs() -> Vec<AudioDevice> {
    audio().sinks()
}

/// Changes the volume by a number of percent.
fn step(percent_change: f64) {
    control().step(percent_change);
}

fn toggle_mute() {
    control().toggle_mute();
}

fn open_mixer() {
    crate::sound::open_page(crate::sound::Page::Playback);
}

/// The speaker of the notification area: its waves show the level, a red mark a muted output.
/// A click opens the volume panel, the wheel changes the volume, a middle click mutes, and a
/// right click opens its menu.
pub fn icon(output_name: &str) -> Div {
    let name = output_name.to_owned();
    let anchor = node_ref();
    let menu = signal(false);
    let rest = Cell::new(0.0f32);
    let active = {
        let name = name.clone();
        move || is_open(&name, Panel::Volume)
    };
    let opener = name.clone();
    let lines_name = name.clone();
    let wheel_name = name.clone();
    let cell = bar_cell(icon_width, 2.0, active)
        .node_ref(anchor)
        .child(dyn_view(|| {
            if bar_is_i3() {
                compact_status(|| {
                    if !ready() {
                        ("Vol: unavailable".into(), StatusTone::Bad)
                    } else if muted() {
                        ("Vol: muted".into(), StatusTone::Degraded)
                    } else {
                        (format!("Vol: {}%", percent()), StatusTone::Neutral)
                    }
                })
            } else {
                control().speaker(|| bar_theme().tray_icon_size + 2.0, true)
            }
        }))
        .on_click(move |_| {
            set_devices_open(false);
            super::toggle(&opener, Panel::Volume);
        })
        .on_aux_click(move |e| match e.button {
            Some(PointerButton::Middle) => toggle_mute(),
            Some(PointerButton::Secondary) => menu.set(!menu.get_untracked()),
            _ => {}
        })
        .on_scroll(move |e| {
            // The panel is a child of the icon, so its wheel comes here too: the panel's
            // slider has its own, and its list must scroll.
            if untrack(|| is_open(&wheel_name, Panel::Volume)) {
                return;
            }
            let steps = wheel_steps(e, &rest);
            if steps != 0 {
                e.stop_propagation();
                step(steps as f64 * NOTCH_PERCENT);
            }
        })
        .child(popup_menu(
            move || menu.get(),
            move || menu.set(false),
            bar_menu_options(anchor),
            move || {
                let name = lines_name.clone();
                vec![
                    MenuLine::item("Open Volume Mixer", open_mixer),
                    MenuLine::item("Playback devices", move || {
                        super::open(&name, Panel::Volume);
                        set_devices_open(true);
                    }),
                    MenuLine::item("Mute", toggle_mute)
                        .checked(muted())
                        .enabled(ready()),
                    MenuLine::separator(),
                    MenuLine::item("Sound settings", || {
                        crate::control_panel::open_page("sound");
                    }),
                ]
            },
        ))
        .child(panel_popup(&name, Panel::Volume, Align::Center, panel));
    super::cell_tooltip(cell, || {
        let state = if muted() {
            "Muted".to_owned()
        } else {
            format!("{}%", percent())
        };
        format!("{}: {state}", device_name())
    })
}

/// The volume panel.
fn panel() -> Div {
    on_cleanup(|| set_devices_open(false));
    let devices_open = devices_open_signal();
    let has_player = memo(|| {
        crate::settings::settings().with(|s| s.media_controls) && media().current().is_some()
    });
    let artwork = memo(|| sink().map_or("speaker", |device| device_picture_of(false, &device)));
    let control = control();
    let meter = control.clone();
    tray_frame()
        .max_w(MAX_WIDTH)
        .dyn_style(move |s| {
            s.min_w(if has_player.get() {
                PLAYER_WIDTH
            } else {
                MIN_WIDTH
            })
        })
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(8.0_f32)
                .pt(10.0_f32)
                .pb(10.0_f32)
                .child(
                    div()
                        .self_stretch()
                        .px(10.0_f32)
                        .dyn_style(move |s| if has_player.get() { s } else { s.hidden() })
                        .child(show(
                            move || has_player.get(),
                            crate::taskbar::media_controls,
                        )),
                )
                .child(dyn_view(move || picture(artwork.get(), 32.0)))
                .child(device_line())
                .child(show(move || devices_open.get(), device_list))
                .child(volume_slider(control.clone(), SLIDER_HEIGHT))
                .child(small_text(
                    || percent().to_string(),
                    move || meter.cue().panel_ink(),
                ))
                .child(mute_button(control)),
        )
        .child(footer(
            28.0,
            true,
            panel_link("Mixer", false, || {
                open_mixer();
                super::close(Panel::Volume);
            }),
        ))
}

/// The device's name; with more than one output, a click lists them to choose another.
fn device_line() -> Div {
    let ui = Interaction::new();
    let several = memo(|| outputs().len() > 1);
    let devices_open = devices_open_signal();
    div()
        .self_stretch()
        .mx(6.0)
        .flex()
        .justify_center()
        .overflow_clip()
        .whitespace_nowrap()
        .interaction(ui)
        .on_click(move |_| {
            if untrack(|| several.get()) {
                devices_open.set(!devices_open.get_untracked());
            }
        })
        .dyn_style(move |s| {
            let lit = several.get() && (ui.hovered() || ui.pressed());
            let s = s
                .font_family(font())
                .text_size(theme().font_size_small)
                .text_color(if several.get() && ui.pressed() {
                    scheme().field_focus
                } else if lit {
                    scheme().link
                } else {
                    scheme().text
                });
            let s = if several.get() {
                s.cursor(CursorIcon::Pointer)
            } else {
                s
            };
            if lit { s.underline() } else { s }
        })
        .flex()
        .flex_row()
        .items_center()
        .gap(6.0_f32)
        .child(one_line(text(device_name)))
        .child(dyn_view(move || {
            several.get().then(|| {
                let way = if devices_open.get() {
                    Direction::Up
                } else {
                    Direction::Down
                };
                glyph::arrow(way, 8.0)
            })
        }))
}

/// The outputs, the one in use chosen; a click makes another the default.
fn device_list() -> Div {
    div()
        .self_stretch()
        .mx(6.0)
        .flex()
        .flex_col()
        .gap(1.0_f32)
        .child(for_each(
            || {
                outputs()
                    .into_iter()
                    .map(|device| {
                        let artwork = device_picture_of(false, &device);
                        (device, artwork)
                    })
                    .collect::<Vec<_>>()
            },
            |(device, artwork)| (device.id, device.description.clone(), *artwork),
            |(device, artwork)| {
                let ui = Interaction::new();
                let id = device.id;
                let current = memo(move || sink().is_some_and(|s| s.id == id));
                let label = device.description.clone();
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(24.0)
                    .gap(6.0_f32)
                    .px(6.0_f32)
                    .interaction(ui)
                    .on_click(move |_| {
                        let _ = audio().set_default(&device);
                        set_devices_open(false);
                    })
                    .dyn_style(move |s| lit_row_style(s, current.get(), ui))
                    .child(picture(artwork, 18.0))
                    .child(one_line(small_text(label, || scheme().text).dyn_style(
                        move |s| {
                            if current.get() {
                                s.font_weight(FontWeight::BOLD)
                            } else {
                                s
                            }
                        },
                    )))
            },
        ))
}
