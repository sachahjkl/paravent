//! The taskbar (QML `Taskbar.qml` and its layer in `shell.qml`): the Start button, the pinned
//! programs and one button per running program, the notification area, the clock, and the
//! show-desktop strip at the far end. One per screen, on the theme's side of it (Aero at the
//! bottom, Modus at the top).
//!
//! The bar owns the popups its buttons ask for (the thumbnails, the jump lists, its own menus,
//! the tray's menus and its popover), so that one of each is open at a time. The menus are
//! AntiWebUI popups, which take the pointer: a press outside closes them, so the QML shell's
//! full-screen click-catcher is not needed. The thumbnails and the popover of hidden icons are
//! layers of their own instead, which take no grab (see `thumbnails` and `tray`).
//!
//! With auto-hide, the bar slides to a 2 px line at the screen's edge and comes back when the
//! pointer reaches it; windows then have the whole screen.

mod buttons;
mod folders;
pub(crate) use folders::{pin_folder, pin_line};
mod i3;
mod jump_list;
mod launcher_entries;
mod media;
mod orb;
mod thumbnails;
mod title_menu;
mod tray;

pub use media::media_controls;
pub(crate) use thumbnails::live_picture;
pub(crate) use title_menu::title_menu_event;
pub(crate) use tray::{items as tray_items, set_tray_visible, tray_visible};

use crate::apps::WindowGroup;
use crate::settings::{change, motion, settings};
use crate::theme::{
    Align, away_from_bar, bar_at_top, bar_is_i3, bar_is_modus, bar_theme, parse_hex, theme,
};
use crate::ui::{MenuLine, popup_menu, vertical_gradient};
use anti_webui::core::images::Bitmap;
use anti_webui::core::layer::LayerChange;
use anti_webui::core::platform::PlatformRequest;
use anti_webui::core::tree::with_doc;
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use serde_json::json;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// How long the auto-hidden bar stays up after the pointer has left it.
const STAY_UP: Duration = Duration::from_millis(700);
/// What is left of an auto-hidden bar at the screen's edge.
const HIDDEN_STRIP: f32 = 2.0;
/// How long the bar slides.
const SLIDE: f32 = 160.0;
/// How long the thumbnails stay after the pointer has left the button, so that it can move
/// into them.
const HIDE_THUMBNAILS: Duration = Duration::from_millis(400);
/// The glass of the show-desktop strip, at rest and under the pointer: three stops each.
const SHOW_DESKTOP_REST: [Color; 3] = [rgba(0xffffff40), rgba(0xffffff1a), rgba(0xffffff26)];
const SHOW_DESKTOP_HOT: [Color; 3] = [rgba(0xffffff80), rgba(0xffffff4d), rgba(0xffffff66)];
/// The share of the bar's height down to its darkest band (Windows 7's taskbar has five stops:
/// the bar is two boxes of two and three).
const BAR_MIDDLE: f32 = 0.45;

/// The thumbnails shown: whose, and where the middle of its button is, in logical pixels from
/// the screen's left.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Preview {
    pub key: String,
    pub center: f32,
}

/// What one screen's bar has open, shared by its parts.
#[derive(Clone)]
pub(crate) struct Bar {
    /// The screen's connector name.
    pub name: String,
    pub output: Output,
    /// The buttons' groups: one list the row of buttons and the thumbnails read.
    pub groups: Memo<Vec<WindowGroup>>,
    pub preview: Signal<Option<Preview>>,
    pinned_preview: Signal<Option<String>>,
    pinned_picture: Signal<Option<std::sync::Arc<Bitmap>>>,
    /// The pointer is over the thumbnails.
    pub preview_inside: Signal<bool>,
    /// The right-click menu of a thumbnail card is open. Its grab takes the pointer from the
    /// thumbnails, which must stay while it is open.
    pub card_menu: Signal<bool>,
    /// The key of the button with windows the pointer is on.
    pub button_inside: Signal<Option<Rc<str>>>,
    /// The key of the button whose jump list is open.
    pub jump_list: Signal<Option<String>>,
    /// The bar's own right-click menu open ("taskbar" or "desktop"), and where.
    pub context_menu: Signal<Option<&'static str>>,
    pub context_at: Signal<Option<RectI>>,
    pub overflow_open: Signal<bool>,
    folder_open: Signal<bool>,
    /// The key of the notification-area item whose menu is open.
    pub tray_menu: Signal<Option<String>>,
    /// A notification-area icon dragged over the bar: its id, and the shown icon it would go
    /// before.
    pub tray_drop: Signal<Option<(String, usize)>>,
    /// The row of the notification area's shown icons, to place a drop among them.
    pub tray_row: NodeRef,
    /// The width of the bar's right-hand end, from the notification area's arrow to the
    /// screen's edge: the popover of hidden icons is centred over the arrow from it.
    pub tray_end: Signal<f32>,
    pub hovered: Signal<bool>,
    /// Up for a moment after the pointer left.
    pub staying: Signal<bool>,
    stay_timer: Rc<Cell<Option<Timeout>>>,
}

