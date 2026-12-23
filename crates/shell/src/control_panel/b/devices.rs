//! Devices and Printers: the computer, the screens and the USB devices (hubs left out), then the
//! printers with the default one ticked, from `lsusb` and `lpstat`.

use super::common::{flow_row, icon_or, output_of, page_column, section};
use crate::control_panel::{heading, note, sub_heading};
use crate::theme::{scheme, theme};
use crate::ui::glyph;
use crate::ui::{cp_link, font, shell_icon};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;

/// The tick on the default printer, as Windows marks it: a green disc with a white tick.
const DEFAULT_TICK: Color = rgb(0x3fbf3a);
const DEFAULT_TICK_INK: Color = Color::WHITE;
/// A tile: its width, and the room of its icon.
const TILE_WIDTH: f32 = 120.0;
const ICON_SIZE: f32 = 48.0;
const ICON_ROOM: f32 = 52.0;

/// The USB devices, the printers and the default one, as one script prints them.
const LIST_SCRIPT: &str = "echo '#usb'; lsusb 2>/dev/null | grep -v -i 'hub'; \
     echo '#printers'; lpstat -p 2>/dev/null | awk '/^printer/ {print $2 \"\\t\" $4}'; \
     echo '#default'; lpstat -d 2>/dev/null | sed -n 's/.*: //p'";

/// The words of a device's name, and the icon of the theme that fits them.
const KINDS: &[(&str, &str)] = &[
    ("keyboard", "input-keyboard"),
    ("desktop", "input-keyboard"),
    ("mouse", "input-mouse"),
    ("touchpad", "input-touchpad"),
    ("gamepad", "input-gamepad"),
    ("dongle", "input-mouse"),
    ("webcam", "camera-web"),
    ("camera", "camera-web"),
    ("mv5", "audio-input-microphone"),
    ("microphone", "audio-input-microphone"),
    ("headset", "audio-headset"),
    ("headphone", "audio-headphones"),
    ("speaker", "audio-speakers"),
    ("audio", "audio-card"),
    ("monitor", "video-display"),
    ("display", "video-display"),
    ("yubikey", "dialog-password"),
    ("security", "dialog-password"),
    ("storage", "drive-removable-media"),
    ("flash", "drive-removable-media"),
    ("bluetooth", "bluetooth"),
    ("led", "preferences-desktop-color"),
];

#[derive(Clone, Debug, Default, PartialEq)]
struct Printer {
    name: String,
    state: String,
}

/// What the page shows, read by a worker: the icons are looked up in the theme there too.
#[derive(Clone, Debug, Default, PartialEq)]
struct Devices {
    /// The name of each USB device, and its icon.
    usb: Vec<(String, String, String)>,
    /// The icons of a screen and of a printer.
    display_icon: String,
    printer_icon: String,
    printers: Vec<Printer>,
    default_printer: String,
}

fn read_devices() -> Devices {
    let text = output_of("sh", &["-c", LIST_SCRIPT]);
    let mut devices = Devices::default();
    let mut section = "";
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('#') {
            section = match name {
                "usb" => "usb",
                "printers" => "printers",
                "default" => "default",
                _ => "",
            };
            continue;
        }
        match section {
            "usb" => {
                let fields = line.split_whitespace().collect::<Vec<_>>();
                if fields.len() < 6 {
                    continue;
                }
                let id = format!(
                    "USB {} · Bus {} · Device {}",
                    fields[5],
                    fields[1],
                    fields[3].trim_end_matches(':')
                );
                let name = if fields.len() > 6 {
                    fields[6..].join(" ")
                } else {
                    fields[5].into()
                };
                let icon = icon_for(&name);
                devices.usb.push((name, icon, id));
            }
            "printers" => {
                let (name, state) = line.split_once('\t').unwrap_or((line, ""));
                devices.printers.push(Printer {
                    name: name.to_owned(),
                    state: state.to_owned(),
                });
            }
            "default" => devices.default_printer = line.trim().to_owned(),
            _ => {}
        }
    }
    devices.display_icon = device_icon("video-display", "display");
    devices.printer_icon = device_icon("printer", "documents");
    devices
}

