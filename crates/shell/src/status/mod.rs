//! The shell's own icons of the notification area (Action Center, notifications, Bluetooth,
//! network, volume, window layout), the clock, and the panels they open.
//!
//! At most one panel is open on the whole desktop, on one output: opening one closes the
//! others, as the QML taskbar's `closePopups` did. Each panel is a popup of its icon, placed
//! away from the bar; a press outside of it closes it.

mod action_center;
mod audio;
mod bluetooth;
pub(crate) use bluetooth::send_file_menu;
pub(crate) use bluetooth::{cancel_prompt as cancel_bluetooth_prompt, page as bluetooth_page};
mod calendar;
pub(crate) use calendar::month_view;
mod locale;

pub(crate) use locale::{long_date, short_time};
mod drives;
mod energy;
mod network;
pub(crate) use network::{rate_label, reveal_key, wifi_list};
mod notifications;
mod privacy;
mod tiling;
pub(crate) use notifications::{
    do_not_disturb, presentation_control, presentation_guard, presenting,
};
pub(crate) use tiling::workspaces;

use crate::background::every;
use crate::settings::motion;
use crate::theme::{
    Align, away_from_bar, bar_is_i3, bar_theme, corner, item_radius, popup_radius, scheme, theme,
};
use crate::ui::{dark_look, font, popup_frame, vertical_gradient};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

/// The panels of the notification area and of the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    ActionCenter,
    Notifications,
    Drives,
    Energy,
    Privacy,
    Bluetooth,
    Network,
    Volume,
    Calendar,
    Tiling,
}

/// The panel that is open, and the screen it is on.
type Open = Option<(String, Panel)>;

thread_local! {
    static OPEN: Cell<Option<Signal<Open>>> = const { Cell::new(None) };
}

/// The panel open now, and the output it is open on.
fn open_state() -> Signal<Option<(String, Panel)>> {
    OPEN.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (s, _) = create_root(|| signal(None));
            cell.set(Some(s));
            s
        })
    })
}

/// `panel` is open on the output `output_name`. Reading it tracks it.
pub fn is_open(output_name: &str, panel: Panel) -> bool {
    open_state().with(|s| {
        s.as_ref()
            .is_some_and(|(o, p)| o == output_name && *p == panel)
    })
}

/// Opens `panel` on `output_name`, and closes any other.
pub fn open(output_name: &str, panel: Panel) {
    open_state().set(Some((output_name.to_owned(), panel)));
}

/// Opens `panel` on `output_name`, or closes it when it is the one open there.
pub fn toggle(output_name: &str, panel: Panel) {
    if untrack(|| is_open(output_name, panel)) {
        open_state().set(None);
    } else {
        open(output_name, panel);
    }
}

/// Closes `panel`, wherever it is open.
pub fn close(panel: Panel) {
    if untrack(|| open_state().with(|s| s.as_ref().is_some_and(|(_, p)| *p == panel))) {
        open_state().set(None);
    }
}

/// Closes the panel that is open, if any. For the taskbar, when it opens a popup of its own.
pub fn close_popups() {
    if untrack(|| open_state().with(Option::is_some)) {
        open_state().set(None);
    }
}

/// A panel of this module is open on `output_name`: an auto-hidden bar stays up meanwhile.
/// Reading it tracks it.
pub fn popup_open_on(output_name: &str) -> bool {
    open_state().with(|s| s.as_ref().is_some_and(|(o, _)| o == output_name))
}

/// The shell's own icons of the notification area, in taskbar order.
pub fn area(output: Output) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .dyn_style(|s| s.gap(bar_theme().tray_gap))
        .child(action_center::icon(&output.name))
        .child(notifications::icon(&output.name))
        .child(drives::icon(&output.name))
        .child(energy::icon(&output.name))
        .child(privacy::icon(&output.name))
        .child(bluetooth::icon(&output.name))
        .child(network::icon(&output.name))
        .child(audio::icon(&output.name))
        .child(tiling::controls(&output.name))
}

/// The clock of the taskbar, with its calendar.
pub fn clock(output: Output) -> Div {
    calendar::clock_view(&output.name)
}

