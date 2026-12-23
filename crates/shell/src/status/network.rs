//! The network tray icon and popup. The popup shows the primary connection and nearby Wi-Fi
//! networks. A network row opens its connection controls.

use super::{
    ERROR_RED, FOOTER_DARK, FOOTER_LIGHT, Panel, StatusTone, badge, bar_cell, compact_status,
    icon_width, indicator_fill, is_open, lit_row_style, one_line, panel_link, panel_popup,
    small_text, tray_frame,
};
use crate::paths::asset;
use crate::theme::{
    Align, away_from_bar, bar_is_i3, bar_theme, corner, field_radius, popup_radius, scheme, theme,
};
use crate::ui::glyph;
use crate::ui::{
    MenuLine, bar_menu_options, cp_button, dark_look, font, heading_font, popup_menu,
    section_title, shell_tooltip, themed_scroll,
};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use anti_webui::shell::{AccessPoint, DeviceKind, NetError, Security};
use std::cell::Cell;
use std::collections::BTreeMap;

const POPUP_ROW_HEIGHT: f32 = 39.0;
/// Keep six rows readable and the footer in place when a row opens.
const POPUP_LIST_HEIGHT: f32 = 6.0 * POPUP_ROW_HEIGHT;

/// The connection in use.
#[derive(Clone, Debug, PartialEq)]
enum Primary {
    /// Wi-Fi, on this network, with this signal (0 to 100).
    Wifi { ssid: String, strength: u8 },
    /// The wired connection, on this interface.
    Wired { interface: String },
}

/// The connection in use: the wired one when it is connected, as NetworkManager puts the
/// wired device's route first, else Wi-Fi.
fn primary() -> Option<Primary> {
    let net = network();
    if let Some(w) = net.wired().filter(|w| w.connected) {
        return Some(Primary::Wired {
            interface: w.interface,
        });
    }
    net.wifi().map(|ap| Primary::Wifi {
        ssid: ap.ssid,
        strength: ap.strength,
    })
}

fn primary_name(p: &Primary) -> String {
    match p {
        Primary::Wifi { ssid, .. } => ssid.clone(),
        Primary::Wired { interface } => format!("Wired connection ({interface})"),
    }
}

fn has_wifi() -> bool {
    network()
        .devices()
        .iter()
        .any(|d| d.kind == DeviceKind::Wifi)
}

/// 0 to 4 bars for a signal.
fn bars_of(strength: u8) -> u8 {
    match strength {
        80.. => 4,
        60.. => 3,
        40.. => 2,
        20.. => 1,
        _ => 0,
    }
}

fn secure(ap: &AccessPoint) -> bool {
    ap.security != Security::Open
}

/// The Network and Sharing Center, where the connections are edited.
fn open_editor() {
    crate::control_panel::open_page("network");
}

thread_local! {
    static ENTERPRISE_REQUEST: Cell<Option<Signal<Option<String>>>> = const { Cell::new(None) };
}

/// Pass the SSID to the page whether its window is already open or still needs to mount.
fn enterprise_request() -> Signal<Option<String>> {
    ENTERPRISE_REQUEST.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (request, _) = create_root(|| signal(None));
            cell.set(Some(request));
            request
        })
    })
}

fn open_enterprise(ssid: String) {
    enterprise_request().set(Some(ssid));
    open_editor();
    super::close(Panel::Network);
}

fn status_ink(tone: StatusTone, on_bar: bool) -> Color {
    if on_bar { tone.ink() } else { tone.panel_ink() }
}

#[derive(Clone, Copy)]
enum SignalLocation {
    Tray,
    Summary,
    Row,
}

fn wifi_bars(strength: impl Fn() -> u8 + 'static, location: SignalLocation) -> Div {
    let on_bar = matches!(location, SignalLocation::Tray);
    let bars = memo(move || bars_of(strength()));
    let ink = move || match bars.get() {
        4 => status_ink(StatusTone::Good, on_bar),
        3 => status_ink(StatusTone::Info, on_bar),
        2 => status_ink(StatusTone::Degraded, on_bar),
        1 if on_bar || dark_look() => rgb(0xff9a52),
        1 => rgb(0xc14a17),
        _ => status_ink(StatusTone::Neutral, on_bar),
    };
    // Rounding percentage offsets separately gives the last gap an extra pixel.
    let (width, gap, heights): (f32, f32, [f32; 4]) = match location {
        SignalLocation::Summary => (5.0, 2.0, [6.0, 12.0, 18.0, 24.0]),
        _ => (3.0, 1.0, [4.0, 7.0, 10.0, 13.0]),
    };
    let mut icon = div().flex().flex_row().items_end().gap(gap).h(heights[3]);
    for (index, height) in heights.into_iter().enumerate() {
        let lit = move || index < usize::from(bars.get());
        icon = icon.child(
            div()
                .flex_none()
                .w(width)
                .h(height)
                .rounded(0.55_f32)
                .dyn_style(move |s| {
                    if lit() {
                        s
                    } else {
                        s.bg(status_ink(StatusTone::Neutral, on_bar).with_alpha(0.32))
                    }
                })
                .fill(move || lit().then(|| indicator_fill(ink()))),
        );
    }
    div().flex().items_center().justify_center().child(icon)
}

