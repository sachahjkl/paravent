//! Devices and Printers: the computer, the screens and the USB devices (hubs left out), then the
//! printers with the default one ticked, from `lsusb` and `lpstat`.

use super::common::{icon_or, output_of, page_column};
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
    ("dongle", "input-mouse"),
    ("webcam", "camera-web"),
    ("camera", "camera-web"),
    ("mv5", "audio-input-microphone"),
    ("microphone", "audio-input-microphone"),
    ("audio", "audio-card"),
    ("headset", "audio-headset"),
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
        "audio-input-microphone" => "microphone",
        "audio-headset" => "headset",
        "audio-card" => "sound-card",
        "camera-web" => "webcam",
        "video-display" => "display",
        "drive-removable-media" => "folder",
        _ => "control-panel",
    };
    device_icon(icon, asset)
}

fn interactive(tile: Div, action: impl Fn() + 'static) -> Div {
    let ui = Interaction::new();
    tile.p(5.0)
        .border(1.0)
        .focusable()
        .select_none()
        .interaction(ui)
        .access(|a| a.role(Role::Button))
        .dyn_style(move |s| {
            let c = scheme();
            if ui.hovered() || ui.focus_visible() {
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
    } else if has(&["audio", "headset", "microphone", "mixer"]) {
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
pub fn page() -> Div {
    let devices = signal(Devices::default());
    let selected = signal(None::<(String, String, String)>);
    let queue = signal(None::<(String, String)>);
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
    page_column(10.0)
        .child(heading("Devices and Printers"))
        .child(show(
            move || !failure.with(String::is_empty),
            move || crate::control_panel::note_text(move || failure.get()),
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(8.0)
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
        }))
        .child(dyn_view(move || {
            let count = devices.with(|d| d.usb.len()) + outputs().len() + 1;
            sub_heading(format!("Devices ({count})"))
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
                .gap(12.0)
                .p(12.0)
                .border(1.0)
                .w_full()
                .dyn_style(|s| s.bg(scheme().field).border_color(scheme().menu_divider))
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
            sub_heading(format!("Printers ({count})"))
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
                                let name = printer.clone();
                                queue.set(Some((name.clone(), "Reading…".into())));
                                let target = name.clone();
                                crate::background::off_thread(
                                    move || {
                                        std::process::Command::new("lpstat")
                                            .args(["-o", &target])
                                            .output()
                                    },
                                    move |out| {
                                        if !queue.is_alive()
                                            || !queue.with_untracked(|v| {
                                                v.as_ref().is_some_and(|(n, _)| n == &name)
                                            })
                                        {
                                            return;
                                        }
                                        let jobs = match out {
                                            Ok(result)
                                                if result.status.success()
                                                    && result.stdout.is_empty() =>
                                            {
                                                "No pending jobs.".to_owned()
                                            }
                                            Ok(result) if result.status.success() => {
                                                String::from_utf8_lossy(&result.stdout)
                                                    .lines()
                                                    .take(20)
                                                    .collect::<Vec<_>>()
                                                    .join("\n")
                                            }
                                            _ => "Cannot read this print queue.".into(),
                                        };
                                        queue.set(Some((name, jobs)));
                                    },
                                );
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
            let Some((name, jobs)) = queue.get() else {
                return div();
            };
            page_column(6.0)
                .child(sub_heading(format!("Print queue · {name}")))
                .child(note(jobs))
                .child(cp_link("Close", false, move || queue.set(None)))
        }))
        .child(show(
            move || devices.with(|d| d.printers.is_empty()),
            || note("No printer is set up (CUPS)."),
        ))
}

/// Tiles in rows that wrap.
fn flow(tiles: Vec<Div>) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(12.0)
        .w_full()
        .children(tiles)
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
        .rounded(9.0)
        .border(1.0)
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
        .gap(4.0)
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
                .whitespace_nowrap()
                .dyn_style(|s| {
                    s.font_family(font())
                        .text_size(theme().font_size_small - 1.0)
                        .text_color(scheme().text_muted)
                }),
        );
    }
    column
}