/// Starts the services (the notification history, the Action Center's checks, the additional
/// clocks, the locale) and answers the IPC targets `volume`, `bluetooth` and `actioncenter`.
/// Call once, from the root: the timers that refresh the services belong to the window they
/// are set in.
pub fn install() {
    drives::install();
    privacy::install();
    bluetooth::install();
    locale::install();
    notifications::install();
    action_center::install();
    calendar::install();
    crate::ipc::handle("privacy", |function, _| match function {
        "open" if crate::settings::settings().with_untracked(|s| s.privacy_panel) => {
            open(&crate::desktop::primary_output_name(), Panel::Privacy);
            Ok(String::new())
        }
        "close" => {
            close(Panel::Privacy);
            Ok(String::new())
        }
        "open" => Err("Enable microphone and camera activity in Notification Area.".into()),
        _ => Err(format!("no function {function}")),
    });
    crate::ipc::handle("volume", |function, _| match function {
        "open" => {
            open(&crate::desktop::primary_output_name(), Panel::Volume);
            audio::set_devices_open(false);
            Ok(String::new())
        }
        "openDevices" => {
            open(&crate::desktop::primary_output_name(), Panel::Volume);
            audio::set_devices_open(true);
            Ok(String::new())
        }
        "close" => {
            close(Panel::Volume);
            Ok(String::new())
        }
        _ => Err(format!("no function {function}")),
    });
    crate::ipc::handle("bluetooth", |function, args| match function {
        "open" => {
            open(&crate::desktop::primary_output_name(), Panel::Bluetooth);
            Ok(String::new())
        }
        "openOn" => {
            let screen = args.first().cloned().unwrap_or_default();
            let screen = if screen.is_empty() {
                crate::desktop::primary_output_name()
            } else {
                screen
            };
            open(&screen, Panel::Bluetooth);
            Ok(String::new())
        }
        "close" => {
            close(Panel::Bluetooth);
            Ok(String::new())
        }
        _ => Err(format!("no function {function}")),
    });
    crate::ipc::handle("actioncenter", |function, _| match function {
        "open" => {
            open(&crate::desktop::primary_output_name(), Panel::ActionCenter);
            Ok(String::new())
        }
        "close" => {
            close(Panel::ActionCenter);
            Ok(String::new())
        }
        _ => Err(format!("no function {function}")),
    });
}

// ----- the pieces the icons and panels share ---------------------------------------------------

/// The white veil over an icon of the bar: stronger while its panel is open than under the
/// pointer (QML: a white rectangle at these opacities).
const VEIL_OPEN: f32 = 0.22;
const VEIL_HOVER: f32 = 0.14;

/// The band at the bottom of a panel, under its link: a shade on dark colours, a light veil on
/// light ones (QML `#33000000`, `#80ffffff`).
const FOOTER_DARK: Color = rgba(0x00000033);
const FOOTER_LIGHT: Color = rgba(0xffffff80);

/// The red of an error's text and of a notification's cross under the pointer.
pub(crate) const ERROR_RED: Color = rgb(0xd9302a);

// A grabbed popup can keep its parent hovered while the pointer is inside it.
fn cell_tooltip(cell: Div, label: impl Fn() -> String + 'static) -> Div {
    crate::ui::shell_tooltip(cell, untrack(|| away_from_bar(Align::Center)), move || {
        if open_state().with(Option::is_some) {
            String::new()
        } else {
            label()
        }
    })
}

/// The box of an icon or of the clock on the bar: `width` wide at least (wider if its content
/// is), as tall as the bar's buttons, with the white veil, `inset` from its top and bottom, that
/// lights it under the pointer and while `active` (its panel is open). Its content is centred.
fn bar_cell(
    width: impl Fn() -> f32 + 'static,
    inset: f32,
    active: impl Fn() -> bool + 'static,
) -> Div {
    let ui = Interaction::new();
    let length = untrack(|| motion(bar_theme().fade));
    let veil = follow(
        move || {
            if ui.pressed() {
                0.30
            } else if active() {
                VEIL_OPEN
            } else if ui.hovered() {
                VEIL_HOVER
            } else {
                0.0
            }
        },
        Transition::ms(length).ease_out(),
    );
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .select_none()
        .interaction(ui)
        .dyn_style(move |s| {
            let t = bar_theme();
            s.min_w(width())
                .h(t.taskbar_height - t.taskbar_padding * 2.0)
        })
        .child(
            div()
                .absolute()
                .left(0.0)
                .right(0.0)
                .pointer_events_none()
                .dyn_style(move |s| {
                    let inset = if bar_is_i3() { 0.0 } else { inset };
                    s.top(inset)
                        .bottom(inset)
                        .rounded(crate::taskbar::bar_item_radius())
                        .bg(Color::WHITE.with_alpha(veil.get().clamp(0.0, 1.0)))
                }),
        )
}