impl Bar {
    fn new(output: Output, groups: Memo<Vec<WindowGroup>>) -> Self {
        Self {
            name: output.name.clone(),
            output,
            groups,
            preview: signal(None),
            pinned_preview: signal(None),
            pinned_picture: signal(None),
            preview_inside: signal(false),
            card_menu: signal(false),
            button_inside: signal(None),
            jump_list: signal(None),
            context_menu: signal(None),
            context_at: signal(None),
            overflow_open: signal(false),
            folder_open: signal(false),
            tray_menu: signal(None),
            tray_drop: signal(None),
            tray_row: node_ref(),
            tray_end: signal(0.0),
            hovered: signal(false),
            staying: signal(false),
            stay_timer: Rc::default(),
        }
    }

    /// Closes every popup of the bar, the notification area's panels too: one at a time.
    pub fn close_popups(&self) {
        crate::status::close_popups();
        self.button_inside.set(None);
        self.preview.set(None);
        self.jump_list.set(None);
        self.context_menu.set(None);
        self.overflow_open.set(false);
        self.folder_open.set(false);
        self.tray_menu.set(None);
    }

    /// One of the bar's menus is open.
    fn popup_open(&self) -> bool {
        self.jump_list.with(Option::is_some)
            || self.context_menu.with(Option::is_some)
            || self.overflow_open.get()
            || self.folder_open.get()
            || self.tray_menu.with(Option::is_some)
            || crate::status::popup_open_on(&self.name)
    }

    /// A menu, a panel or the thumbnails of the bar are open: an auto-hidden bar stays up.
    fn busy(&self) -> bool {
        self.preview.with(Option::is_some) || self.menu_open()
    }

    /// The bar is on the screen, not slid away.
    fn raised(&self) -> bool {
        !settings().with(|s| s.taskbar_auto_hide)
            || self.hovered.get()
            || self.staying.get()
            || self.busy()
    }

    fn menu_open(&self) -> bool {
        self.popup_open() || crate::start_menu::is_open_on(&self.name)
    }

    fn enter_button(&self, key: &str) -> Option<Rc<str>> {
        if self.hover_blocked() {
            return None;
        }
        let visit = Rc::<str>::from(key);
        self.button_inside.set(Some(visit.clone()));
        Some(visit)
    }

    fn hover_blocked(&self) -> bool {
        untrack(|| self.menu_open() || self.card_menu.get())
    }

    fn preview_on_hover(&self, visit: &Rc<str>, center: impl FnOnce() -> Option<f32>) {
        // A timer already in the due batch can outlive cancellation and a second visit.
        if !self.button_inside.is_alive() {
            return;
        }
        let current = self
            .button_inside
            .with_untracked(|now| now.as_ref().is_some_and(|key| Rc::ptr_eq(key, visit)));
        if current && !self.hover_blocked() {
            if let Some(center) = center() {
                self.preview.set(Some(Preview {
                    key: visit.to_string(),
                    center,
                }));
            } else {
                self.button_inside.set(None);
            }
        }
    }