fn wired_icon(connected: impl Fn() -> bool + 'static, on_bar: bool) -> Svg {
    svg()
        .view_box(0.0, 0.0, 18.0, 18.0)
        .w_full()
        .h_full()
        .dyn_style(move |s| {
            let ink = if connected() {
                status_ink(StatusTone::Good, on_bar)
            } else {
                status_ink(StatusTone::Neutral, on_bar).with_alpha(0.55)
            };
            s.text_color(ink)
        })
        .child(
            svg::rounded_rect(3.5, 2.5, 12.0, 9.0, 1.0)
                .fill_current()
                .fill_opacity(0.35_f32)
                .stroke(SvgPaint::CurrentColor)
                .stroke_width(1.6_f32),
        )
        .child(
            svg::path("M9.5 11.5 V14 M6 15 H13 M3 15.5 H1.5")
                .fill_none()
                .stroke(SvgPaint::CurrentColor)
                .stroke_width(1.6_f32)
                .line_cap(LineCap::Round),
        )
}

fn connection_icon(current: Memo<Option<Primary>>, on_bar: bool) -> Div {
    let wifi = memo(move || {
        current.with(|current| match current {
            Some(Primary::Wifi { .. }) => true,
            Some(Primary::Wired { .. }) => false,
            None => has_wifi(),
        })
    });
    div().relative().flex_none().child(dyn_view(move || {
        if wifi.get() {
            wifi_bars(
                move || {
                    current.with(|current| match current {
                        Some(Primary::Wifi { strength, .. }) => *strength,
                        _ => 0,
                    })
                },
                if on_bar {
                    SignalLocation::Tray
                } else {
                    SignalLocation::Summary
                },
            )
            .w_full()
            .h_full()
            .into_view()
        } else {
            wired_icon(move || current.with(Option::is_some), on_bar).into_view()
        }
    }))
}

/// The mark on the icon: "error" with no connection, "warning" without the Internet, "" else.
fn badge_name() -> &'static str {
    if primary().is_none() {
        return "error";
    }
    match network().connectivity() {
        Connectivity::Full | Connectivity::Unknown => "",
        _ => "warning",
    }
}

fn compact_network(
    primary: Option<Primary>,
    connectivity: Connectivity,
) -> (String, super::StatusTone) {
    use super::StatusTone::{Bad, Degraded, Good};
    let degraded = !matches!(connectivity, Connectivity::Full | Connectivity::Unknown);
    match primary {
        None => ("Offline".into(), Bad),
        Some(Primary::Wifi { strength, .. }) => {
            let tone = if degraded || bars_of(strength) < 2 {
                Degraded
            } else {
                Good
            };
            let access = if degraded { " (limited)" } else { "" };
            (format!("Wi-Fi: {strength}%{access}"), tone)
        }
        Some(Primary::Wired { .. }) if degraded => ("Wired: limited".into(), Degraded),
        Some(Primary::Wired { .. }) => ("Wired".into(), Good),
    }
}

/// The network icon of the notification area: a screen for a wired connection, bars for a
/// wireless one, a yellow mark when the connection has no Internet and a red one when there
/// is none. A click opens the network panel, a right click its menu.
pub fn icon(output_name: &str) -> Div {
    let name = output_name.to_owned();
    let anchor = node_ref();
    let menu = signal(false);
    let active = {
        let name = name.clone();
        move || is_open(&name, Panel::Network)
    };
    let opener = name.clone();
    let lines_name = name.clone();
    let cell = bar_cell(icon_width, 2.0, active)
        .node_ref(anchor)
        .child(dyn_view(|| {
            if bar_is_i3() {
                compact_status(|| compact_network(primary(), network().connectivity()))
            } else {
                connection_icon(memo(primary), true)
                    .dyn_style(|s| s.size(bar_theme().tray_icon_size + 2.0))
                    .child(badge(
                        || asset(&format!("network-badge-{}.svg", badge_name())),
                        || !badge_name().is_empty(),
                    ))
            }
        }))
        .on_click(move |_| super::toggle(&opener, Panel::Network))
        .on_aux_click(move |e| {
            if e.button == Some(PointerButton::Secondary) {
                menu.set(!menu.get_untracked());
            }
        })
        .child(popup_menu(
            move || menu.get(),
            move || menu.set(false),
            bar_menu_options(anchor),
            move || {
                let name = lines_name.clone();
                let on = network().wifi_enabled();
                vec![
                    MenuLine::item("Open the network panel", move || {
                        super::open(&name, Panel::Network);
                    }),
                    MenuLine::item("Wi-Fi", move || {
                        let _ = network().set_wifi_enabled(!on);
                    })
                    .checked(on)
                    .enabled(has_wifi()),
                    MenuLine::separator(),
                    MenuLine::item("Network connections", open_editor),
                ]
            },
        ))
        .child(panel_popup(&name, Panel::Network, Align::Center, panel));
    super::cell_tooltip(cell, || match primary() {
        Some(p) => {
            let access = if network().connectivity() == Connectivity::Full {
                "Internet access"
            } else {
                "No Internet access"
            };
            format!("{}\n{access}", primary_name(&p))
        }
        None => "Not connected".into(),
    })
}

