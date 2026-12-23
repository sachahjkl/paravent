use super::*;
use crate::paths::asset;
use crate::settings::settings as shell_settings;
use crate::ui::{cp_button, section_title, vertical_gradient};

#[derive(Clone, Copy, PartialEq)]
struct Charge {
    percentage: f64,
    status: ChargeStatus,
}

#[derive(Clone, Copy, PartialEq)]
enum ChargeStatus {
    OnBattery,
    Charging,
    PluggedIn,
}

impl Charge {
    fn new(
        available: bool,
        percentage: f64,
        on_battery: bool,
        state: BatteryState,
    ) -> Option<Self> {
        if !available || !percentage.is_finite() {
            return None;
        }
        let status = if on_battery {
            ChargeStatus::OnBattery
        } else if state == BatteryState::Charging {
            ChargeStatus::Charging
        } else {
            ChargeStatus::PluggedIn
        };
        Some(Self {
            percentage: percentage.clamp(0.0, 100.0),
            status,
        })
    }

    fn percentage_label(self) -> String {
        format!("{:.0}%", self.percentage)
    }

    fn level_tone(self) -> StatusTone {
        if self.percentage <= 10.0 {
            StatusTone::Bad
        } else if self.percentage <= 25.0 {
            StatusTone::Degraded
        } else {
            StatusTone::Good
        }
    }
}

fn charge() -> Option<Charge> {
    let b = battery();
    Charge::new(b.available(), b.percentage(), b.on_battery(), b.state())
}

fn summary(charge: Option<Charge>) -> String {
    let Some(charge) = charge else {
        return "Power options".into();
    };
    let status = match charge.status {
        ChargeStatus::OnBattery => "On battery",
        ChargeStatus::Charging => "Charging",
        ChargeStatus::PluggedIn => "Plugged in",
    };
    format!("{status} · {}", charge.percentage_label())
}

fn compact_charge(charge: Charge, show_percentage: bool) -> (String, StatusTone) {
    let (label, tone) = match charge.status {
        ChargeStatus::Charging => ("Charging", StatusTone::Good),
        ChargeStatus::PluggedIn => ("Plugged in", StatusTone::Neutral),
        ChargeStatus::OnBattery => match charge.level_tone() {
            StatusTone::Bad => ("Battery critical", StatusTone::Bad),
            StatusTone::Degraded => ("Low battery", StatusTone::Degraded),
            _ => ("Battery", StatusTone::Neutral),
        },
    };
    let text = if show_percentage {
        format!("{label}: {}", charge.percentage_label())
    } else {
        label.into()
    };
    (text, tone)
}

fn gauge(charge: Memo<Option<Charge>>, width: f32, height: f32, panel: bool) -> Div {
    div()
        .flex()
        .items_center()
        .flex_none()
        .pointer_events_none()
        .child(
            div()
                .relative()
                .flex()
                .justify_center()
                .items_center()
                .w(width)
                .h(height)
                .border(1.0_f32)
                .rounded(3.0_f32)
                .border_color(rgb(0x182535))
                .fill(|| {
                    vertical_gradient(&[
                        (0.0, rgb(0xe4eff7)),
                        (0.48, rgb(0x91a6b8)),
                        (1.0, rgb(0x536e87)),
                    ])
                })
                .child(
                    div()
                        .absolute()
                        .left(1.0)
                        .right(1.0)
                        .top(1.0)
                        .bottom(1.0)
                        .rounded(1.0_f32)
                        .fill(|| vertical_gradient(&[(0.0, rgb(0x142232)), (1.0, rgb(0x354e60))])),
                )
                .child(
                    div()
                        .absolute()
                        .left(1.0)
                        .top(1.0)
                        .bottom(1.0)
                        .rounded(1.0_f32)
                        .dyn_style(move |s| {
                            let fraction = charge.get().map_or(0.0, |c| c.percentage / 100.0);
                            s.w((width - 4.0) * fraction as f32)
                        })
                        .fill(move || {
                            let tone = charge.get().map_or(StatusTone::Neutral, Charge::level_tone);
                            indicator_fill(if panel { tone.panel_ink() } else { tone.ink() })
                        }),
                )
                .child(show(
                    move || {
                        charge
                            .get()
                            .is_some_and(|c| c.status == ChargeStatus::Charging)
                    },
                    move || {
                        // The outline keeps the bolt visible over both parts of the gauge.
                        svg()
                            .view_box(0.0, 0.0, 10.0, 12.0)
                            .w(height - 2.0)
                            .h(height - 2.0)
                            .child(
                                svg::path("M5.5 0.8 L2 6.7 H4.6 L3.8 11.2 L8 4.9 H5.2 Z")
                                    .fill_current()
                                    .stroke(SvgPaint::Color(rgb(0x171717)))
                                    .stroke_width(1.2_f32)
                                    .line_join(LineJoin::Round),
                            )
                            .text_color(rgb(0xffe9a1))
                    },
                )),
        )
        .child(
            div()
                .w(2.0)
                .h(5.0)
                .rounded(1.0_f32)
                .fill(|| indicator_fill(rgb(0x9caebe))),
        )
}