    fn preview_on_click(&self, key: String, center: f32) {
        self.close_popups();
        self.button_inside.set(Some(Rc::from(key.as_str())));
        self.preview.set(Some(Preview { key, center }));
    }

    /// Hides the thumbnails once the pointer has been off both the buttons and the thumbnails
    /// for [`HIDE_THUMBNAILS`], so that it can cross the gap between them, and no card's menu
    /// is open. Call it from the bar's own layer: its timer lives there, not in the thumbnails'
    /// layer, which closes.
    fn hide_preview_when_left(&self) {
        let bar = self.clone();
        effect(move || {
            if bar.menu_open() {
                bar.button_inside.set(None);
                bar.preview.set(None);
            }
        });
        let bar = self.clone();
        let left = memo(move || {
            bar.preview.with(Option::is_some)
                && bar.button_inside.with(Option::is_none)
                && !bar.preview_inside.get()
                && !bar.card_menu.get()
        });
        let preview = self.preview;
        effect(move || {
            if left.get() {
                // Owned by this run: the pointer coming back reruns the effect and cancels it.
                set_timeout(HIDE_THUMBNAILS, move || {
                    if left.get() {
                        preview.set(None);
                    }
                });
            }
        });
    }

    /// Opens the bar's menu `key` at `at` (window physical pixels), or closes it when it is the
    /// one open.
    fn toggle_context_menu(&self, key: &'static str, at: RectI) {
        let again = self.context_menu.get_untracked() == Some(key);
        self.close_popups();
        if !again {
            self.context_at.set(Some(at));
            self.context_menu.set(Some(key));
        }
    }

    fn hover(&self, inside: bool) {
        self.hovered.set(inside);
        if let Some(t) = self.stay_timer.take() {
            t.cancel();
        }
        if !inside {
            self.staying.set(true);
            let staying = self.staying;
            self.stay_timer
                .set(Some(set_timeout(STAY_UP, move || staying.set(false))));
        }
    }
}

thread_local! {
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
    /// Every bar that is open, for [`close_all_popups`].
    static BARS: std::cell::RefCell<Vec<Bar>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Closes the popups of every bar. A popup's grab closes it on a press outside the shell only:
/// a press on another surface of the shell (the desktop) reaches that surface, which calls this.
pub fn close_all_popups() {
    BARS.with(|bars| {
        for bar in bars.borrow().iter() {
            bar.close_popups();
        }
    });
}

/// Starts the shared window and program lists, progress updates, and taskbar commands.
/// Super+N calls `activate N OUTPUT`. Super+Shift+N calls `launchNew N OUTPUT`.
pub fn install() {
    if INSTALLED.with(|i| i.replace(true)) {
        return;
    }
    crate::apps::install();
    launcher_entries::install();
    crate::ipc::handle("taskbar", |function, args| {
        let index = args
            .first()
            .and_then(|a| a.trim().parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1))
            .ok_or_else(|| "a button number from 1".to_owned())?;
        let output = args
            .get(1)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| "an output name".to_owned())?;
        let another = match function {
            "activate" => false,
            "launchNew" => true,
            _ => return Err(format!("no function {function}")),
        };
        let group = BARS.with(|bars| button_on(&bars.borrow(), output, index));
        if let Some(group) = group {
            crate::apps::activate_button(&group, another);
        }
        Ok(String::new())
    });
}

fn button_on(bars: &[Bar], output: &str, index: usize) -> Option<WindowGroup> {
    let bar = bars.iter().find(|bar| bar.name == output)?;
    untrack(|| bar.groups.with(|groups| groups.get(index).cloned()))
}

/// The edges the bar is anchored to.
fn bar_anchor() -> Anchor {
    let edge = if bar_at_top() {
        Anchor::TOP
    } else {
        Anchor::BOTTOM
    };
    edge | Anchor::LEFT | Anchor::RIGHT
}

pub(crate) fn bar_item_radius() -> f32 {
    bar_corner(3.0)
}

fn bar_corner(radius: f32) -> f32 {
    if bar_is_i3() || bar_is_modus() || settings().with(|s| s.square_corners) {
        0.0
    } else {
        radius
    }
}