/// The selected network and its draft belong to the view, not to NetworkManager.
#[derive(Clone, Copy)]
struct WifiSelection {
    owner: Owner,
    ssid: Signal<Option<String>>,
    key: Signal<String>,
    busy: Signal<bool>,
    error: Signal<String>,
}

impl WifiSelection {
    fn toggle(self, ssid: &str) {
        let selected = self
            .ssid
            .with_untracked(|current| current.as_deref() == Some(ssid));
        self.select((!selected).then(|| ssid.to_owned()));
    }

    fn select(self, ssid: Option<String>) {
        self.key.set(String::new());
        self.error.set(String::new());
        self.ssid.set(ssid);
    }

    fn act(self, ap: AccessPoint) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set(String::new());
        self.owner.with(|| {
            if ap.active {
                network().disconnect().then(move |done| {
                    self.finish(&ap, done.map_err(NetError::from));
                });
            } else {
                let key = asks_key(&ap).then(|| self.key.get_untracked());
                network()
                    .connect(&ap, key.filter(|key| !key.is_empty()))
                    .then(move |done| {
                        self.finish(&ap, done);
                    });
            }
        });
    }

    fn finish(self, ap: &AccessPoint, done: Result<(), NetError>) {
        if !self.busy.is_alive() {
            return;
        }
        self.busy.set(false);
        if self
            .ssid
            .with_untracked(|ssid| ssid.as_deref() != Some(&ap.ssid))
        {
            return;
        }
        match done {
            Ok(()) => self.key.set(String::new()),
            Err(NetError::NeedsSecret) if ap.known => self
                .error
                .set("Update the security key in Saved connections.".into()),
            Err(NetError::NeedsSecret) => self.error.set("Type the network security key.".into()),
            Err(e) => self.error.set(e.to_string()),
        }
    }
}

fn asks_key(ap: &AccessPoint) -> bool {
    secure(ap) && ap.security != Security::Enterprise && !ap.known && !ap.active
}

fn needs_enterprise_form(ap: &AccessPoint) -> bool {
    ap.security == Security::Enterprise && !ap.known && !ap.active
}

fn rate_values() -> Signal<Option<(String, String)>> {
    use std::collections::BTreeMap;
    use std::time::Instant;
    type Counters = BTreeMap<String, (u64, u64)>;
    fn sample() -> (Instant, Counters) {
        let mut counters = Counters::new();
        for entry in std::fs::read_dir("/sys/class/net")
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            if !path.join("device").exists() {
                continue;
            }
            let read = |field: &str| {
                std::fs::read_to_string(path.join("statistics").join(field))
                    .ok()?
                    .trim()
                    .parse::<u64>()
                    .ok()
            };
            if let (Some(rx), Some(tx)) = (read("rx_bytes"), read("tx_bytes")) {
                counters.insert(entry.file_name().to_string_lossy().into_owned(), (rx, tx));
            }
        }
        (Instant::now(), counters)
    }
    fn speed(bytes: u64, seconds: f64) -> String {
        let rate = bytes as f64 / seconds.max(0.001) / 1024.0;
        if rate >= 1024.0 {
            format!("{:.1} MiB/s", rate / 1024.0)
        } else {
            format!("{rate:.0} KiB/s")
        }
    }
    let values = signal(None);
    let previous = std::rc::Rc::new(std::cell::RefCell::new(None::<(Instant, Counters)>));
    let busy = signal(false);
    let update = move || {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let previous = previous.clone();
        crate::background::off_thread(sample, move |(now, current)| {
            if !values.is_alive() {
                return;
            }
            if let Some((then, old)) = previous.borrow().as_ref() {
                let elapsed = now.duration_since(*then).as_secs_f64();
                let mut down = 0;
                let mut up = 0;
                for (name, (rx, tx)) in &current {
                    if let Some((a, b)) = old.get(name) {
                        down += rx.saturating_sub(*a);
                        up += tx.saturating_sub(*b);
                    }
                }
                values.set_if_changed(Some((speed(down, elapsed), speed(up, elapsed))));
            }
            *previous.borrow_mut() = Some((now, current));
            busy.set(false);
        });
    };
    update();
    super::every(std::time::Duration::from_secs(1), update);
    values
}