pub(super) fn icon(output: &str) -> Div {
    let opener = output.to_owned();
    let name = opener.clone();
    let enabled = memo(|| shell_settings().with(|s| s.power_panel));
    let show_percentage = memo(|| shell_settings().with(|s| s.show_battery_percentage));
    let charge = memo(charge);
    effect(move || {
        if !enabled.get() {
            super::close(Panel::Energy)
        }
    });
    let cell = bar_cell(icon_width, 2.0, move || is_open(&name, Panel::Energy))
        .dyn_style(move |s| if enabled.get() { s } else { s.hidden() })
        .child(show(
            move || charge.get().is_none(),
            || bar_picture(|| asset("power-tray.svg"), 3.0),
        ))
        .child(show(
            move || bar_is_i3() && charge.get().is_some(),
            move || {
                compact_status(move || {
                    charge.get().map_or_else(
                        || (String::new(), StatusTone::Neutral),
                        |charge| compact_charge(charge, show_percentage.get()),
                    )
                })
            },
        ))
        .child(show(
            move || !bar_is_i3() && charge.get().is_some(),
            move || {
                let ink = || bar_theme().text_on_glass;
                div()
                    .flex()
                    .items_center()
                    .gap(4.0_f32)
                    .px(4.0_f32)
                    .pointer_events_none()
                    .child(gauge(charge, 24.0, 12.0, false))
                    .child(show(
                        move || show_percentage.get(),
                        move || {
                            let label = move || {
                                charge
                                    .get()
                                    .map(Charge::percentage_label)
                                    .unwrap_or_default()
                            };
                            div().whitespace_nowrap().child(small_text(label, ink))
                        },
                    ))
            },
        ))
        .on_click(move |_| toggle(&opener, Panel::Energy))
        .on_aux_click(|e| {
            if e.button == Some(PointerButton::Secondary) {
                settings();
            }
        })
        .child(panel_popup(
            output,
            Panel::Energy,
            Align::Center,
            move || panel(charge),
        ));
    super::cell_tooltip(cell, move || summary(charge.get()))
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

fn panel(charge: Memo<Option<Charge>>) -> Div {
    tray_frame()
        .w(274.0)
        .child(
            div()
                .flex()
                .flex_col()
                .p(12.0_f32)
                .gap(8.0_f32)
                .child(section_title("Power options"))
                .child(show(
                    move || charge.get().is_some(),
                    move || {
                        div()
                            .flex()
                            .flex_col()
                            .gap(6.0_f32)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(8.0_f32)
                                    .child(gauge(charge, 34.0, 15.0, true))
                                    .child(body_text(
                                        move || summary(charge.get()),
                                        || scheme().text,
                                    )),
                            )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_battery_is_distinct_from_an_empty_battery() {
        let missing = Charge::new(false, 0.0, false, BatteryState::Unknown);
        assert!(missing.is_none());
        assert_eq!(summary(missing), "Power options");

        let empty = Charge::new(true, 0.0, true, BatteryState::Empty);
        assert_eq!(summary(empty), "On battery · 0%");
        assert!(Charge::new(true, f64::NAN, false, BatteryState::Unknown).is_none());
    }

    #[test]
    fn charging_status_and_rounded_percentage_share_the_reading() {
        let charging = Charge::new(true, 49.7, false, BatteryState::Charging);
        assert_eq!(charging.unwrap().percentage_label(), "50%");
        assert_eq!(summary(charging), "Charging · 50%");

        let pending = Charge::new(true, 80.0, false, BatteryState::PendingCharge);
        assert_eq!(summary(pending), "Plugged in · 80%");
    }

    #[test]
    fn compact_charge_distinguishes_low_battery_from_charging() {
        let charge = |percentage, status| Charge { percentage, status };
        assert_eq!(
            compact_charge(charge(10.0, ChargeStatus::OnBattery), true),
            ("Battery critical: 10%".into(), StatusTone::Bad)
        );
        assert_eq!(
            compact_charge(charge(25.0, ChargeStatus::OnBattery), false),
            ("Low battery".into(), StatusTone::Degraded)
        );
        assert_eq!(
            compact_charge(charge(10.0, ChargeStatus::Charging), true),
            ("Charging: 10%".into(), StatusTone::Good)
        );
    }
}