/// Queue the change in the taskbar document before AntiWebUI requests the popup grab.
/// ShojiWM checks the parent layer's keyboard mode when it handles that grab.
pub(crate) fn set_network_popup_keyboard(open: bool) {
    let keyboard = if open {
        Keyboard::OnDemand
    } else {
        Keyboard::None
    };
    with_doc(|doc| doc.request(PlatformRequest::Layer(LayerChange::Keyboard(keyboard))));
}

/// Opens the taskbar of a screen, for as long as the owner it is called under lives (the
/// screen's, in a `for_each_output`).
pub fn open(output: Output) {
    install();
    let name = output.name.clone();
    let bar = Bar::new(
        output.clone(),
        memo(move || crate::apps::window_groups_on(&name)),
    );
    let presentation = memo(|| {
        (
            bar_is_i3(),
            bar_is_modus(),
            bar_at_top(),
            crate::compositor::layout_mode(),
        )
    });
    BARS.with(|bars| bars.borrow_mut().push(bar.clone()));
    {
        let name = bar.name.clone();
        on_cleanup(move || BARS.with(|bars| bars.borrow_mut().retain(|b| b.name != name)));
    }
    let height = untrack(|| bar_theme().taskbar_height as i32);
    let layer = open_layer(
        LayerOptions::new()
            .layer(Layer::Top)
            .anchor(untrack(bar_anchor))
            .height(height)
            .exclusive(Exclusive::Fixed(height))
            .keyboard(Keyboard::None)
            .output(&output)
            .namespace("paravent-taskbar"),
        {
            let bar = bar.clone();
            move || view(bar, presentation)
        },
    );
    // The side, the height and the room kept for it, as the theme and the settings say.
    let shape = memo(|| {
        (
            bar_anchor(),
            bar_theme().taskbar_height as i32,
            settings().with(|s| s.taskbar_auto_hide),
        )
    });
    {
        let layer = layer.clone();
        effect(move || {
            let (anchor, height, auto_hide) = shape.get();
            layer.set_anchor(anchor);
            layer.set_size(LayerSize::Stretch, LayerSize::Fixed(height));
            layer.set_exclusive(if auto_hide {
                Exclusive::None
            } else {
                Exclusive::Fixed(height)
            });
        });
    }
    // Only the part of the bar on the screen takes the pointer.
    let region = {
        let bar = bar.clone();
        memo(move || {
            if bar.raised() {
                return InputRegion::Full;
            }
            let (_, height, _) = shape.get();
            let width = bar
                .output
                .current()
                .map_or(bar.output.logical_size.width, |o| o.logical_size.width);
            let strip = HIDDEN_STRIP as i32;
            let y = if bar_at_top() { 0 } else { height - strip };
            InputRegion::Rects(vec![RectI::new(0, y, width.max(1), strip)])
        })
    };
    effect(move || layer.set_input_region(region.get()));
    let previous = Cell::new(untrack(|| presentation.get()));
    let closing = bar.clone();
    effect(move || {
        let next = presentation.get();
        if previous.replace(next) != next {
            closing.close_popups();
        }
    });
    thumbnails::follow(bar.clone());
    title_menu::open(&output);
    tray::follow_overflow(bar);
}

fn action_icon(name: &str) -> PathBuf {
    crate::paths::asset(&format!("actions/{name}.svg"))
}

/// Keep Close near the taskbar button when possible. Never put Terminate first in reading order.
fn window_menu(windows: &[Toplevel], lines: Vec<MenuLine>, close_first: bool) -> Vec<MenuLine> {
    if windows.is_empty() {
        return lines;
    }
    let multiple = windows.len() > 1;
    let windows: Rc<[Toplevel]> = Rc::from(windows);
    let closing = windows.clone();
    window_menu_rows(
        lines,
        close_first,
        multiple,
        move || {
            for window in closing.iter() {
                let _ = window.close();
            }
        },
        move || terminate(&windows),
    )
}