pub(crate) fn rate_label() -> Memo<String> {
    let values = rate_values();
    memo(move || {
        values.with(|values| {
            values
                .as_ref()
                .map_or_else(String::new, |(down, up)| format!("↓ {down}     ↑ {up}"))
        })
    })
}

fn rates() -> Div {
    let values = rate_values();
    let rate = move |upload: bool, arrow, tone: StatusTone| {
        div()
            .flex()
            .flex_row()
            .gap(4.0_f32)
            .child(text(arrow).dyn_style(move |s| s.text_color(tone.panel_ink())))
            .child(text(move || {
                values.with(|values| {
                    values.as_ref().map_or_else(String::new, |(down, up)| {
                        if upload { up.clone() } else { down.clone() }
                    })
                })
            }))
    };
    div().h(18.0).child(
        div()
            .flex()
            .flex_row()
            .gap(16.0_f32)
            .text_size(13.0_f32)
            .dyn_style(move |s| {
                let s = s.text_color(scheme().text_muted);
                if values.with(Option::is_some) {
                    s
                } else {
                    s.hidden()
                }
            })
            .child(rate(false, "↓", StatusTone::Info))
            .child(rate(true, "↑", StatusTone::Good)),
    )
}

fn connection_summary() -> Div {
    let current = memo(primary);
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(12.0_f32)
        .child(connection_icon(current, false).size(30.0))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .flex()
                .flex_col()
                .gap(3.0_f32)
                .child(one_line(
                    text(move || {
                        current.with(|current| match current {
                            Some(Primary::Wifi { ssid, .. }) => ssid.clone(),
                            Some(Primary::Wired { .. }) => "Wired connection".into(),
                            None => "Not connected".into(),
                        })
                    })
                    .text_size(14.0_f32)
                    .font_weight(FontWeight::SEMIBOLD),
                ))
                .child(
                    one_line(
                        text(move || {
                            let access = match network().connectivity() {
                                Connectivity::Full => "Internet access",
                                Connectivity::Portal => "Sign-in required",
                                Connectivity::Unknown => "Connected",
                                _ => "No Internet access",
                            };
                            current.with(|current| match current {
                                Some(Primary::Wired { interface }) => {
                                    format!("{access} · {interface}")
                                }
                                Some(Primary::Wifi { .. }) => format!("{access} · Wi-Fi"),
                                None => String::new(),
                            })
                        })
                        .text_size(13.0_f32)
                        .dyn_style(|s| {
                            let tone = match network().connectivity() {
                                Connectivity::Full => StatusTone::Good,
                                Connectivity::Unknown => StatusTone::Neutral,
                                _ => StatusTone::Degraded,
                            };
                            s.text_color(tone.panel_ink())
                        }),
                    )
                    .dyn_style(move |s| {
                        if current.with(Option::is_some) {
                            s
                        } else {
                            s.hidden()
                        }
                    }),
                ),
        )
}

fn settings_link() -> Div {
    let ui = Interaction::new();
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .h(44.0)
        .px(16.0_f32)
        .focusable()
        .access(|a| a.role(Role::Link).label("Network settings"))
        .cursor(CursorIcon::Pointer)
        .interaction(ui)
        .dyn_style(move |s| {
            let c = scheme();
            let fill = if ui.hovered() || ui.focus_visible() {
                c.hover
            } else if dark_look() {
                FOOTER_DARK
            } else {
                FOOTER_LIGHT
            };
            s.rounded_b(corner((popup_radius() - 1.0).max(0.0)))
                .bg(fill)
                .text_color(c.link)
        })
        .on_click(|_| {
            open_editor();
            super::close(Panel::Network);
        })
        .child(text("Network settings").text_size(13.0_f32))
        .child(
            svg().view_box(0.0, 0.0, 10.0, 10.0).size(10.0).child(
                svg::polyline([(3.0, 1.0), (7.0, 5.0), (3.0, 9.0)])
                    .fill_none()
                    .stroke(SvgPaint::CurrentColor)
                    .line_cap(LineCap::Round)
                    .line_join(LineJoin::Round),
            ),
        )
}

