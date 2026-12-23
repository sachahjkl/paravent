//! The tray and Control Panel share the adapter choice, operations and BlueZ agent.
//! Each view owns its discovery session and its expanded row.

mod devices;
mod exchange;
mod obex;
pub(crate) use exchange::send_file_menu;
mod prompt;

use super::{
    ERROR_RED, Panel, StatusTone, bar_cell, bar_picture, body_text, footer, icon_width, is_open,
    lit_row_style, one_line, panel_link, panel_popup, small_text, tray_frame,
};
use crate::paths::asset;
use crate::theme::{Align, scheme};
use crate::ui::{MenuLine, bar_menu_options, cp_button, popup_menu, section_title, themed_scroll};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use anti_webui::shell::{BluetoothAdapter, BluetoothAgent, BluetoothDevice};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy)]
struct State {
    selected: Signal<String>,
    working: Signal<HashMap<String, &'static str>>,
    error: Signal<String>,
    receiver: Signal<String>,
}

thread_local! {
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
}

fn state() -> State {
    STATE
        .with(Cell::get)
        .expect("Bluetooth installed before the taskbar")
}

pub fn install() {
    STATE.with(|slot| {
        slot.set(Some(State {
            selected: signal(String::new()),
            working: signal(HashMap::new()),
            error: signal(String::new()),
            receiver: signal(String::new()),
        }))
    });
    prompt::install();
    exchange::install();
}

pub(crate) fn cancel_prompt() {
    bluetooth().cancel_request();
    prompt::close();
}

fn adapter() -> Option<BluetoothAdapter> {
    let selected = state().selected.get();
    let mut adapters = bluetooth().adapters().into_iter();
    let first = adapters.next();
    adapters.find(|a| a.path() == selected).or(first)
}

fn powered() -> bool {
    adapter().is_some_and(|a| a.powered)
}

fn picture() -> std::path::PathBuf {
    asset(if powered() {
        "bluetooth.svg"
    } else {
        "bluetooth-off.svg"
    })
}

fn settings() {
    super::close(Panel::Bluetooth);
    crate::control_panel::open_page("bluetooth");
}

const PAIRING: &str = "Pairing…";

type Operation = Task<Result<(), ServiceError>>;

/// A popup can close before the operation finishes. Keep its reply under a separate owner.
fn work(path: &str, action: &'static str, start: impl FnOnce() -> Operation) {
    let state = state();
    let cancel = action == "Canceling…";
    if state
        .working
        .with_untracked(|w| w.get(path).is_some_and(|a| !cancel || *a != PAIRING))
    {
        return;
    }
    let path = path.to_owned();
    state.error.set(String::new());
    state.working.update(|w| {
        w.insert(path.clone(), action);
    });
    let (_, root) = create_root(|| {});
    root.with(|| {
        start().then(move |result| {
            if state
                .working
                .with_untracked(|w| w.get(&path) == Some(&action))
            {
                state.working.update(|w| {
                    w.remove(&path);
                });
                if let Err(e) = result {
                    state
                        .error
                        .set(format!("{}: {e}", action.trim_end_matches('…')));
                }
            }
            set_timeout(Duration::ZERO, move || root.dispose());
        });
    });
}

fn power() {
    if let Some(a) = untrack(adapter) {
        work(
            a.path(),
            if a.powered {
                "Turning off…"
            } else {
                "Turning on…"
            },
            || a.set_powered(!a.powered),
        );
    }
}

fn visibility() {
    if let Some(a) = untrack(adapter) {
        work(a.path(), "Changing visibility…", || {
            a.set_visible(!a.discoverable)
        });
    }
}

fn power_label() -> &'static str {
    if powered() { "Turn off" } else { "Turn on" }
}

fn visibility_label() -> &'static str {
    if adapter().is_some_and(|a| a.discoverable) {
        "Hide this computer"
    } else {
        "Show for 2 minutes"
    }
}

