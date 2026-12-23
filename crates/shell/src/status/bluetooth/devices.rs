//! Rows keep their identity when a device connects or reports a new battery level.

use super::*;
use crate::ui::resolved_icon;

pub(super) fn list(advanced: bool) -> Div {
    let expanded = signal(String::new());
    let paths = memo(|| adapter().map_or_else(Vec::new, |a| bluetooth().device_paths(a.path())));
    div()
        .flex()
        .flex_col()
        .gap(3.0_f32)
        .child(section_title("Devices"))
        .child(show(
            move || paths.with(Vec::is_empty),
            || {
                small_text(
                    || {
                        if adapter().is_some_and(|a| a.discovering) {
                            "No devices found yet."
                        } else {
                            "Select Find devices to search nearby."
                        }
                    },
                    || scheme().text_muted,
                )
            },
        ))
        .child(for_each(
            move || paths.get(),
            String::clone,
            move |path| device_row(path, expanded, advanced),
        ))
}

type Device = Memo<Option<BluetoothDevice>>;

fn artwork(icon: &str) -> Option<&'static str> {
    let file = match icon.trim_end_matches("-symbolic") {
        "audio-headphones" | "audio-earbuds" => "icons/headphones.png",
        "audio-headset" | "audio-handsfree" => "icons/headset.png",
        "audio-speakers" | "audio-speaker" | "audio-card" => "icons/speaker.png",
        "audio-microphone" => "icons/microphone.png",
        "camera-web" | "camera-video" => "icons/webcam.png",
        "computer" | "computer-laptop" => "icons/computer.png",
        "video-display" => "icons/display.png",
        "input-mouse" | "input-touchpad" => "bluetooth-device-mouse.svg",
        "input-keyboard" => "bluetooth-device-keyboard.svg",
        "phone" | "phone-smartphone" | "phone-mobile" => "bluetooth-device-phone.svg",
        "input-gaming" | "input-gamepad" | "input-joystick" => "bluetooth-device-gamepad.svg",
        _ => return None,
    };
    Some(file)
}

fn artwork_for_name(name: &str) -> Option<&'static str> {
    name.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find_map(|word| {
            artwork(match word {
                "headphones" | "earbuds" | "airpods" => "audio-headphones",
                "headset" => "audio-headset",
                "speaker" => "audio-speakers",
                "mouse" | "touchpad" => "input-mouse",
                "keyboard" => "input-keyboard",
                "phone" | "iphone" | "smartphone" => "phone",
                "gamepad" | "controller" => "input-gaming",
                _ => return None,
            })
        })
}

fn device_picture(d: &BluetoothDevice) -> std::path::PathBuf {
    if let Some(file) = artwork(&d.icon) {
        return asset(file);
    }
    if !matches!(
        d.icon.as_str(),
        "" | "bluetooth" | "bluetooth-symbolic" | "bluetooth-active"
    ) && let Some(file) = resolved_icon(&d.icon, 48)
    {
        return file;
    }
    asset(artwork_for_name(&d.name).unwrap_or("bluetooth-device.svg"))
}

fn status(d: &BluetoothDevice) -> (&'static str, StatusTone, Option<u8>, bool) {
    if let Some(action) = state().working.with(|w| w.get(d.path()).copied()) {
        return (action, StatusTone::Info, None, false);
    }
    let (label, tone) = if d.connected {
        ("Connected", StatusTone::Good)
    } else if d.paired {
        ("Paired", StatusTone::Info)
    } else {
        ("Not paired", StatusTone::Neutral)
    };
    (label, tone, d.battery, d.trusted)
}

fn status_line(found: Device) -> View {
    let status = memo(move || found.with(|d| d.as_ref().map(status)));
    dyn_view(move || {
        status.get().map(|(label, tone, battery, trusted)| {
            let muted = StatusTone::Neutral.panel_ink();
            let mut runs = vec![span(label).text_color(tone.panel_ink())];
            if let Some(level) = battery {
                let tone = match level {
                    0..=10 => StatusTone::Bad,
                    11..=25 => StatusTone::Degraded,
                    _ => StatusTone::Good,
                };
                runs.push(span(" · ").text_color(muted));
                runs.push(span(format!("Battery {level}%")).text_color(tone.panel_ink()));
            }
            if trusted {
                runs.push(span(" · Trusted").text_color(muted));
            }
            rich_text(runs)
                .font_family(crate::ui::font())
                .text_size(crate::theme::theme().font_size_small)
        })
    })
}

fn device_row(path: String, expanded: Signal<String>, advanced: bool) -> Div {
    let ui = Interaction::new();
    let key = path.clone();
    let found = memo(move || bluetooth().device(&key));
    let key = path.clone();
    let open = memo(move || expanded.with(|value| *value == key));
    let size = if advanced { 36.0 } else { 28.0 };
    let icon = memo(move || {
        found
            .with(|device| device.as_ref().map(device_picture))
            .unwrap_or_else(|| asset("bluetooth-device.svg"))
    });
    let head = row()
        .p(6.0_f32)
        .cursor(CursorIcon::Pointer)
        .on_click(move |_| {
            expanded.set(if untrack(|| open.get()) {
                String::new()
            } else {
                path.clone()
            })
        })
        .child(
            img(move || icon.get())
                .size(size)
                .object_fit(ObjectFit::Contain),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(0.0)
                .child(one_line(
                    body_text(
                        move || {
                            found.with(|d| d.as_ref().map(|d| d.name.clone()).unwrap_or_default())
                        },
                        || scheme().text,
                    )
                    .dyn_style(move |s| {
                        if found.with(|d| d.as_ref().is_some_and(|d| d.connected)) {
                            s.font_weight(FontWeight::BOLD)
                        } else {
                            s
                        }
                    }),
                ))
                .child(status_line(found)),
        )
        .child(body_text(
            move || if open.get() { "−" } else { "+" },
            || scheme().text_muted,
        ));
    div()
        .flex()
        .flex_col()
        .interaction(ui)
        .dyn_style(move |s| lit_row_style(s, open.get(), ui))
        .child(head)
        .child(show(move || open.get(), move || actions(found)))
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Main,
    Rename,
    Forget,
}