fn panel() -> Div {
    tray_frame()
        .w(316.0)
        .child(
            div()
                .flex()
                .flex_col()
                .px(7.0_f32)
                .pt(16.0_f32)
                .pb(12.0_f32)
                .gap(16.0_f32)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .mx(9.0)
                        .gap(16.0_f32)
                        .child(
                            text("Network")
                                .font_family(heading_font())
                                .text_size(20.0_f32)
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(connection_summary())
                        .child(show(
                            || {
                                crate::settings::settings().with(|s| s.network_rates)
                                    && primary().is_some()
                            },
                            rates,
                        )),
                )
                .child(wifi_list(true)),
        )
        .child(settings_link())
}

fn wifi_action(width: f32, blocked: Signal<bool>, action: impl Fn() + 'static) -> Div {
    let ui = Interaction::new();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(width)
        .h(28.0)
        .focusable()
        .cursor(CursorIcon::Pointer)
        .disabled(move || blocked.get())
        .interaction(ui)
        .on_click(move |_| action())
        .dyn_style(move |s| {
            let c = scheme();
            s.rounded(field_radius())
                .text_color(if blocked.get() { c.text_muted } else { c.text })
                .bg(if ui.hovered() || ui.focus_visible() {
                    c.hover
                } else {
                    Color::TRANSPARENT
                })
        })
}

fn refresh_icon() -> Svg {
    svg().view_box(0.0, 0.0, 16.0, 16.0).size(16.0).child(
        svg::path("M13.5 2.5 V6.5 H9.5 M13.5 6.5 A5.75 5.75 0 1 0 13 11.1")
            .fill_none()
            .stroke(SvgPaint::CurrentColor)
            .stroke_width(1.3_f32)
            .line_join(LineJoin::Round)
            .line_cap(LineCap::Round),
    )
}

fn wifi_switch(on: Memo<bool>, busy: Signal<bool>) -> Div {
    div()
        .flex()
        .items_center()
        .w(32.0)
        .h(17.0)
        .px(3.0_f32)
        .rounded(9.0_f32)
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.bg(if on.get() {
                c.field_focus
            } else {
                c.field_border
            });
            let s = if on.get() {
                s.justify_end()
            } else {
                s.justify_start()
            };
            if busy.get() { s.opacity(0.55_f32) } else { s }
        })
        .child(div().size(11.0).rounded(6.0_f32).bg(Color::WHITE))
}

