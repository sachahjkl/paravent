//! The network (QML `Network`, `NetworkIcon`, `NetworkPopup`), from NetworkManager: the icon of
//! the notification area, and the network panel it opens, as Windows 7 shows it: the connection
//! in use and its access at the top, then the wireless networks in reach with their bars. A
//! click on a network unfolds it with its Connect button, and a field for the key of a new
//! secured network. The link at the bottom opens the Network and Sharing Center of the Control
//! Panel.

use super::{
    ERROR_RED, Panel, badge, bar_cell, bar_picture, body_text, compact_status, divider, footer,
    icon_width, is_open, lit_row_style, one_line, panel_link, panel_popup, small_text,
};
use crate::paths::asset;
use crate::theme::{Align, away_from_bar, bar_is_i3, field_radius, scheme, theme};
use crate::ui::glyph;
use crate::ui::{
    MenuLine, bar_menu_options, cp_button, font, ink_asset, popup_frame, popup_menu, section_title,
    shell_tooltip, themed_scroll,
};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use anti_webui::shell::{AccessPoint, DeviceKind, NetError, Security};
use std::cell::Cell;
use std::collections::BTreeMap;

/// Keep the popup's footer in place when a row opens.
const POPUP_LIST_HEIGHT: f32 = 220.0;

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

/// The picture of the connection in use: bars for Wi-Fi, a screen for the wire.
fn glyph(has_wifi: bool) -> String {
    match primary() {
        Some(Primary::Wifi { strength, .. }) => format!("network-wifi-{}", bars_of(strength)),
        Some(Primary::Wired { .. }) => "network-wired".into(),
        None if !has_wifi => "network-wired".into(),
        None => "network-wifi-0".into(),
    }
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
                bar_picture(|| asset(&format!("{}.svg", glyph(has_wifi()))), 2.0).child(badge(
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

pub(crate) fn rate_label() -> Signal<String> {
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
    let label = signal(String::new());
    let previous = std::rc::Rc::new(std::cell::RefCell::new(None::<(Instant, Counters)>));
    let busy = signal(false);
    let update = move || {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let previous = previous.clone();
        crate::background::off_thread(sample, move |(now, current)| {
            if !label.is_alive() {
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
                label.set_if_changed(format!(
                    "↓ {}     ↑ {}",
                    speed(down, elapsed),
                    speed(up, elapsed)
                ));
            }
            *previous.borrow_mut() = Some((now, current));
            busy.set(false);
        });
    };
    update();
    super::every(std::time::Duration::from_secs(1), update);
    label
}

fn rates() -> Div {
    let label = rate_label();
    div().child(small_text(move || label.get(), || scheme().text))
}

/// The network panel.
fn panel() -> Div {
    let current = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(10.0_f32)
        .child(
            img(move || {
                let picture = match primary() {
                    Some(Primary::Wifi { strength, .. }) => {
                        format!("network-wifi-{}.svg", bars_of(strength))
                    }
                    _ => "network-wired.svg".into(),
                };
                ink_asset(&picture)
            })
            .size(28.0)
            .object_fit(ObjectFit::Contain),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    one_line(
                        body_text(
                            || primary().map_or("Not connected".into(), |p| primary_name(&p)),
                            || scheme().text,
                        )
                        .font_weight(FontWeight::BOLD),
                    )
                    .w(210.0),
                )
                .child(small_text(
                    || match (primary(), network().connectivity()) {
                        (None, _) => "No connections are available",
                        (_, Connectivity::Full) => "Internet access",
                        (_, Connectivity::Portal) => "Sign-in required",
                        (_, Connectivity::Unknown) => "Connected",
                        _ => "No Internet access",
                    },
                    || scheme().text_muted,
                )),
        );
    popup_frame()
        .w(290.0)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(8.0_f32)
                .p(10.0_f32)
                .pb(14.0_f32)
                .child(section_title("Currently connected to:"))
                .child(current)
                .child(show(
                    || crate::settings::settings().with(|s| s.network_rates) && primary().is_some(),
                    rates,
                ))
                .child(divider())
                .child(wifi_list(true)),
        )
        .child(footer(
            28.0,
            true,
            panel_link("Open Network Connections", false, || {
                open_editor();
                super::close(Panel::Network);
            }),
        ))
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
    let controls = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(12.0_f32)
        .child(section_title(if in_popup {
            "Wi-Fi"
        } else {
            "Nearby Wi-Fi networks"
        }))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(12.0_f32)
                .child(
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
                    .dyn_style(move |s| if ready.get() { s } else { s.hidden() }),
                )
                .child(
                    panel_link(
                        move || if wifi_on.get() { "Turn off" } else { "Turn on" },
                        true,
                        move || {
                            toggling.set(true);
                            radio_error.set(String::new());
                            network().set_wifi_enabled(!untrack(|| wifi_on.get())).then(
                                move |done| {
                                    if toggling.is_alive() {
                                        toggling.set(false);
                                        if let Err(e) = done {
                                            radio_error.set(format!("Cannot change Wi-Fi: {e}"));
                                        }
                                    }
                                },
                            );
                        },
                    )
                    .focusable()
                    .access(|a| a.role(Role::Button))
                    .disabled(move || toggling.get())
                    .dyn_style(move |s| {
                        if available.get() && adapter.get() {
                            s
                        } else {
                            s.hidden()
                        }
                    }),
                ),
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
    let list = div().flex().flex_col().gap(1.0_f32).child(for_each(
        move || rows.get(),
        String::clone,
        move |ssid| {
            let lookup = ssid.clone();
            let found = memo(move || nearby.with(|(_, points)| points.get(&lookup).cloned()));
            network_row(state, found, ssid, in_popup)
        },
    ));
    let list = if in_popup {
        themed_scroll(list).h(POPUP_LIST_HEIGHT)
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
        .gap(8.0_f32)
        .child(controls)
        .child(show(
            move || !status().is_empty(),
            move || small_text(status, || scheme().text_muted),
        ))
        .child(show(
            move || !radio_error.with(String::is_empty),
            move || small_text(move || radio_error.get(), || ERROR_RED),
        ))
        .child(show(
            move || ready.get() && !scan_error.with(String::is_empty),
            move || small_text(move || scan_error.get(), || ERROR_RED),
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
        .gap(6.0_f32)
        .h(30.0)
        .px(8.0_f32)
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
            one_line(
                body_text(ssid.clone(), || scheme().text).dyn_style(move |s| {
                    if active.get() {
                        s.font_weight(FontWeight::BOLD)
                    } else {
                        s
                    }
                }),
            )
            .flex_1(),
        )
        .child(small_text(
            move || {
                if active.get() {
                    "Connected"
                } else if !available.get() {
                    "Out of range"
                } else {
                    ""
                }
            },
            || scheme().text_muted,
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
            img(move || {
                let strength = found.with(|ap| ap.as_ref().map_or(0, |ap| ap.strength));
                ink_asset(&format!("network-wifi-{}.svg", bars_of(strength)))
            })
            .size(16.0)
            .object_fit(ObjectFit::Contain)
            .dyn_style(move |s| if available.get() { s } else { s.hidden() }),
        );
    div()
        .flex()
        .flex_col()
        .dyn_style(move |s| {
            let s = lit_row_style(s, unfolded.get(), ui);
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