/// An icon of the theme that fits a device's name. It looks in the theme: call it on a worker
/// thread only.
fn device_icon(icon: &str, asset: &str) -> String {
    if let Some(file) = crate::paths::device_artwork(icon) {
        return crate::paths::asset(file).to_string_lossy().into_owned();
    }
    icon_or(
        icon,
        &crate::paths::asset(&format!("icons/{asset}.png")).to_string_lossy(),
    )
}

fn icon_for(name: &str) -> String {
    let lower = name.to_lowercase();
    let icon = KINDS
        .iter()
        .find(|(word, _)| lower.contains(word))
        .map_or("drive-harddisk-usb", |(_, icon)| icon);
    let asset = match icon {
        "drive-removable-media" => "folder",
        _ => "control-panel",
    };
    device_icon(icon, asset)
}

fn interactive(tile: Div, action: impl Fn() + 'static) -> Div {
    let ui = Interaction::new();
    tile.p(5.0_f32)
        .border(1.0_f32)
        .focusable()
        .select_none()
        .interaction(ui)
        .access(|a| a.role(Role::Button))
        .dyn_style(move |s| {
            let c = scheme();
            if ui.pressed() {
                s.bg(c.selection.mix(c.field_focus, 0.18))
                    .border_color(c.selection_border)
            } else if ui.hovered() || ui.focus_visible() {
                s.bg(c.selection).border_color(c.selection_border)
            } else {
                s.border_color(rgba(0))
            }
        })
        .on_click(move |_| action())
}
fn usb_settings(name: &str) -> (&'static str, &'static str) {
    let lower = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    if has(&["mouse", "keyboard", "dongle", "receiver", "touchpad"]) {
        ("Input settings", "input")
    } else if has(&[
        "audio",
        "headset",
        "headphone",
        "speaker",
        "microphone",
        "mixer",
    ]) {
        ("Sound settings", "sound")
    } else if has(&["bluetooth"]) {
        ("Bluetooth settings", "bluetooth")
    } else if has(&["network", "ethernet", "wireless", "wi-fi"]) {
        ("Network settings", "network")
    } else if has(&["storage", "flash", "disk"]) {
        ("Storage information", "maintenance")
    } else {
        ("System information", "about")
    }
}
#[derive(Clone, PartialEq)]
struct Job {
    id: String,
    owner: String,
    size: u64,
    submitted: String,
}

fn print_jobs(printer: String) -> Result<Vec<Job>, String> {
    let output = std::process::Command::new("lpstat")
        .args(["-o", &printer])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("Cannot read this print queue.".into());
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .take(20)
        .map(|row| {
            let mut fields = row.split_whitespace();
            let invalid = || "Cannot read the print job details.".to_owned();
            Ok(Job {
                id: fields
                    .next()
                    .ok_or_else(invalid)?
                    .rsplit('-')
                    .next()
                    .unwrap_or_default()
                    .into(),
                owner: fields.next().ok_or_else(invalid)?.into(),
                size: fields
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(invalid)?,
                submitted: fields.collect::<Vec<_>>().join(" "),
            })
        })
        .collect()
}

fn print_queue(name: String) -> Div {
    let result = signal(None::<Result<Vec<Job>, String>>);
    let load = move || {
        let printer = name.clone();
        result.set(None);
        crate::background::off_thread(
            move || print_jobs(printer),
            move |jobs| {
                if result.is_alive() {
                    result.set(Some(jobs))
                }
            },
        )
    };
    load();
    page_column(6.0).child(dyn_view(move || {
        let mut list = page_column(6.0);
        match result.get() {
            None => return note("Reading…"),
            Some(Err(message)) => list = list.child(note(message)),
            Some(Ok(jobs)) if jobs.is_empty() => list = list.child(note("No pending jobs.")),
            Some(Ok(jobs)) => {
                list = list.child(note("Pending jobs · first 20"));
                for job in jobs {
                    list = list.child(
                        super::common::control_row(12.0)
                            .py(4.0_f32)
                            .w_full()
                            .child(crate::ui::desktop_icon("documents", 24.0))
                            .child(
                                page_column(3.0)
                                    .flex_1()
                                    .min_w(0.0)
                                    .child(sub_heading(format!("Job {} · {}", job.id, job.owner)))
                                    .child(note(job.submitted)),
                            )
                            .child(note(format!("{} KiB", job.size.div_ceil(1024)))),
                    );
                }
            }
        }
        let refresh = load.clone();
        list.child(cp_link("Refresh queue", false, refresh))
    }))
}