/// Nearby networks use the page's scroll area in Control Panel and a fixed one in the popup.
pub(crate) fn wifi_list(in_popup: bool) -> Div {
    let owner = Owner::current().expect("the Wi-Fi view has an owner");
    let state = WifiSelection {
        owner,
        ssid: signal(None),
        key: signal(String::new()),
        busy: signal(false),
        error: signal(String::new()),
    };
    if !in_popup {
        let request = enterprise_request();
        effect(move || {
            if let Some(ssid) = request.get() {
                state.select(Some(ssid));
                request.set(None);
            }
        });
    }
    let adapter = memo(has_wifi);
    let available = memo(|| network().available());
    let wifi_on = memo(|| network().wifi_enabled());
    let ready = memo(move || available.get() && adapter.get() && wifi_on.get());
    let scanning = signal(false);
    let scan_error = signal(String::new());
    let scan = move || {
        if !untrack(|| ready.get()) || scanning.get_untracked() {
            return;
        }
        scanning.set(true);
        scan_error.set(String::new());
        // A radio update can rerun the effect while NetworkManager answers the scan.
        owner.with(|| {
            network().scan().then(move |done| {
                if scanning.is_alive() {
                    scanning.set(false);
                    if let Err(e) = done {
                        scan_error.set(format!("Cannot refresh Wi-Fi networks: {e}"));
                    }
                }
            });
        });
    };
    effect(move || {
        if ready.get() {
            scan();
        }
    });
    let toggling = signal(false);
    let radio_error = signal(String::new());
    let toggle = move || {
        if toggling.get_untracked() {
            return;
        }
        toggling.set(true);
        radio_error.set(String::new());
        network()
            .set_wifi_enabled(!untrack(|| wifi_on.get()))
            .then(move |done| {
                if toggling.is_alive() {
                    toggling.set(false);
                    if let Err(e) = done {
                        radio_error.set(format!("Cannot change Wi-Fi: {e}"));
                    }
                }
            });
    };
    let refresh_label = move || {
        if scanning.get() {
            "Refreshing Wi-Fi networks…"
        } else {
            "Refresh Wi-Fi networks"
        }
    };
    let refresh = if in_popup {
        shell_tooltip(
            wifi_action(28.0, scanning, scan)
                .access(move |a| a.role(Role::Button).label(refresh_label()))
                .child(refresh_icon()),
            untrack(|| away_from_bar(Align::Center)),
            move || refresh_label().into(),
        )
    } else {
        panel_link(
            move || {
                if scanning.get() {
                    "Refreshing…"
                } else {
                    "Refresh"
                }
            },
            true,
            scan,
        )
        .focusable()
        .access(|a| a.role(Role::Button))
        .disabled(move || scanning.get())
    };
    let power = if in_popup {
        wifi_action(34.0, toggling, toggle)
            .access(move |a| a.role(Role::Switch).label("Wi-Fi").checked(wifi_on.get()))
            .child(wifi_switch(wifi_on, toggling))
    } else {
        panel_link(
            move || if wifi_on.get() { "Turn off" } else { "Turn on" },
            true,
            toggle,
        )
        .focusable()
        .access(|a| a.role(Role::Button))
        .disabled(move || toggling.get())
    };
    let controls = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(12.0_f32)
        .px(if in_popup { 9.0_f32 } else { 0.0 })
        .child(section_title(if in_popup {
            "Wi-Fi"
        } else {
            "Nearby Wi-Fi networks"
        }))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(if in_popup { 8.0_f32 } else { 12.0 })
                .child(refresh.dyn_style(move |s| if ready.get() { s } else { s.hidden() }))
                .child(power.dyn_style(move |s| {
                    if available.get() && adapter.get() {
                        s
                    } else {
                        s.hidden()
                    }
                })),
        );
    let nearby = memo(|| {
        let mut points = network().access_points();
        if let Some(active) = network().wifi()
            && !points.iter().any(|ap| ap.ssid == active.ssid)
        {
            points.insert(0, active);
        }
        let order = points.iter().map(|ap| ap.ssid.clone()).collect::<Vec<_>>();
        let points = points
            .into_iter()
            .map(|ap| (ap.ssid.clone(), ap))
            .collect::<BTreeMap<_, _>>();
        (order, points)
    });
    let rows = memo(move || {
        let mut rows = nearby.with(|(order, _)| order.clone());
        // Keep the selected row mounted if a scan temporarily misses its access point.
        if let Some(selected) = state.ssid.get()
            && !rows.contains(&selected)
        {
            rows.push(selected);
        }
        rows
    });
    let list = div()
        .flex()
        .flex_col()
        .gap(if in_popup { 0.0_f32 } else { 1.0 })
        .child(for_each(
            move || rows.get(),
            String::clone,
            move |ssid| {
                let lookup = ssid.clone();
                let found = memo(move || nearby.with(|(_, points)| points.get(&lookup).cloned()));
                network_row(state, found, ssid, in_popup)
            },
        ));
    let list = if in_popup {
        themed_scroll(list).dyn_style(move |s| {
            // Leave room for credentials when the user expands a network.
            let height = if state.ssid.with(Option::is_some) {
                POPUP_LIST_HEIGHT
            } else {
                (rows.with(Vec::len) as f32 * POPUP_ROW_HEIGHT).min(POPUP_LIST_HEIGHT)
            };
            s.h(height)
        })
    } else {
        list
    };
    let status = move || {
        if !available.get() {
            "NetworkManager is not running."
        } else if !adapter.get() {
            "No Wi-Fi adapter."
        } else if !wifi_on.get() {
            "Wi-Fi is turned off."
        } else if rows.with(Vec::is_empty) && scan_error.with(String::is_empty) {
            if scanning.get() {
                "Looking for Wi-Fi networks…"
            } else {
                "No Wi-Fi networks in range."
            }
        } else {
            ""
        }
    };
    div()
        .flex()
        .flex_col()
        .gap(if in_popup { 4.0_f32 } else { 8.0 })
        .child(controls)
        .child(show(
            move || !status().is_empty(),
            move || {
                small_text(status, || scheme().text_muted).px(if in_popup { 9.0_f32 } else { 0.0 })
            },
        ))
        .child(show(
            move || !radio_error.with(String::is_empty),
            move || {
                small_text(move || radio_error.get(), || ERROR_RED).px(if in_popup {
                    9.0_f32
                } else {
                    0.0
                })
            },
        ))
        .child(show(
            move || ready.get() && !scan_error.with(String::is_empty),
            move || {
                small_text(move || scan_error.get(), || ERROR_RED).px(if in_popup {
                    9.0_f32
                } else {
                    0.0
                })
            },
        ))
        .child(list.dyn_style(move |s| {
            if ready.get() && !rows.with(Vec::is_empty) {
                s
            } else {
                s.hidden()
            }
        }))
}