fn window_menu_rows(
    mut lines: Vec<MenuLine>,
    close_first: bool,
    multiple: bool,
    close: impl Fn() + 'static,
    terminate: impl Fn() + 'static,
) -> Vec<MenuLine> {
    let (close_label, terminate_label) = if multiple {
        ("Close all windows", "Terminate all windows")
    } else {
        ("Close window", "Terminate")
    };
    let close = MenuLine::item(close_label, close).icon_file(action_icon("close"));
    let terminate = MenuLine::item(terminate_label, terminate)
        .icon_file(action_icon("terminate"))
        .dangerous();
    if !close_first && !lines.is_empty() {
        lines.extend([
            MenuLine::separator(),
            terminate,
            MenuLine::separator(),
            close,
        ]);
        return lines;
    }
    let mut menu = vec![close, MenuLine::separator()];
    if !lines.is_empty() {
        menu.extend(lines);
        menu.push(MenuLine::separator());
    }
    menu.push(terminate);
    menu
}

/// Ends the processes of `windows`: the compositor knows each window's process and sends the
/// signals (`terminate` in `src/terminate.ts`). A window with no identifier cannot be named
/// there and is left out.
fn terminate(windows: &[Toplevel]) {
    terminate_identifiers(
        windows
            .iter()
            .filter_map(|w| w.identifier.clone())
            .collect(),
    );
}

fn terminate_identifiers(ids: Vec<String>) {
    if ids.is_empty() {
        return;
    }
    // Under a root of its own: the menu that asks closes at once, and its owner with it.
    let (_, root) = create_root(|| {});
    root.with(|| {
        // The shell's own pid, which the compositor spares: the shell owns the Control Panel's
        // windows, and ending it would take the taskbar down. Read off the UI thread, as every
        // system call.
        crate::background::off_thread(std::process::id, move |pid| {
            crate::compositor::request("terminate", json!({ "windows": ids, "shell": pid })).then(
                move |answer| {
                    match answer {
                        Some(pids) => eprintln!("paravent-shell: terminate signalled {pids}"),
                        None => {
                            eprintln!("paravent-shell: terminate: no answer from the compositor")
                        }
                    }
                    // After this callback: disposed inside it, the root would take the task's
                    // own end with it.
                    set_timeout(Duration::ZERO, move || root.dispose());
                },
            );
        });
    });
}

/// Shows the desktop: through the compositor, which brings the windows back on a second
/// click; without it, every window is put away.
pub fn show_the_desktop() {
    if crate::compositor::available() {
        crate::compositor::send("show-desktop", json!({}));
    } else {
        crate::apps::minimize_all();
    }
}

/// The lines of the bar's own right-click menus, as Windows 7 has them.
fn context_lines(key: &str) -> Vec<MenuLine> {
    let show_desktop = || MenuLine::item("Show the desktop", show_the_desktop);
    match key {
        "desktop" => vec![
            show_desktop(),
            MenuLine::item("Peek at desktop", || change(|s| s.peek = !s.peek))
                .checked(settings().get_untracked().peek),
        ],
        _ => vec![
            show_desktop(),
            MenuLine::item("Start Task Manager", || {
                crate::programs::run(&crate::programs::program("taskManager"))
            }),
            MenuLine::separator(),
            MenuLine::item("Properties", || crate::control_panel::open_page("taskbar")),
        ],
    }
}

/// Keeps a right press from reaching the bar, whose own menu would open too.
fn keep_right_press(target: Div) -> Div {
    target.on_pointer_down(|e| {
        if e.button == Some(PointerButton::Secondary) {
            e.stop_propagation();
            crate::start_menu::close();
        }
    })
}

