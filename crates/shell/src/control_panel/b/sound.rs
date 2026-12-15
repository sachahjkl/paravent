//! Sound: the playback and recording devices from PipeWire, the default of each marked, a
//! button to make another one the default, and links to the pages of the Sound window.

use super::common::{control_row, flow_row, muted_small, page_column, section, tinted_text};
use crate::control_panel::{heading, note};
use crate::sound::Page;
use crate::theme::scheme;
use crate::ui::glyph;
use crate::ui::{cp_button, cp_link, ink_asset};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;

const ROW_ICON: f32 = 28.0;

pub fn page() -> Div {
    let sound = audio();
    page_column(24.0)
        .child(heading("Sound"))
        .child(
            section("Playback")
                .child(for_each(
                    move || sound.sinks(),
                    |d| (d.id, d.name.clone(), d.description.clone()),
                    move |d| device_row(d, true),
                ))
                .child(show(
                    move || sound.sinks().is_empty(),
                    || note("No output devices."),
                ))
                .child(
                    flow_row()
                        .child(sound_link("Program volume", Page::Playback))
                        .child(sound_link(
                            "Output ports, balance and volume",
                            Page::Outputs,
                        )),
                ),
        )
        .child(
            section("Recording")
                .child(for_each(
                    move || sound.sources(),
                    |d| (d.id, d.name.clone(), d.description.clone()),
                    move |d| device_row(d, false),
                ))
                .child(show(
                    move || sound.sources().is_empty(),
                    || note("No input devices."),
                ))
                .child(
                    flow_row()
                        .child(sound_link("Programs recording sound", Page::Recording))
                        .child(sound_link("Input ports, balance and volume", Page::Inputs)),
                ),
        )
        .child(
            section("Desktop sounds").child(crate::sound::scheme_controls().flex_wrap().w_full()),
        )
        .child(
            section("Audio hardware")
                .child(cp_link("Pair a Bluetooth audio device", false, || {
                    crate::control_panel::open_page("bluetooth")
                }))
                .child(sound_link(
                    "Sound card profiles (HDMI, analog, off)",
                    Page::Configuration,
                )),
        )
}

/// A link that opens the Sound window on `page`.
fn sound_link(label: &'static str, page: Page) -> Div {
    cp_link(label, false, move || crate::sound::open_page(page))
}

/// A device: its icon, name and default status or action.
fn device_row(device: AudioDevice, playback: bool) -> Div {
    let sound = audio();
    let id = device.id;
    let is_default = memo(move || {
        let default = if playback {
            sound.default_sink()
        } else {
            sound.default_source()
        };
        default.is_some_and(|d| d.id == id)
    });
    let icon = if playback {
        img(|| ink_asset("speaker-3.svg"))
            .size(ROW_ICON)
            .object_fit(ObjectFit::Contain)
            .into_view()
    } else {
        glyph::microphone(24.0)
            .dyn_style(|s| s.text_color(scheme().text_muted))
            .into_view()
    };
    let name = if device.description.is_empty() {
        device.name.clone()
    } else {
        device.description.clone()
    };
    control_row(12.0)
        .w_full()
        .min_h(36.0)
        .child(
            div()
                .flex_none()
                .w(ROW_ICON)
                .flex()
                .justify_center()
                .child(icon),
        )
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .child(tinted_text(name, || scheme().text)),
        )
        .child(
            div()
                .flex_none()
                .w(104.0)
                .flex()
                .justify_end()
                .child(show(
                    move || is_default.get(),
                    || muted_small("Default device"),
                ))
                .child(show(
                    move || !is_default.get(),
                    move || {
                        let chosen = device.clone();
                        cp_button("Set default", move || {
                            let _ = audio().set_default(&chosen);
                        })
                    },
                )),
        )
}