/// The room of a tray icon on the bar (QML `trayIconSize + 8`).
fn icon_width() -> f32 {
    bar_theme().tray_icon_size + 8.0
}

/// A picture of the bar's icons, `grow` pixels over the theme's tray icon size.
fn bar_picture(path: impl Fn() -> std::path::PathBuf + 'static, grow: f32) -> Div {
    div()
        .relative()
        .flex_none()
        .dyn_style(move |s| {
            s.size(bar_theme().tray_icon_size + if bar_is_i3() { 0.0 } else { grow })
        })
        .child(img(path).w_full().h_full().object_fit(ObjectFit::Contain))
}

pub(crate) fn bar_text(label: impl IntoTextSource) -> Text {
    bar_text_with_ink(label, || bar_theme().text_on_glass)
}

fn bar_text_with_ink(label: impl IntoTextSource, ink: impl Fn() -> Color + 'static) -> Text {
    text(label).dyn_style(move |s| {
        s.font_family(bar_font())
            .text_size(bar_theme().font_size)
            .text_color(ink())
    })
}

pub(crate) fn bar_font() -> FontFamily {
    let t = bar_theme();
    FontFamily(format!("{}, {}", t.font_family, t.font_fallback).into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusTone {
    Neutral,
    Info,
    Accent,
    Good,
    Degraded,
    Bad,
}

impl StatusTone {
    fn ink(self) -> Color {
        match self {
            Self::Neutral => bar_theme().text_on_glass,
            Self::Info => rgb(0x55d6ef),
            Self::Accent => crate::theme::bar_scheme()
                .field_focus
                .mix(Color::WHITE, 0.30),
            Self::Good => rgb(0x86df74),
            Self::Degraded => rgb(0xffd75f),
            Self::Bad => rgb(0xff6666),
        }
    }

    fn panel_ink(self) -> Color {
        match self {
            Self::Neutral => scheme().text_muted,
            Self::Accent => scheme().field_focus,
            _ if dark_look() => self.ink(),
            Self::Good => rgb(0x14753d),
            Self::Info => rgb(0x006985),
            Self::Degraded => rgb(0x995200),
            Self::Bad => rgb(0xb3222e),
        }
    }
}

fn indicator_fill(color: Color) -> ShaderPaint {
    vertical_gradient(&[
        (0.0, color.mix(Color::WHITE, 0.42)),
        (0.32, color),
        (1.0, color.mix(Color::BLACK, 0.28)),
    ])
}

fn tray_heading(icon: impl Fn() -> std::path::PathBuf + 'static, title: &'static str) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(7.0_f32)
        .child(img(icon).size(22.0))
        .child(crate::ui::section_title(title))
}

fn tray_frame() -> Div {
    popup_frame().fill(|| {
        let c = scheme();
        let accent = StatusTone::Accent.panel_ink();
        vertical_gradient(&[
            (0.0, c.popup_top.mix(accent, 0.28)),
            (0.16, c.popup_top.mix(accent, 0.10)),
            (0.46, c.popup_top),
            (1.0, c.popup_bottom),
        ])
    })
}

fn compact_status(status: impl Fn() -> (String, StatusTone) + 'static) -> Div {
    let status = memo(status);
    div()
        .px(4.0_f32)
        .flex_none()
        .whitespace_nowrap()
        .child(bar_text_with_ink(
            move || status.with(|(label, _)| label.clone()),
            move || status.with(|(_, tone)| tone.ink()),
        ))
}

/// The badge at the bottom right of an icon (a red or yellow mark), shown while `shown`.
fn badge(
    path: impl Fn() -> std::path::PathBuf + 'static,
    shown: impl Fn() -> bool + 'static,
) -> Div {
    div()
        .absolute()
        .right(-2.0)
        .bottom(-1.0)
        .size(10.0)
        .pointer_events_none()
        .dyn_style(move |s| if shown() { s } else { s.hidden() })
        .child(img(path).size(10.0).object_fit(ObjectFit::Contain))
}

/// A panel of `output_name`, shown while it is open there: `content` in a popup of the element
/// this is a child of, away from the bar and lined up by `align`.
fn panel_popup(
    output_name: &str,
    panel: Panel,
    align: Align,
    content: impl Fn() -> Div + 'static,
) -> Show {
    let name = output_name.to_owned();
    show(
        move || is_open(&name, panel),
        move || {
            if panel == Panel::Network {
                crate::taskbar::set_network_popup_keyboard(true);
                on_cleanup(|| crate::taskbar::set_network_popup_keyboard(false));
            }
            let t = untrack(theme);
            popup()
                .placement(untrack(|| away_from_bar(align)))
                .gap(t.popup_gap as i32 + 2)
                .on_dismiss(move || close(panel))
                // The icon it is declared in has nothing to do with what is pressed here.
                .child(
                    content()
                        .on_pointer_down(|e| e.stop_propagation())
                        .on_click(|e| e.stop_propagation())
                        .on_aux_click(|e| e.stop_propagation()),
                )
        },
    )
}

/// Small text in the theme's face, in `color`.
fn small_text(label: impl IntoTextSource, color: impl Fn() -> Color + 'static) -> Text {
    text(label).dyn_style(move |s| {
        s.font_family(font())
            .text_size(theme().font_size_small)
            .text_color(color())
    })
}

/// Text in the theme's face and size, in `color`.
fn body_text(label: impl IntoTextSource, color: impl Fn() -> Color + 'static) -> Text {
    text(label).dyn_style(move |s| {
        s.font_family(font())
            .text_size(theme().font_size)
            .text_color(color())
    })
}

/// A line of text cut at the end of its box rather than wrapped.
fn one_line(content: impl IntoView) -> Div {
    div()
        .min_w(0.0)
        .overflow_clip()
        .whitespace_nowrap()
        .child(content)
}

/// A link of a panel: in `link`, underlined under the pointer. `small` in the small size.
fn panel_link(label: impl IntoTextSource, small: bool, on_click: impl Fn() + 'static) -> Div {
    let ui = Interaction::new();
    div()
        .flex_none()
        .whitespace_nowrap()
        .select_none()
        .cursor(CursorIcon::Pointer)
        .focusable()
        .access(|a| a.role(Role::Link))
        .interaction(ui)
        .on_click(move |e| {
            e.stop_propagation();
            on_click();
        })
        .dyn_style(move |s| {
            let t = theme();
            let s = s
                .font_family(font())
                .text_size(if small {
                    t.font_size_small
                } else {
                    t.font_size
                })
                .text_color(if ui.pressed() {
                    scheme().text
                } else {
                    scheme().link
                });
            if ui.hovered() || ui.focus_visible() {
                s.underline()
            } else {
                s
            }
        })
        .child(text(label))
}

/// A line across a panel, between its parts.
fn divider() -> Div {
    div()
        .flex_none()
        .h(1.0)
        .self_stretch()
        .dyn_style(|s| s.bg(scheme().menu_divider))
}

/// The band at the bottom of a panel, `height` tall, with a line at its top and `content`
/// centred in it (`centred`) or at its left.
fn footer(height: f32, centred: bool, content: impl IntoView) -> Div {
    div()
        .relative()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .h(height)
        .dyn_style(move |s| {
            let s = s
                .rounded_b(corner((popup_radius() - 1.0).max(0.0)))
                .bg(if dark_look() {
                    FOOTER_DARK
                } else {
                    FOOTER_LIGHT
                });
            if centred {
                s.justify_center()
            } else {
                s.justify_start().pl(10.0_f32)
            }
        })
        .child(
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .right(0.0)
                .h(1.0)
                .dyn_style(|s| s.bg(scheme().menu_divider)),
        )
        .child(content)
}

/// A row of a panel's list as Windows 7 lights it: the selection's colours while `chosen`, the
/// hover's under the pointer, nothing else. `ui` is the row's interaction.
fn lit_row_style(s: Style, chosen: bool, ui: Interaction) -> Style {
    let c = scheme();
    let s = s.rounded(item_radius()).border(1.0_f32);
    if ui.pressed() {
        s.bg(c.selection.mix(c.field_focus, 0.18))
            .border_color(c.selection_border)
    } else if chosen {
        s.bg(c.selection).border_color(c.selection_border)
    } else if ui.hovered() || ui.focus_visible() {
        s.bg(c.hover).border_color(c.selection_border)
    } else {
        s.bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT)
    }
}