fn view(bar: Bar, presentation: Memo<(bool, bool, bool, bool)>) -> Div {
    bar.hide_preview_when_left();
    let raised = {
        let bar = bar.clone();
        memo(move || bar.raised())
    };
    let hover = bar.clone();
    let menu_bar = bar.clone();
    let slid = div()
        .absolute()
        .left(0.0)
        .right(0.0)
        .top(0.0)
        .bottom(0.0)
        .dyn_style(move |s| {
            let height = bar_theme().taskbar_height;
            let away = height - HIDDEN_STRIP;
            let y = match (raised.get(), bar_at_top()) {
                (true, _) => 0.0,
                (false, true) => -away,
                (false, false) => away,
            };
            s.translate_y(y)
                .transition(Transition::ms(motion(SLIDE)).ease_out())
        })
        .on_pointer_down(move |e| {
            // A press on the bar closes the Start menu, as on Windows; the orb keeps its own.
            crate::start_menu::close();
            // And the popover of hidden icons, which has no grab to close it: the notification
            // area keeps its presses from here, so that the arrow toggles it and an icon can be
            // dragged into it.
            tray::close_overflow(&menu_bar);
            if e.button == Some(PointerButton::Secondary) {
                let at = RectI::new(e.position.x as i32, e.rect.y, 1, e.rect.height);
                menu_bar.toggle_context_menu("taskbar", at);
            }
        })
        .dyn_style(|s| {
            s.bg(if bar_is_i3() {
                Color::BLACK
            } else {
                Color::TRANSPARENT
            })
        })
        .child(show(
            || !bar_is_i3(),
            || {
                div()
                    .absolute()
                    .inset(0.0)
                    .pointer_events_none()
                    .children(glass())
            },
        ))
        .child({
            let bar = bar.clone();
            dyn_view(move || {
                let (i3, _, _, tiling) = presentation.get();
                // Child popups capture their placement when the bar builds their anchors.
                untrack(|| {
                    div()
                        .absolute()
                        .inset(0.0)
                        .child(contents(bar.clone(), i3 && tiling))
                        .child(context_menu(bar.clone()))
                })
            })
        });
    let slid = tray::take_drops(slid, bar.clone());
    div()
        .relative()
        .size_full()
        .overflow_clip()
        .select_none()
        .on_hover(move |inside| hover.hover(inside))
        .child(slid)
}

fn context_menu(bar: Bar) -> Show {
    let open = bar.context_menu;
    popup_menu(
        move || open.with(Option::is_some),
        move || open.set(None),
        MenuOptions::new()
            .at(bar.context_at)
            .placement(away_from_bar(Align::Start))
            .gap(theme().popup_gap as i32),
        move || match open.get_untracked() {
            Some("windows") => i3::window_lines(&bar),
            Some("active-window") => i3::active_window_lines(&bar),
            Some(key) => context_lines(key),
            None => Vec::new(),
        },
    )
}

/// The glass of the bar: light at the top, darkest a little under half way, a slight lift in
/// the lower third; the glass colour chosen in the Control Panel over it; and the edges. The
/// edge towards the desktop is a dark hairline with a lit one inside it; the edge at the
/// screen's side has a dark one. A bar at the top has them the other way up.
fn glass() -> Vec<Div> {
    let band = |top: bool| {
        div()
            .absolute()
            .left(0.0)
            .right(0.0)
            .dyn_style(move |s| {
                let height = bar_theme().taskbar_height;
                let middle = (height * BAR_MIDDLE).round();
                if top {
                    s.top(0.0).h(middle)
                } else {
                    s.top(middle).bottom(0.0)
                }
            })
            .fill(move || {
                let t = bar_theme();
                if top {
                    vertical_gradient(&[
                        (0.0, t.bar_top),
                        (0.1 / BAR_MIDDLE, t.bar_upper),
                        (1.0, t.bar_middle),
                    ])
                } else {
                    let lower = (0.78 - BAR_MIDDLE) / (1.0 - BAR_MIDDLE);
                    vertical_gradient(&[
                        (0.0, t.bar_middle),
                        (lower, t.bar_lower),
                        (1.0, t.bar_bottom),
                    ])
                }
            })
    };
    let line = |at: fn(bool, f32) -> f32, color: fn() -> Color| {
        div()
            .absolute()
            .left(0.0)
            .right(0.0)
            .h(1.0)
            .dyn_style(move |s| {
                s.top(at(bar_at_top(), bar_theme().taskbar_height))
                    .bg(color())
            })
    };
    vec![
        band(true),
        band(false),
        div()
            .absolute()
            .left(0.0)
            .right(0.0)
            .top(0.0)
            .bottom(0.0)
            .dyn_style(|s| {
                let (colour, strength) =
                    settings().with(|s| (s.glass_color.clone(), s.glass_color_strength));
                match parse_hex(&colour) {
                    Some(c) if !colour.is_empty() => {
                        s.bg(c).opacity(strength.clamp(0.0, 1.0) as f32)
                    }
                    _ => s.hidden(),
                }
            }),
        line(
            |top, h| if top { h - 1.0 } else { 0.0 },
            || bar_theme().bar_edge,
        ),
        line(
            |top, h| if top { h - 2.0 } else { 1.0 },
            || bar_theme().bar_highlight,
        ),
        line(
            |top, h| if top { 0.0 } else { h - 1.0 },
            || bar_theme().bar_bottom_edge,
        ),
    ]
}