pub fn icon(output_name: &str) -> Div {
    let anchor = node_ref();
    let menu = signal(false);
    let name = output_name.to_owned();
    let active = memo(move || is_open(&name, Panel::Bluetooth));
    let opener = output_name.to_owned();
    let target = opener.clone();
    bar_cell(icon_width, 2.0, move || active.get())
        .node_ref(anchor)
        .dyn_style(move |s| {
            if bluetooth().available() || active.get() {
                s
            } else {
                s.hidden()
            }
        })
        .child(bar_picture(picture, 0.0))
        .on_click(move |_| super::toggle(&opener, Panel::Bluetooth))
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
                let name = target.clone();
                let mut lines = vec![
                    MenuLine::item("Bluetooth devices", move || {
                        super::open(&name, Panel::Bluetooth)
                    }),
                    MenuLine::separator(),
                ];
                if powered() {
                    let name = target.clone();
                    lines.push(MenuLine::item(visibility_label(), move || {
                        super::open(&name, Panel::Bluetooth);
                        visibility();
                    }));
                }
                let name = target.clone();
                lines.extend([
                    MenuLine::item(power_label(), move || {
                        super::open(&name, Panel::Bluetooth);
                        power();
                    }),
                    MenuLine::separator(),
                    MenuLine::item("Bluetooth settings", settings),
                ]);
                lines
            },
        ))
        .child(panel_popup(
            output_name,
            Panel::Bluetooth,
            Align::Center,
            panel,
        ))
}

fn panel() -> Div {
    tray_frame()
        .w(342.0)
        .child(content(false).p(12.0_f32))
        .child(footer(
            32.0,
            true,
            panel_link("Open Bluetooth settings", false, settings),
        ))
}

pub(crate) fn page() -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(16.0_f32)
        .child(crate::control_panel::heading("Bluetooth"))
        .child(exchange::controls())
        .child(content(true))
}

fn row() -> Div {
    div().flex().flex_row().items_center().gap(8.0_f32)
}

fn visible(when: impl Fn() -> bool + 'static) -> impl Fn(Style) -> Style {
    move |s| if when() { s } else { s.hidden() }
}

fn adapter_status() -> (String, StatusTone) {
    let Some(a) = adapter() else {
        let label = if bluetooth().running() {
            "No Bluetooth adapter found."
        } else {
            "Bluetooth service unavailable."
        };
        return (label.into(), StatusTone::Degraded);
    };
    if let Some(action) = state().working.with(|w| w.get(a.path()).copied()) {
        return (action.into(), StatusTone::Info);
    }
    if !a.powered {
        return ("Bluetooth is off".into(), StatusTone::Neutral);
    }
    let (label, tone) = match (a.discovering, a.discoverable) {
        (true, true) => ("Searching · Visible", StatusTone::Info),
        (true, false) => ("Searching for devices…", StatusTone::Info),
        (false, true) => ("On · Visible to nearby devices", StatusTone::Info),
        (false, false) => ("On · Hidden", StatusTone::Good),
    };
    (label.into(), tone)
}

fn header(advanced: bool) -> Div {
    let status = memo(adapter_status);
    let details = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(0.0)
        .child(show(
            move || !advanced || bluetooth().available(),
            move || {
                let name = || adapter().map_or_else(|| "Bluetooth".to_owned(), |a| a.name);
                if !advanced {
                    return one_line(section_title(name));
                }
                one_line(body_text(name, || scheme().text).font_weight(FontWeight::SEMIBOLD))
            },
        ))
        .child(small_text(
            move || status.with(|(label, _)| label.clone()),
            move || status.with(|(_, tone)| tone.panel_ink()),
        ));
    let details = if advanced {
        details.child(show(
            || bluetooth().available(),
            || {
                small_text(
                    || adapter().map_or_else(String::new, |a| a.address),
                    || scheme().text_muted,
                )
            },
        ))
    } else {
        details
    };
    row()
        .child(img(picture).size(32.0).object_fit(ObjectFit::Contain))
        .child(details)
        .child(panel_link(power_label, true, power).dyn_style(visible(|| bluetooth().available())))
}

