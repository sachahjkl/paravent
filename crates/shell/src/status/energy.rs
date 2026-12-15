use super::*;
use crate::paths::asset;
use crate::ui::{cp_button, popup_frame, section_title, shell_tooltip};

fn summary() -> String {
    let b = battery();
    if !b.available() {
        return "Power options".into();
    }
    let status = if b.on_battery() {
        "On battery"
    } else if b.charging() && b.percentage() < 100.0 {
        "Charging"
    } else {
        "Plugged in"
    };
    format!("{status} · {:.0}%", b.percentage())
}

pub(super) fn icon(output: &str) -> Div {
    let opener = output.to_owned();
    let name = opener.clone();
    let enabled = memo(|| crate::settings::settings().with(|s| s.power_panel));
    effect(move || {
        if !enabled.get() {
            super::close(Panel::Energy)
        }
    });
    let cell = bar_cell(icon_width, 2.0, move || is_open(&name, Panel::Energy))
        .dyn_style(move |s| if enabled.get() { s } else { s.hidden() })
        .child(bar_picture(|| asset("power-white.svg"), 3.0))
        .on_click(move |_| toggle(&opener, Panel::Energy))
        .on_aux_click(|e| {
            if e.button == Some(PointerButton::Secondary) {
                settings();
            }
        })
        .child(panel_popup(output, Panel::Energy, Align::Center, panel));
    shell_tooltip(cell, untrack(|| away_from_bar(Align::Center)), summary)
}

fn settings() {
    super::close(Panel::Energy);
    crate::control_panel::open_page("notifications");
}

fn profiles() -> Div {
    let service = power_profiles();
    let message = signal(String::new());
    div()
        .flex()
        .flex_col()
        .gap(5.0_f32)
        .child(dyn_view(move || {
            let mut list = div().flex().flex_col().gap(5.0_f32);
            if !service.available() {
                return list;
            }
            for name in service.profiles() {
                let id = name.clone();
                let label = match name.as_str() {
                    "power-saver" => "Power saver",
                    "balanced" => "Balanced",
                    "performance" => "Performance",
                    _ => &name,
                }
                .to_owned();
                list = list.child(cp_button(
                    move || {
                        if service.active() == id {
                            format!("✓ {label}")
                        } else {
                            label.clone()
                        }
                    },
                    move || {
                        message.set(String::new());
                        service.set_active(&name).then(move |result| {
                            if let Err(e) = result {
                                message.set(e.to_string());
                            }
                        });
                    },
                ));
            }
            list
        }))
        .child(show(
            move || !message.with(String::is_empty),
            move || crate::control_panel::note_text(move || message.get()),
        ))
}

fn panel() -> Div {
    popup_frame()
        .w(274.0)
        .child(
            div()
                .flex()
                .flex_col()
                .p(12.0_f32)
                .gap(8.0_f32)
                .child(section_title("Power options"))
                .child(show(
                    || battery().available(),
                    || {
                        div()
                            .flex()
                            .flex_col()
                            .gap(6.0_f32)
                            .child(body_text(summary, || scheme().text))
                            .child(crate::control_panel::note_text(|| {
                                let b = battery();
                                let time = if b.on_battery() {
                                    b.time_to_empty()
                                } else {
                                    b.time_to_full()
                                };
                                let mut info = format!(
                                    "{:.1} Wh / {:.1} Wh · {:.1} W",
                                    b.energy(),
                                    b.energy_full(),
                                    b.energy_rate()
                                );
                                if let Some(t) = time {
                                    let mins = t.as_secs() / 60;
                                    let status = if b.on_battery() {
                                        "remaining"
                                    } else {
                                        "until full"
                                    };
                                    info.push_str(&format!(
                                        "\n{} h {} min {status}",
                                        mins / 60,
                                        mins % 60
                                    ));
                                }
                                if let Some(health) = b.health() {
                                    info.push_str(&format!("\nBattery health: {health:.0}%"));
                                }
                                info
                            }))
                    },
                ))
                .child(profiles())
                .child(cp_button("Sleep", || {
                    super::close(Panel::Energy);
                    crate::power::run_power("sleep");
                })),
        )
        .child(footer(
            32.0,
            true,
            panel_link("Notification area settings", false, settings),
        ))
}