/// The Start button, the buttons, and the right hand end.
fn contents(bar: Bar, compact: bool) -> Div {
    let end = bar.tray_end;
    // At the bar's right edge, as the buttons take the rest: its width is how far the arrow,
    // its first part, is from the screen's right edge.
    let status = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .dyn_style(|s| s.gap(bar_theme().tray_gap))
        .on_resized(move |width, _| end.set(width))
        .child(tray::area(bar.clone()))
        .child(keep_right_press(
            div()
                .flex()
                .flex_row()
                .items_center()
                .dyn_style(|s| s.gap(bar_theme().tray_gap))
                .child(crate::status::area(bar.output.clone()))
                .child(crate::status::clock(bar.output.clone())),
        ))
        .child(show_desktop(bar.clone()));
    div()
        .absolute()
        .left(0.0)
        .right(0.0)
        .top(0.0)
        .bottom(0.0)
        .flex()
        .flex_row()
        .items_center()
        .child(compact.then(|| crate::status::workspaces(&bar.name)))
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .dyn_style(|s| s.ml(bar_theme().orb_left))
                .child(orb::start_button(bar.clone())),
        )
        .child(folders::button(bar.clone()))
        .child(if compact {
            i3::active_title(bar)
        } else {
            buttons::buttons(bar)
        })
        .child(status)
}