pub fn page() -> Div {
    let devices = signal(Devices::default());
    let selected = signal(None::<(String, String, String)>);
    let queue = signal(None::<String>);
    let failure = signal(String::new());
    let refresh = move || {
        crate::background::off_thread(read_devices, move |found| {
            if devices.is_alive() {
                selected.set(None);
                queue.set(None);
                devices.set(found)
            }
        })
    };
    refresh();
    page_column(12.0)
        .child(heading("Devices & printers"))
        .child(show(
            move || !failure.with(String::is_empty),
            move || crate::control_panel::note_text(move || failure.get()),
        ))
        .child(
            section("Device settings")
                .child(
                    flow_row()
                        .child(crate::ui::cp_button("Scan for changes", refresh))
                        .child(crate::ui::cp_button("Displays", || {
                            crate::control_panel::open_page("display")
                        }))
                        .child(crate::ui::cp_button("Input devices", || {
                            crate::control_panel::open_page("input")
                        }))
                        .child(crate::ui::cp_button("Audio", || {
                            crate::control_panel::open_page("sound")
                        })),
                )
                .child(cp_link("Pair and manage Bluetooth devices", false, || {
                    crate::control_panel::open_page("bluetooth")
                })),
        )
        .child(dyn_view(move || {
            let count = devices.with(|d| d.usb.len()) + outputs().len() + 1;
            sub_heading(format!("Devices ({count})")).pt(8.0_f32)
        }))
        .child(dyn_view(move || {
            let computer = crate::paths::asset("icons/computer.png")
                .display()
                .to_string();
            let mut tiles = vec![interactive(
                tile("Computer".into(), "System info".into(), computer, false),
                || crate::control_panel::open_page("about"),
            )];
            for output in outputs() {
                // Some screens do not say their model.
                let label = if output.model.is_empty() || output.model == "Unknown" {
                    "Display".to_owned()
                } else {
                    output.model.clone()
                };
                let detail = format!(
                    "{} · {} × {}",
                    output.name, output.logical_size.width, output.logical_size.height
                );
                tiles.push(interactive(
                    tile(
                        label,
                        detail,
                        devices.with(|d| d.display_icon.clone()),
                        false,
                    ),
                    || crate::control_panel::open_page("display"),
                ));
            }
            for (name, icon, id) in devices.with(|d| d.usb.clone()) {
                tiles.push(interactive(
                    tile(name.clone(), "Properties".into(), icon.clone(), false),
                    move || selected.set(Some((name.clone(), id.clone(), icon.clone()))),
                ));
            }
            flow(tiles)
        }))
        .child(dyn_view(move || {
            let Some((name, id, icon)) = selected.get() else {
                return div();
            };
            let (action, page) = usb_settings(&name);
            div()
                .flex()
                .flex_row()
                .gap(12.0_f32)
                .w_full()
                .child(shell_icon(icon, 36.0))
                .child(
                    page_column(4.0)
                        .flex_1()
                        .min_w(0.0)
                        .child(sub_heading(name))
                        .child(note(id))
                        .child(cp_link(action, false, move || {
                            crate::control_panel::open_page(page)
                        })),
                )
                .child(cp_link("Close", false, move || selected.set(None)))
        }))
        .child(dyn_view(move || {
            let count = devices.with(|d| d.printers.len());
            sub_heading(format!("Printers ({count})")).pt(8.0_f32)
        }))
        .child(dyn_view(move || {
            let (printers, default, icon) = devices.with(|d| {
                (
                    d.printers.clone(),
                    d.default_printer.clone(),
                    d.printer_icon.clone(),
                )
            });
            flow(
                printers
                    .into_iter()
                    .map(|p| {
                        let marked = p.name == default;
                        let printer = p.name.clone();
                        let card = interactive(
                            tile(
                                p.name.replace('_', " "),
                                format!("{} · Queue", p.state),
                                icon.clone(),
                                marked,
                            ),
                            move || {
                                queue.set(Some(printer.clone()));
                            },
                        );
                        if marked {
                            return card;
                        }
                        let name = p.name;
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(card)
                            .child(cp_link("Set as default", false, move || {
                                let name = name.clone();
                                crate::background::off_thread(
                                    move || {
                                        std::process::Command::new("lpoptions")
                                            .args(["-d", &name])
                                            .output()
                                    },
                                    move |result| {
                                        if devices.is_alive() {
                                            if result.is_ok_and(|out| out.status.success()) {
                                                failure.set(String::new());
                                                refresh()
                                            } else {
                                                failure.set(
                                                    "Cannot change the default printer.".into(),
                                                );
                                            }
                                        }
                                    },
                                );
                            }))
                    })
                    .collect(),
            )
        }))
        .child(dyn_view(move || {
            let Some(name) = queue.get() else {
                return div();
            };
            section(format!("Print queue · {name}"))
                .child(print_queue(name))
                .child(cp_link("Close", false, move || queue.set(None)))
        }))
        .child(show(
            move || devices.with(|d| d.printers.is_empty()),
            || note("No printer is set up (CUPS)."),
        ))
}