fn selector() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(4.0_f32)
        .dyn_style(visible(|| bluetooth().adapters().len() > 1))
        .child(section_title("Choose an adapter"))
        .child(for_each(
            || bluetooth().adapters(),
            |a| (a.path().to_owned(), a.address.clone(), a.name.clone()),
            |a| {
                let ui = Interaction::new();
                let path = a.path().to_owned();
                one_line(body_text(format!("{} · {}", a.name, a.address), || {
                    scheme().text
                }))
                .interaction(ui)
                .p(5.0_f32)
                .dyn_style(move |s| {
                    lit_row_style(s, adapter().is_some_and(|v| v.path() == path), ui)
                })
                .on_click(move |_| state().selected.set(a.path().to_owned()))
            },
        ))
}

fn search_controls() -> Div {
    let handle = Rc::new(RefCell::new(None));
    let searching = signal(false);
    let current = memo(|| {
        adapter()
            .filter(|a| a.powered)
            .map(|a| (a.path().to_owned(), a.address))
    });
    let held = handle.clone();
    effect(move || {
        current.get();
        held.borrow_mut().take();
        searching.set(false);
    });
    let held = handle.clone();
    on_cleanup(move || {
        held.borrow_mut().take();
    });
    let generation = signal(0u64);
    let toggle = move || {
        if handle.borrow_mut().take().is_some() {
            searching.set(false);
            return;
        }
        let Some(a) = untrack(adapter).filter(|a| a.powered) else {
            return;
        };
        state().error.set(String::new());
        let next = generation.get_untracked() + 1;
        generation.set(next);
        let (search, result) = a.search();
        *handle.borrow_mut() = Some(search);
        searching.set(true);
        let held = handle.clone();
        result.then(move |result| {
            if generation.is_alive() && generation.get_untracked() == next {
                held.borrow_mut().take();
                searching.set(false);
                if let Err(e) = result
                    && untrack(|| current.get()).is_some()
                {
                    state().error.set(format!("Discovery: {e}"));
                }
            }
        });
    };
    row()
        .justify_between()
        .dyn_style(visible(powered))
        .child(cp_button(
            move || {
                if searching.get() {
                    "Stop search"
                } else {
                    "Find devices"
                }
            },
            toggle,
        ))
        .child(panel_link(visibility_label, true, visibility))
}

fn agent_status() -> String {
    if !powered() {
        return String::new();
    }
    match bluetooth().agent() {
        BluetoothAgent::Offline => "Pairing agent unavailable.".into(),
        BluetoothAgent::Failed(e) => format!("Pairing agent unavailable: {e}"),
        BluetoothAgent::Local(e) => {
            format!("Only local pairing is available. BlueZ refused incoming requests: {e}")
        }
        BluetoothAgent::Default => String::new(),
    }
}

fn content(advanced: bool) -> Div {
    let status = memo(agent_status);
    let error = state().error;
    let list = devices::list(advanced);
    let list = if advanced {
        list
    } else {
        themed_scroll(list).max_h(310.0)
    };
    div()
        .flex()
        .flex_col()
        .gap(if advanced { 12.0 } else { 9.0_f32 })
        .child(header(advanced))
        .child(selector())
        .child(search_controls())
        .child(show(
            move || !status.with(String::is_empty),
            move || small_text(move || status.get(), || StatusTone::Degraded.panel_ink()),
        ))
        .child(
            row()
                .dyn_style(visible(move || !error.with(String::is_empty)))
                .child(small_text(move || error.get(), || StatusTone::Bad.panel_ink()).flex_1())
                .child(panel_link("Dismiss", true, move || {
                    error.set(String::new())
                })),
        )
        .child(list.dyn_style(visible(powered)))
}

fn field(value: Signal<String>, placeholder: &'static str, secret: bool) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .border(1.0_f32)
        .h(27.0)
        .px(6.0_f32)
        .dyn_style(|s| {
            s.bg(scheme().field)
                .border_color(scheme().field_border)
                .text_color(scheme().text)
                .font_family(crate::ui::font())
                .text_size(crate::theme::theme().font_size)
        })
        .child(
            text_input()
                .value(value)
                .placeholder(placeholder)
                .purpose(if secret {
                    ImePurpose::Password
                } else {
                    ImePurpose::Normal
                })
                .flex_1(),
        )
}
