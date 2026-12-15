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

fn status(d: &BluetoothDevice) -> String {
    if let Some(action) = state().working.with(|w| w.get(d.path()).copied()) {
        return action.to_owned();
    }
    let mut label = if d.connected {
        "Connected"
    } else if d.paired {
        "Paired"
    } else {
        "Not paired"
    }
    .to_owned();
    if let Some(level) = d.battery {
        label.push_str(&format!(" · Battery {level}%"));
    }
    if d.trusted {
        label.push_str(" · Trusted");
    }
    label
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
            .with(|device| device.as_ref().and_then(|d| resolved_icon(&d.icon, 48)))
            .unwrap_or_else(|| asset("bluetooth.svg"))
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
                .child(small_text(
                    move || found.with(|d| d.as_ref().map(status).unwrap_or_default()),
                    || scheme().text_muted,
                )),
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