fn network_row(
    state: WifiSelection,
    found: Memo<Option<AccessPoint>>,
    ssid: String,
    in_popup: bool,
) -> Div {
    let ui = Interaction::new();
    let unfolded = memo({
        let ssid = ssid.clone();
        move || {
            state
                .ssid
                .with(|selected| selected.as_deref() == Some(&ssid))
        }
    });
    let active = memo(move || found.with(|ap| ap.as_ref().is_some_and(|ap| ap.active)));
    let available = memo(move || found.with(Option::is_some));
    let head = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(if in_popup { 8.0_f32 } else { 6.0 })
        .h(if in_popup {
            POPUP_ROW_HEIGHT - 2.0
        } else {
            30.0
        })
        .px(if in_popup { 9.0_f32 } else { 8.0 })
        .focusable()
        .access({
            let ssid = ssid.clone();
            move |a| {
                let label = found.with(|ap| match ap {
                    Some(ap) => format!(
                        "{ssid}, {}, {} percent signal{}",
                        security_label(ap.security),
                        ap.strength,
                        if ap.active { ", connected" } else { "" },
                    ),
                    None => format!("{ssid}, out of range"),
                });
                a.role(Role::Button).expanded(unfolded.get()).label(label)
            }
        })
        .interaction(ui)
        .disabled(move || state.busy.get())
        .on_click({
            let ssid = ssid.clone();
            move |_| {
                if in_popup
                    && untrack(|| found.with(|ap| ap.as_ref().is_some_and(needs_enterprise_form)))
                {
                    open_enterprise(ssid.clone());
                } else {
                    state.toggle(&ssid);
                }
            }
        })
        .child(
            one_line(text(ssid.clone()).dyn_style(move |s| {
                let s = s
                    .font_family(font())
                    .text_size(if in_popup { 13.0 } else { theme().font_size })
                    .text_color(scheme().text);
                if active.get() {
                    s.font_weight(if in_popup {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::BOLD
                    })
                } else {
                    s
                }
            }))
            .flex_1(),
        )
        .child(show(
            move || active.get() || !available.get(),
            move || {
                text(move || {
                    if active.get() {
                        "Connected"
                    } else {
                        "Out of range"
                    }
                })
                .flex_none()
                .dyn_style(move |s| {
                    let c = scheme();
                    let s = s.font_family(font()).text_size(if in_popup {
                        12.0
                    } else {
                        theme().font_size_small
                    });
                    if active.get() && in_popup {
                        s.text_color(c.link).font_weight(FontWeight::SEMIBOLD)
                    } else {
                        s.text_color(c.text_muted)
                    }
                })
            },
        ))
        .child(glyph::lock(10.0).dyn_style(move |s| {
            let s = s.text_color(scheme().text_muted);
            if found.with(|ap| ap.as_ref().is_some_and(secure)) {
                s
            } else {
                s.hidden()
            }
        }))
        .child(
            wifi_bars(
                move || found.with(|ap| ap.as_ref().map_or(0, |ap| ap.strength)),
                SignalLocation::Row,
            )
            .flex_none()
            .size(if in_popup { 18.0 } else { 16.0 })
            .dyn_style(move |s| if available.get() { s } else { s.hidden() }),
        );
    div()
        .flex()
        .flex_col()
        .dyn_style(move |s| {
            let s = lit_row_style(s, unfolded.get() || (in_popup && active.get()), ui);
            if ui.focus_visible() {
                s.border_color(scheme().selection_border)
            } else {
                s
            }
        })
        .child(head)
        .child(show(
            move || unfolded.get(),
            move || network_details(state, found, ssid.clone(), in_popup),
        ))
}

fn security_label(security: Security) -> &'static str {
    match security {
        Security::Open => "Open network",
        Security::Wep => "WEP",
        Security::Wpa => "WPA/WPA2 Personal",
        Security::Wpa3 => "WPA3 Personal",
        Security::Enterprise => "Enterprise (802.1X)",
    }
}