/// The answer of [`icon_or`] when it needs no look in the icon theme: `fallback` for no name,
/// the name itself for a path. `None` when the theme must be asked.
fn icon_or_at_once(name: &str, fallback: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some(fallback.to_owned());
    }
    if name.starts_with('/') || name.starts_with("file://") || name.starts_with("image://") {
        return Some(name.to_owned());
    }
    None
}

thread_local! {
    /// What the icon theme answered for (name, fallback), so that a row made again starts no
    /// worker.
    static ICONS_FOUND: RefCell<HashMap<(String, String), String>> = RefCell::new(HashMap::new());
}

/// An icon of the icon theme or a file, or `fallback` when the theme has no `name`
/// (Quickshell's `iconPath(name, fallback)`). `then` gets it at once when the answer is known,
/// else on the UI thread once a worker has looked in the theme. The worker belongs to the
/// current owner: if it goes first, `then` is not called.
pub(crate) fn icon_or(name: &str, fallback: &str, then: impl FnOnce(String) + 'static) {
    if let Some(icon) = icon_or_at_once(name, fallback) {
        return then(icon);
    }
    let key = (name.trim().to_owned(), fallback.to_owned());
    if let Some(icon) = ICONS_FOUND.with(|f| f.borrow().get(&key).cloned()) {
        return then(icon);
    }
    let wanted = key.0.clone();
    task(move || anti_webui::shell::icon_path(&wanted, 48).is_some()).then(move |found| {
        let icon = if found { key.0.clone() } else { key.1.clone() };
        ICONS_FOUND.with(|f| f.borrow_mut().insert(key, icon.clone()));
        then(icon);
    });
}