/// Tiles in rows that wrap.
fn flow(tiles: Vec<Div>) -> Div {
    flow_row().items_start().children(tiles)
}

/// A device: its icon, its name under it, and a detail under that. `marked` ticks the default
/// one.
fn tile(label: String, detail: String, icon: String, marked: bool) -> Div {
    let tick = div()
        .absolute()
        .left(TILE_WIDTH / 2.0 + 10.0)
        .top(30.0)
        .w(18.0)
        .h(18.0)
        .rounded(9.0_f32)
        .border(1.0_f32)
        .border_color(DEFAULT_TICK_INK)
        .bg(DEFAULT_TICK)
        .flex()
        .items_center()
        .justify_center()
        .child(glyph::tick(10.0).text_color(DEFAULT_TICK_INK));
    let mut icon_room = div()
        .relative()
        .w_full()
        .h(ICON_ROOM)
        .flex()
        .items_center()
        .justify_center()
        .child(shell_icon(icon, ICON_SIZE));
    if marked {
        icon_room = icon_room.child(tick);
    }
    let shown_detail = !detail.is_empty();
    let mut column = div()
        .flex()
        .flex_col()
        .items_center()
        .flex_none()
        .w(TILE_WIDTH)
        .gap(4.0_f32)
        .child(icon_room)
        .child(
            text(label)
                .w_full()
                .text_align(TextAlign::Center)
                .dyn_style(|s| {
                    s.font_family(font())
                        .text_size(theme().font_size_small)
                        .text_color(scheme().text)
                }),
        );
    if shown_detail {
        column = column.child(
            text(detail)
                .w_full()
                .text_align(TextAlign::Center)
                .dyn_style(|s| {
                    s.font_family(font())
                        .text_size(theme().font_size_small - 1.0)
                        .text_color(scheme().text_muted)
                }),
        );
    }
    column
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specific_devices_take_priority_over_generic_audio() {
        for (name, image) in [
            ("USB Audio Headphones", "headphones.png"),
            ("USB Audio Headset", "headset.png"),
            ("USB Audio Speaker", "speaker.png"),
        ] {
            assert!(icon_for(name).ends_with(image));
            assert_eq!(usb_settings(name).1, "sound");
        }
        assert!(icon_for("USB Keyboard").ends_with("device-keyboard.svg"));
    }
}