fn actions(found: Device) -> Div {
    let form = signal(Form::Main);
    let flag = move |test: fn(&BluetoothDevice) -> bool| {
        memo(move || found.with(|d| d.as_ref().is_some_and(test)))
    };
    let paired = flag(|d| d.paired);
    let connected = flag(|d| d.connected);
    let trusted = flag(|d| d.trusted);
    let working = memo(move || {
        found.with(|d| {
            d.as_ref()
                .and_then(|d| state().working.with(|w| w.get(d.path()).copied()))
        })
    });
    let act = move |action, f: fn(&BluetoothDevice) -> Operation| {
        if let Some(d) = untrack(|| found.get()) {
            work(d.path(), action, || f(&d));
        }
    };
    let pair = move || {
        if !matches!(
            untrack(|| bluetooth().agent()),
            BluetoothAgent::Default | BluetoothAgent::Local(_)
        ) {
            state()
                .error
                .set("Wait for the Bluetooth pairing agent and try again.".into());
            return;
        }
        act(PAIRING, BluetoothDevice::pair);
    };
    let name = signal(String::new());
    let rename = move || {
        let value = name.get_untracked().trim().to_owned();
        if value.is_empty() || value.len() > 248 || value.chars().any(char::is_control) {
            state()
                .error
                .set("Enter a name between 1 and 248 bytes without control characters.".into());
            return;
        }
        if let Some(d) = untrack(|| found.get()) {
            work(d.path(), "Renaming…", || d.rename(value));
            form.set(Form::Main);
        }
    };
    let back = move || form.set(Form::Main);
    let primary = row()
        .justify_end()
        .child(cp_button("Pair", pair).dyn_style(visible(move || !paired.get())))
        .child(
            cp_button(
                move || {
                    if connected.get() {
                        "Disconnect"
                    } else {
                        "Connect"
                    }
                },
                move || {
                    if untrack(|| connected.get()) {
                        act("Disconnecting…", BluetoothDevice::disconnect);
                    } else {
                        act("Connecting…", BluetoothDevice::connect);
                    }
                },
            )
            .dyn_style(visible(move || connected.get() || paired.get())),
        );
    let links = row()
        .justify_between()
        .child(
            panel_link(
                move || {
                    if trusted.get() {
                        "Remove trust"
                    } else {
                        "Trust"
                    }
                },
                true,
                move || {
                    act("Changing trust…", |d| d.set_trusted(!d.trusted));
                },
            )
            .dyn_style(visible(move || paired.get() || trusted.get())),
        )
        .child(panel_link("Rename", true, move || {
            if let Some(d) = untrack(|| found.get()) {
                name.set(d.name);
                form.set(Form::Rename);
            }
        }))
        .child(panel_link("Forget…", true, move || {
            form.set(Form::Forget)
        }));
    div()
        .flex()
        .flex_col()
        .gap(7.0_f32)
        .px(9.0_f32)
        .pb(9.0_f32)
        .child(small_text(
            move || found.with(|d| d.as_ref().map(|d| d.address.clone()).unwrap_or_default()),
            || scheme().text_muted,
        ))
        .child(
            row()
                .justify_end()
                .dyn_style(visible(move || working.get() == Some(PAIRING)))
                .child(cp_button("Cancel pairing", move || {
                    act("Canceling…", BluetoothDevice::cancel_pairing)
                })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(8.0_f32)
                .dyn_style(visible(move || {
                    working.get().is_none() && form.get() == Form::Main
                }))
                .child(primary)
                .child(links),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(6.0_f32)
                .dyn_style(visible(move || form.get() == Form::Rename))
                .child(field(name, "Device name", false))
                .child(
                    row()
                        .justify_end()
                        .child(cp_button("Cancel", back))
                        .child(cp_button("Save", rename)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(6.0_f32)
                .dyn_style(visible(move || form.get() == Form::Forget))
                .child(body_text(
                    "Forget this device and remove its pairing?",
                    || scheme().text,
                ))
                .child(
                    row()
                        .justify_end()
                        .child(cp_button("Cancel", back))
                        .child(cp_button("Forget", move || {
                            act("Forgetting…", BluetoothDevice::forget);
                            back();
                        })),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_artwork_covers_standard_classes_and_known_names() {
        assert_eq!(
            artwork("audio-headphones-symbolic"),
            Some("icons/headphones.png")
        );
        assert_eq!(
            artwork("input-keyboard"),
            Some("bluetooth-device-keyboard.svg")
        );
        assert_eq!(
            artwork_for_name("Magic Mouse"),
            Some("bluetooth-device-mouse.svg")
        );
        assert_eq!(
            artwork_for_name("iPhone 16"),
            Some("bluetooth-device-phone.svg")
        );
        assert_eq!(artwork_for_name("Soundbox"), None);
    }
}