/// [`icon_or`] as a signal: empty until the answer comes.
pub(crate) fn icon_or_signal(name: &str, fallback: &str) -> Signal<String> {
    let icon = signal(String::new());
    icon_or(name, fallback, move |found| icon.set(found));
    icon
}

/// Runs a command to its end on a worker thread and gives `then`, on the UI thread, the lines
/// it printed on its standard output.
fn collect<I, S>(program: &str, args: I, then: impl FnOnce(Vec<String>) + 'static)
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString>,
{
    let program = program.to_owned();
    let args: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
    crate::background::off_thread(move || output_lines(&program, &args), then);
}

/// The lines that `program` with `args` printed on its standard output, or none if it did not
/// start. Blocks until it ends: call it on a worker thread only.
pub(crate) fn output_lines(program: &str, args: &[std::ffi::OsString]) -> Vec<String> {
    std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// A string as one word of `sh`.
fn shell_quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_needs_the_theme_only_for_a_name() {
        assert_eq!(icon_or_at_once("", "fallback").as_deref(), Some("fallback"));
        assert_eq!(
            icon_or_at_once("  ", "fallback").as_deref(),
            Some("fallback")
        );
        assert_eq!(
            icon_or_at_once("/usr/share/a.png", "fallback").as_deref(),
            Some("/usr/share/a.png")
        );
        assert_eq!(
            icon_or_at_once("file:///a.png", "fallback").as_deref(),
            Some("file:///a.png")
        );
        assert_eq!(icon_or_at_once("firefox", "fallback"), None);
    }

    #[test]
    fn output_lines_gives_what_a_command_printed() {
        let args: Vec<std::ffi::OsString> = vec!["-c".into(), "echo a; echo b".into()];
        assert_eq!(output_lines("sh", &args), vec!["a", "b"]);
        assert!(output_lines("/no/such/program", &[]).is_empty());
    }
}