/// Show desktop: the glass strip Windows puts past the clock, a dark line and a light one at
/// its left, lit under the pointer. Resting on it turns every window to glass (Aero Peek,
/// through the compositor); a click puts them away, and a second one brings them back.
fn show_desktop(bar: Bar) -> Div {
    let ui = Interaction::new();
    let peek: Rc<Cell<Option<Timeout>>> = Rc::default();
    let stop_peek = {
        let peek = peek.clone();
        move || {
            if let Some(t) = peek.take() {
                t.cancel();
            }
        }
    };
    let hover_stop = stop_peek.clone();
    let click_stop = stop_peek;
    let menu_bar = bar.clone();
    div()
        .relative()
        .flex_none()
        .interaction(ui)
        .dyn_style(|s| {
            let t = bar_theme();
            s.w(t.show_desktop_width).h(t.taskbar_height)
        })
        .focusable()
        .access(|a| a.role(Role::Button).label("Show the desktop"))
        .child(show(bar_is_i3, i3::desktop_glyph))
        .child(show(
            || !bar_is_i3(),
            move || {
                div()
                    .absolute()
                    .inset(0.0)
                    .child(
                        div()
                            .absolute()
                            .left(2.0)
                            .right(0.0)
                            // The 2 px left free at the desktop's side, where the bar's edge lines are.
                            .dyn_style(|s| {
                                let (top, bottom) =
                                    if bar_at_top() { (0.0, 2.0) } else { (2.0, 0.0) };
                                s.top(top).bottom(bottom)
                            })
                            .fill(move || {
                                let c = if ui.hovered() {
                                    SHOW_DESKTOP_HOT
                                } else {
                                    SHOW_DESKTOP_REST
                                };
                                vertical_gradient(&[(0.0, c[0]), (0.5, c[1]), (1.0, c[2])])
                            }),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(0.0)
                            .top(0.0)
                            .bottom(0.0)
                            .w(1.0)
                            .dyn_style(|s| s.bg(bar_theme().button_outline)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(1.0)
                            .top(0.0)
                            .bottom(0.0)
                            .w(1.0)
                            .dyn_style(|s| s.bg(bar_theme().button_rest_border)),
                    )
            },
        ))
        .on_hover(move |inside| {
            hover_stop();
            if inside {
                if settings().get_untracked().peek {
                    let wait = Duration::from_millis(untrack(|| bar_theme().peek_delay) as u64);
                    peek.set(Some(set_timeout(wait, || {
                        crate::compositor::send("peek", json!({ "on": true }));
                    })));
                }
            } else {
                crate::compositor::send("peek", json!({ "on": false }));
            }
        })
        .on_pointer_down(move |e| {
            if e.button == Some(PointerButton::Secondary) {
                e.stop_propagation();
                crate::start_menu::close();
                menu_bar.toggle_context_menu("desktop", e.rect);
            }
        })
        .on_click(move |_| {
            click_stop();
            bar.close_popups();
            show_the_desktop();
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_bar() -> Bar {
        let output = Output {
            name: "test".into(),
            ..Output::default()
        };
        let bar = Bar::new(output, memo(Vec::new));
        bar.hide_preview_when_left();
        bar
    }

    #[test]
    fn a_numbered_shortcut_uses_the_named_bars_button_order() {
        let (_, root) = create_root(|| {
            let bar = |output: &str, key: &'static str| {
                Bar::new(
                    Output {
                        name: output.into(),
                        ..Output::default()
                    },
                    memo(move || {
                        vec![WindowGroup {
                            key: key.into(),
                            name: key.into(),
                            icon: String::new(),
                            entry: None,
                            pinned: false,
                            windows: Vec::new(),
                        }]
                    }),
                )
            };
            let bars = [bar("DP-1", "editor"), bar("DP-2", "terminal")];
            assert_eq!(button_on(&bars, "DP-1", 0).unwrap().key, "editor");
            assert_eq!(button_on(&bars, "DP-2", 0).unwrap().key, "terminal");
            assert!(button_on(&bars, "DP-2", 1).is_none());
            assert!(button_on(&bars, "DP-3", 0).is_none());
        });
        root.dispose();
    }

    #[test]
    fn jump_list_invalidates_pending_hover_even_after_return() {
        let (_, root) = create_root(|| {
            let bar = test_bar();
            let old = bar.enter_button("a").unwrap();
            bar.jump_list.set(Some("a".into()));
            assert!(bar.enter_button("b").is_none());
            bar.preview_on_hover(&old, || panic!("stale anchor"));
            assert_eq!(bar.jump_list.get().as_deref(), Some("a"));
            bar.jump_list.set(None);
            bar.preview_on_hover(&old, || panic!("menu closed"));
            let new = bar.enter_button("a").unwrap();
            bar.preview_on_hover(&old, || panic!("different visit"));
            assert!(bar.preview.get().is_none());
            bar.preview_on_hover(&new, || Some(32.0));
            assert_eq!(bar.preview.get().unwrap().center, 32.0);
        });
        root.dispose();
    }

    #[test]
    fn click_switches_groups_but_hover_respects_menus() {
        let (_, root) = create_root(|| {
            let bar = test_bar();
            bar.jump_list.set(Some("a".into()));
            bar.preview_on_click("b".into(), 24.0);
            assert!(bar.jump_list.get().is_none());
            assert_eq!(bar.preview.get().unwrap().key, "b");
            let next = bar.enter_button("c").unwrap();
            bar.preview_on_hover(&next, || Some(48.0));
            bar.card_menu.set(true);
            assert!(bar.enter_button("b").is_none());
            assert_eq!(bar.preview.get().unwrap().key, "c");
            bar.card_menu.set(false);
            bar.tray_menu.set(Some("icon".into()));
            assert!(bar.preview.get().is_none());
            bar.preview_on_hover(&next, || panic!("tray menu open"));
            assert_eq!(bar.tray_menu.get().as_deref(), Some("icon"));
        });
        root.dispose();
    }
}