fn network_details(
    state: WifiSelection,
    found: Memo<Option<AccessPoint>>,
    ssid: String,
    in_popup: bool,
) -> Div {
    let needs_key = signal(false);
    let enterprise = signal(false);
    effect(move || {
        if let Some(ap) = found.get() {
            needs_key.set_if_changed(asks_key(&ap));
            // NetworkManager can advertise the temporary profile before activation ends.
            if needs_enterprise_form(&ap) {
                enterprise.set_if_changed(true);
            }
        }
    });
    let what = small_text(
        move || found.with(|ap| ap.as_ref().map_or("", |ap| security_label(ap.security))),
        || scheme().text_muted,
    );
    let reveal = signal(false);
    let focused = signal(false);
    let submit = move || {
        if let Some(ap) = untrack(|| found.get())
            && !needs_enterprise_form(&ap)
        {
            state.act(ap);
        }
    };
    let key_field = div()
        .flex()
        .flex_row()
        .items_center()
        .h(24.0)
        .px(4.0_f32)
        .border(1.0_f32)
        .dyn_style(move |s| {
            let c = scheme();
            let s = s
                .rounded(field_radius())
                .bg(c.field)
                .border_color(if focused.get() {
                    c.selection_border
                } else {
                    c.field_border
                })
                .font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text);
            if needs_key.get() && !enterprise.get() {
                s
            } else {
                s.hidden()
            }
        })
        .child(div().flex_1().min_w(0.0).child(dyn_view(move || {
            // AntiWebUI sets the input purpose at construction. Only the eye rebuilds it.
            text_input()
                .w_full()
                .h(20.0)
                .value(state.key)
                .placeholder("Security key")
                .purpose(if reveal.get() {
                    ImePurpose::Normal
                } else {
                    ImePurpose::Password
                })
                .on_focus_change(move |on| focused.set(on))
                .on_submit(move |_| submit())
                .disabled(move || state.busy.get())
        })))
        .child(reveal_key(reveal).disabled(move || state.busy.get()));
    let button = div()
        .flex()
        .flex_row()
        .justify_end()
        .child(
            cp_button(
                move || {
                    let active = found.with(|ap| ap.as_ref().is_some_and(|ap| ap.active));
                    match (active, state.busy.get()) {
                        (true, true) => "Disconnecting…",
                        (true, false) => "Disconnect",
                        (false, true) => "Connecting…",
                        (false, false) => "Connect",
                    }
                },
                submit,
            )
            .disabled(move || state.busy.get()),
        )
        .dyn_style(move |s| {
            if !enterprise.get() && found.with(Option::is_some) {
                s
            } else {
                s.hidden()
            }
        });
    div()
        .flex()
        .flex_col()
        .gap(6.0_f32)
        .px(8.0_f32)
        .pb(8.0_f32)
        .child(what)
        .child(key_field)
        .child(show(
            move || !state.error.with(String::is_empty),
            move || small_text(move || state.error.get(), || ERROR_RED),
        ))
        .child(show(
            move || enterprise.get(),
            move || {
                if in_popup {
                    let ssid = ssid.clone();
                    return cp_button("Open Network Connections", move || {
                        open_enterprise(ssid.clone())
                    });
                }
                let top = node_ref();
                request_frame(move |_| top.scroll_into_view());
                div().flex().flex_col().child(div().node_ref(top)).child(
                    crate::control_panel::pages_b::enterprise_network_form(
                        ssid.clone(),
                        move || state.select(None),
                    ),
                )
            },
        ))
        .child(button)
}

pub(crate) fn reveal_key(reveal: Signal<bool>) -> Div {
    let label = move || {
        if reveal.get() {
            "Hide secret"
        } else {
            "Show secret"
        }
    };
    let ui = Interaction::new();
    shell_tooltip(
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(22.0)
            .focusable()
            .interaction(ui)
            .access(move |a| a.role(Role::Button).label(label()))
            .on_click(move |_| reveal.set(!reveal.get_untracked()))
            .dyn_style(move |s| {
                s.rounded(field_radius()).text_color(scheme().text).bg(
                    if ui.hovered() || ui.focus_visible() {
                        scheme().selection_border.with_alpha(0.25)
                    } else {
                        Color::TRANSPARENT
                    },
                )
            })
            .child(
                svg()
                    .view_box(0.0, 0.0, 16.0, 16.0)
                    .size(14.0)
                    .pointer_events_none()
                    .child(
                        svg::path("M1 8 Q8 -1 15 8 Q8 17 1 8 Z")
                            .fill_none()
                            .stroke(SvgPaint::CurrentColor),
                    )
                    .child(svg::circle(8.0, 8.0, 2.0).fill_current())
                    .child(show(
                        move || reveal.get(),
                        || svg::line(2.0, 14.0, 14.0, 2.0).stroke(SvgPaint::CurrentColor),
                    )),
            ),
        untrack(|| away_from_bar(Align::Center)),
        move || label().into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::StatusTone;

    #[test]
    fn compact_network_distinguishes_signal_strength_from_limited_access() {
        let wifi = |strength| {
            Some(Primary::Wifi {
                ssid: "Office".into(),
                strength,
            })
        };
        assert_eq!(
            compact_network(wifi(85), Connectivity::Full),
            ("Wi-Fi: 85%".into(), StatusTone::Good)
        );
        assert_eq!(
            compact_network(wifi(39), Connectivity::Full),
            ("Wi-Fi: 39%".into(), StatusTone::Degraded)
        );
        assert_eq!(
            compact_network(wifi(85), Connectivity::Limited),
            ("Wi-Fi: 85% (limited)".into(), StatusTone::Degraded)
        );
        assert_eq!(
            compact_network(None, Connectivity::Unknown),
            ("Offline".into(), StatusTone::Bad)
        );
    }
}
