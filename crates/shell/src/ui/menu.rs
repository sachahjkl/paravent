//! Popup menus in the manner of Windows 7 (QML `ContextMenu`, `MenuItemRow`), and the rows of
//! the Start menu (QML `MenuRow`).
//!
//! The menus are AntiWebUI's `menu_with`, which keeps what a menu does (where it hangs, the
//! keys, the lit row, the submenus, closing when a row is chosen or the pointer presses
//! outside), with the look of the theme: a pale band with a thin frame under the pointer.

use super::frame::popup_frame;
use super::glyph::{self, Direction};
use super::icon::{icon_box, icon_box_with_fallback};
use super::{font, heading_font, ink_asset, text_fn};
use crate::settings::{motion, settings};
use crate::theme::{Align, Scheme, Theme, away_from_bar, corner, item_radius, scheme, theme};
use anti_webui::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;

/// The room of the icon, or of the check mark in its place, at the start of a menu line.
const GUTTER: f32 = 16.0;
/// The height of a separator line's row.
const SEPARATOR_HEIGHT: f32 = 7.0;
/// The room kept at the end of a line for the arrow of a submenu.
const ARROW_ROOM: f32 = 12.0;
/// The side of the square of an arrow.
const ARROW_SIZE: f32 = 8.0;
/// How dim a line that cannot be chosen is.
const DISABLED_OPACITY: f32 = 0.45;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Item,
    Separator,
    Heading,
    Submenu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    Check(bool),
    Radio(bool),
}

/// A line of a popup menu: a choice, a separator, a heading or a submenu. Build it with the
/// constructors, then add an icon, a check mark or a pin.
#[derive(Clone)]
pub struct MenuLine {
    kind: Kind,
    label: String,
    keys: String,
    icon: String,
    icon_fallback: Option<PathBuf>,
    mark: Mark,
    enabled: bool,
    bold: bool,
    dangerous: bool,
    run: Option<Rc<dyn Fn()>>,
    lines: Rc<Vec<MenuLine>>,
    load: Option<SubmenuLoader>,
    pin: Option<(bool, Rc<dyn Fn()>)>,
}

type SubmenuLoader = Rc<dyn Fn() -> Signal<Rc<Vec<MenuLine>>>>;

impl MenuLine {
    fn new(kind: Kind, label: String) -> Self {
        Self {
            kind,
            label,
            keys: String::new(),
            icon: String::new(),
            icon_fallback: None,
            mark: Mark::None,
            enabled: true,
            bold: false,
            dangerous: false,
            run: None,
            lines: Rc::new(Vec::new()),
            load: None,
            pin: None,
        }
    }

    /// A choice: `run` runs once the menu has been told to close.
    pub fn item(label: impl Into<String>, run: impl Fn() + 'static) -> Self {
        Self {
            run: Some(Rc::new(run)),
            ..Self::new(Kind::Item, label.into())
        }
    }

    /// A line between groups.
    pub fn separator() -> Self {
        Self::new(Kind::Separator, String::new())
    }

    /// The title of a group, such as "Recent" or "Tasks": not a choice.
    pub fn heading(label: impl Into<String>) -> Self {
        Self::new(Kind::Heading, label.into())
    }

    /// A line that opens a menu of `lines` beside it, when the pointer rests on it or clicks it.
    pub fn submenu(label: impl Into<String>, lines: Vec<MenuLine>) -> Self {
        Self {
            lines: Rc::new(lines),
            ..Self::new(Kind::Submenu, label.into())
        }
    }

    pub fn lazy_submenu(
        label: impl Into<String>,
        load: impl Fn() -> Signal<Rc<Vec<MenuLine>>> + 'static,
    ) -> Self {
        Self {
            load: Some(Rc::new(load)),
            ..Self::new(Kind::Submenu, label.into())
        }
    }

    /// An icon in front of the label: a name of the icon theme, or a file.
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = icon.into();
        self
    }

    /// An icon file bundled with the shell.
    pub fn icon_file(self, file: PathBuf) -> Self {
        self.icon_with_fallback("", file)
    }

    /// Show the bundled icon until the cache finds the requested icon.
    pub fn icon_with_fallback(mut self, icon: impl Into<String>, fallback: PathBuf) -> Self {
        self.icon = icon.into();
        self.icon_fallback = Some(fallback);
        self
    }

    /// The keys that do the same, such as "Ctrl+Q", dim at the end of the line as Windows 7
    /// menus show them.
    pub fn keys(mut self, keys: impl Into<String>) -> Self {
        self.keys = keys.into();
        self
    }

    /// A check box in front of the label, ticked when `on`.
    pub fn checked(mut self, on: bool) -> Self {
        self.mark = Mark::Check(on);
        self
    }

    /// A radio button in front of the label, chosen when `on`.
    pub fn radio(mut self, on: bool) -> Self {
        self.mark = Mark::Radio(on);
        self
    }

    /// The label in bold: the default choice, what a double click does.
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// Use the theme's danger colour for the label.
    pub fn dangerous(mut self) -> Self {
        self.dangerous = true;
        self
    }

    /// `false` greys it out, and it cannot be chosen.
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    /// The pin of a jump list file at the end of the line, under the pointer: upright when
    /// `pinned`, leaning when not. Clicking it runs `toggle` and keeps the menu open.
    pub fn pin(mut self, pinned: bool, toggle: impl Fn() + 'static) -> Self {
        self.pin = Some((pinned, Rc::new(toggle)));
        self
    }

    /// It has an icon or a mark: every line then keeps that column, as Windows 7 menus do, so
    /// that the labels line up.
    fn wants_gutter(&self) -> bool {
        self.has_icon() || self.mark != Mark::None
    }

    fn has_icon(&self) -> bool {
        !self.icon.is_empty() || self.icon_fallback.is_some()
    }
}

/// A popup menu of the lines `lines` gives, while `open` says so. Choosing a line, pressing
/// outside of it, Escape and Tab call `on_close`, which is the place to change what `open`
/// reads. `lines` runs each time it opens, so the lines show the state of then. `options`
/// say where it hangs: [`bar_menu_options`] for something on the bar, or AntiWebUI's
/// `MenuOptions` (`.anchor(node)`, `.at(rect)`, `.placement(..)`, `.gap(..)`). Put what comes
/// back in the element it belongs to, as a child.
pub fn popup_menu(
    open: impl Fn() -> bool + 'static,
    on_close: impl Fn() + 'static,
    options: MenuOptions,
    lines: impl Fn() -> Vec<MenuLine> + 'static,
) -> Show {
    menu_with(open, on_close, options, move |state| {
        let shown = fade_in(state);
        move || menu_surface(state, Rc::new(lines()), shown)
    })
}

/// [`popup_menu`] that tells `on_size` the logical size of the menu (not of its submenus) each
/// time it changes, for a caller that places the menu itself.
pub fn popup_menu_sized(
    open: impl Fn() -> bool + 'static,
    on_close: impl Fn() + 'static,
    options: MenuOptions,
    lines: impl Fn() -> Vec<MenuLine> + 'static,
    on_size: impl Fn(f32, f32) + 'static,
) -> Show {
    let on_size: Rc<dyn Fn(f32, f32)> = Rc::new(on_size);
    menu_with(open, on_close, options, move |state| {
        let shown = fade_in(state);
        move || {
            let on_size = on_size.clone();
            menu_surface(state, Rc::new(lines()), shown).on_resized(move |w, h| on_size(w, h))
        }
    })
}

/// Where a menu of something on the bar hangs: from `anchor`, away from the bar, with the
/// theme's gap. As the theme is when it is called.
pub fn bar_menu_options(anchor: NodeRef) -> MenuOptions {
    MenuOptions::new()
        .anchor(anchor)
        .placement(away_from_bar(Align::Center))
        .gap(theme().popup_gap as i32)
}

/// `target` with a popup menu of `lines` where the secondary button presses it. `target` is
/// what comes back.
pub fn with_context_menu(target: Div, lines: impl Fn() -> Vec<MenuLine> + 'static) -> Div {
    let at = signal(None::<RectI>);
    target
        .on_pointer_down(move |e| {
            if e.button == Some(PointerButton::Secondary) {
                let (x, y) = (e.position.x as i32, e.position.y as i32);
                at.set(Some(RectI::new(x, y, 1, 1)));
            }
        })
        .child(popup_menu(
            move || at.with(Option::is_some),
            move || at.set(None),
            MenuOptions::new().at(at),
            lines,
        ))
}

/// The menu fades in over the theme's `menu_fade`, and goes at once.
fn fade_in(state: MenuState) -> Animated<f32> {
    let length = untrack(|| motion(theme().menu_fade));
    follow(
        move || if state.open() { 1.0f32 } else { 0.0 },
        Transition::ms(length).ease_out(),
    )
}

fn menu_surface(state: MenuState, lines: Rc<Vec<MenuLine>>, shown: Animated<f32>) -> Div {
    let gutter = lines.iter().any(MenuLine::wants_gutter);
    popup_frame()
        .px(1.0_f32)
        .dyn_style(move |s| {
            let t = theme();
            s.min_w(t.popup_min_width)
                .max_w(t.popup_max_width)
                .py(t.popup_pad_y)
                .opacity(shown.get().clamp(0.0, 1.0))
        })
        .children(
            lines
                .iter()
                .enumerate()
                .map(|(i, line)| menu_line(state, i, line, gutter))
                .collect::<Vec<_>>(),
        )
}

fn menu_line(state: MenuState, i: usize, line: &MenuLine, gutter: bool) -> View {
    match line.kind {
        Kind::Separator => div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .h(SEPARATOR_HEIGHT)
            .child(
                div()
                    .flex_1()
                    .h(1.0)
                    .dyn_style(|s| s.mx(theme().popup_pad_x / 2.0).bg(scheme().menu_divider)),
            )
            .into_view(),
        Kind::Heading => line_row(state, i, line, gutter, false).into_view(),
        Kind::Item => {
            let run = line.run.clone();
            let enabled = line.enabled;
            let choice = MenuChoice::new(move || {
                if let Some(run) = &run {
                    run();
                }
            })
            .disabled_when(move || !enabled);
            state
                .item(i, line_row(state, i, line, gutter, true), choice)
                .into_view()
        }
        Kind::Submenu => {
            let lines = line.lines.clone();
            let load = line.load.clone();
            let row = line_row(state, i, line, gutter, true);
            if !line.enabled {
                return state
                    .item(i, row, MenuChoice::default().disabled_when(|| true))
                    .into_view();
            }
            state
                .submenu(i, row, move |child| {
                    let shown = fade_in(child);
                    move || {
                        if let Some(load) = &load {
                            let loaded = load();
                            div().child(dyn_view(move || menu_surface(child, loaded.get(), shown)))
                        } else {
                            menu_surface(child, lines.clone(), shown)
                        }
                    }
                })
                .into_view()
        }
    }
}

/// A line's look: the band under the pointer (`choosable`), the mark or the icon, the label,
/// the arrow of a submenu and the pin.
fn line_row(state: MenuState, i: usize, line: &MenuLine, gutter: bool, choosable: bool) -> Div {
    let enabled = line.enabled;
    let heading = line.kind == Kind::Heading;
    let arrow = line.kind == Kind::Submenu;
    let lit = move || choosable && enabled && (state.is_lit(i) || state.is_open(i));
    let mark = line.mark;
    let has_icon = line.has_icon();
    // The row centres the padded box, so two pixels of top padding lower the text by one.
    let text_padding: f32 = if choosable && has_icon { 2.0 } else { 0.0 };
    let lead: Option<Div> = if has_icon {
        let icon = line.icon.clone();
        Some(icon_box_with_fallback(
            Rc::new(move || icon.clone()),
            line.icon_fallback.clone(),
            GUTTER,
        ))
    } else if gutter {
        Some(
            div()
                .flex_none()
                .w(GUTTER)
                .flex()
                .justify_center()
                .items_center()
                .dyn_style(|s| s.text_size(theme().font_size_small))
                .children(match mark {
                    Mark::Check(true) => Some(glyph::tick(9.0).into_view()),
                    Mark::Radio(true) => Some(text("\u{25CF}").into_view()),
                    _ => None,
                }),
        )
    } else {
        None
    };
    let words = line.label.clone();
    let bold = line.bold;
    let dangerous = line.dangerous;
    let label = div()
        .pt(text_padding)
        .flex_1()
        .min_w(0.0)
        .pr(ARROW_ROOM)
        .overflow_clip()
        .whitespace_nowrap()
        .dyn_style(move |s| {
            let t = theme();
            let c = scheme();
            let s = s.opacity(if enabled { 1.0 } else { DISABLED_OPACITY });
            if heading {
                s.font_family(heading_font())
                    .text_size(t.font_size_small)
                    .font_weight(FontWeight::BOLD)
                    .letter_spacing(t.heading_spacing)
                    .text_color(c.menu_heading)
            } else {
                let s = s
                    .font_family(font())
                    .text_size(t.font_size)
                    .text_color(if dangerous { c.danger_text } else { c.text });
                if bold {
                    s.font_weight(FontWeight::BOLD)
                } else {
                    s
                }
            }
        })
        .child(text(move || {
            if heading && theme().heading_caps {
                words.to_uppercase()
            } else {
                words.clone()
            }
        }));
    let row = div()
        .relative()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(7.0_f32)
        .mx(2.0)
        .border(1.0_f32)
        .dyn_style(move |s| {
            let t = theme();
            let c = scheme();
            // The border is there lit or not, so that nothing moves; the padding puts the
            // content where the QML row had it, `popup_pad_x` from the menu's edge.
            let s = s
                .h(t.popup_item_height)
                .pl(t.popup_pad_x - 3.0)
                .pr(t.popup_pad_x - 3.0)
                .rounded(item_radius());
            if lit() {
                s.bg(if dangerous {
                    c.danger_selection
                } else {
                    c.selection
                })
                .border_color(c.selection_border)
            } else {
                s.bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT)
            }
        })
        .children(lead)
        .child(label);
    let row = if line.keys.is_empty() {
        row
    } else {
        let keys = line.keys.clone();
        row.child(
            div()
                .pt(text_padding)
                .flex_none()
                .pr(ARROW_ROOM)
                .whitespace_nowrap()
                .dyn_style(move |s| {
                    s.font_family(font())
                        .text_size(theme().font_size)
                        .text_color(scheme().text)
                        .opacity(if enabled { 0.6 } else { DISABLED_OPACITY })
                })
                .child(text(move || keys.clone())),
        )
    };
    let row = if arrow {
        row.child(
            div()
                .flex_none()
                .dyn_style(move |s| {
                    s.text_size(theme().font_size)
                        .text_color(scheme().text)
                        .opacity(if enabled { 1.0 } else { DISABLED_OPACITY })
                })
                .child(glyph::arrow(Direction::Right, ARROW_SIZE)),
        )
    } else {
        row
    };
    match &line.pin {
        Some((pinned, toggle)) => row.child(pin_button(
            MenuRowStyle::default(),
            *pinned,
            toggle.clone(),
            lit,
        )),
        None => row,
    }
}

/// A row's description, in muted text after its label, the letters at `marks` highlighted: it
/// takes the room the label leaves, and an ellipsis ends it when it is wider than that room.
fn description(
    style: MenuRowStyle,
    selected: Memo<bool>,
    selected_text: Memo<Option<(Color, Color)>>,
    words: String,
    marks: Vec<usize>,
) -> Div {
    // AntiWebUI has no `text-overflow`: compare the text's own width with its room, both known
    // from layout, so that no text is measured here. The room is the box that holds the
    // ellipsis too, so that showing the ellipsis does not change what decides it.
    let room = signal(0.0f32);
    let width = signal(0.0f32);
    let cut = memo(move || width.get() > room.get() + 0.5);
    let words = if marks.is_empty() {
        text(words).into_view()
    } else {
        let match_text = memo(style.match_text);
        dyn_view(move || rich_text(marked_spans(&words, &marks, match_text.get()))).into_view()
    };
    div()
        .flex_1()
        .min_w(0.0)
        .flex()
        .flex_row()
        .items_center()
        .dyn_style(move |s| {
            let t = (style.theme)();
            let muted = (style.scheme)().text_muted;
            let s = s.font_family(row_font(t, false));
            if let Some((_, description)) = selected_text.get() {
                s.ml(DESCRIPTION_GAP + 4.0)
                    .text_size(t.font_size - 1.0)
                    .font_weight(FontWeight::NORMAL)
                    .text_color(if selected.get() { description } else { muted })
            } else {
                s.ml(DESCRIPTION_GAP)
                    .text_size(t.font_size)
                    .text_color(muted)
            }
        })
        .on_resized(move |w, _| room.set_if_changed(w))
        .child(
            div().flex_1().min_w(0.0).flex().overflow_clip().child(
                div()
                    .flex_none()
                    .on_resized(move |w, _| width.set_if_changed(w))
                    .child(words),
            ),
        )
        .child(show(
            move || cut.get(),
            || div().flex_none().child("\u{2026}"),
        ))
}

/// The pin at the end of a jump list line, shown while `shown` says so (the line is lit): a
/// press runs `toggle`, and goes no further than the pin.
fn pin_button(
    style: MenuRowStyle,
    pinned: bool,
    toggle: Rc<dyn Fn()>,
    shown: impl Fn() -> bool + 'static,
) -> Div {
    let ui = Interaction::new();
    div()
        .absolute()
        .right(4.0)
        .top(2.0)
        .bottom(2.0)
        .w(22.0)
        .border(1.0_f32)
        .flex()
        .items_center()
        .justify_center()
        .interaction(ui)
        .on_click(move |e| {
            e.stop_propagation();
            toggle();
        })
        .dyn_style(move |s| {
            let c = (style.scheme)();
            let s = s.rounded((style.corner)(2.0));
            let s = if ui.hovered() {
                s.bg(c.hover).border_color(c.selection_border)
            } else {
                s.bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT)
            };
            if shown() || ui.hovered() {
                s
            } else {
                s.hidden()
            }
        })
        .child(
            img(move || ink_asset(if pinned { "pin-on.svg" } else { "pin.svg" }))
                .size(14.0)
                .object_fit(ObjectFit::Contain),
        )
}

/// What a Start menu row looks like besides its icon and label.
#[derive(Clone, Default)]
pub struct RowLook {
    /// Pinned programs and "All Programs" are set in bold, as on Windows.
    pub bold: bool,
    /// A section title: smaller, in `menu_heading`, not lit under the pointer.
    pub heading: bool,
    /// The program has a jump list: an arrow at the end.
    pub arrow: bool,
    /// An arrow beside the name: before it when it points left ("Back"), after it otherwise
    /// ("All Programs").
    pub name_arrow: Option<Direction>,
    /// Extra room at the start, for the programs inside a folder.
    pub indent: f32,
    /// On the places pane: the label in `places_text`.
    pub places: bool,
    /// The pin of a jump list file: pinned or not, and what clicking it does.
    pub pin: Option<(bool, Rc<dyn Fn()>)>,
    /// The letters of the label a search matched (indices in characters): highlighted, as a
    /// highlighter pen would, in [`MATCH`] behind [`MATCH_TEXT`].
    pub marks: Vec<usize>,
    /// What the row's thing is, in muted text after the label; it gives way to the label and
    /// ends with an ellipsis when it has no room. Empty: none.
    pub description: String,
    /// The letters of the description a search matched, highlighted as `marks` are.
    pub description_marks: Vec<usize>,
}

/// The room between a row's label and its description.
const DESCRIPTION_GAP: f32 = 10.0;

/// The highlight behind the letters a search matched: a warm yellow, and dark letters on it, so
/// that it reads on the light rows of Aero and on the dark ones of Kernel alike.
pub const MATCH: Color = rgb(0xffd54a);
pub const MATCH_TEXT: Color = rgb(0x1f1a05);

/// `label` with the letters at `marks` (indices in characters, sorted) highlighted, as the
/// search results show what matched.
pub fn marked_text(label: &str, marks: &[usize]) -> RichText {
    rich_text(marked_spans(label, marks, None))
}

/// `label` as spans: the letters at `marks` highlighted, the rest plain.
fn marked_spans(label: &str, marks: &[usize], match_text: Option<Color>) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut run = String::new();
    let mut run_marked = false;
    let flush = |spans: &mut Vec<Span>, run: &mut String, marked: bool| {
        if run.is_empty() {
            return;
        }
        let text = std::mem::take(run);
        let value = span(text);
        spans.push(if !marked {
            value
        } else if let Some(color) = match_text {
            value.text_color(color)
        } else {
            value.bg(MATCH).text_color(MATCH_TEXT).rounded(2.0_f32)
        });
    };
    for (i, c) in label.chars().enumerate() {
        let marked = marks.binary_search(&i).is_ok();
        if marked != run_marked {
            flush(&mut spans, &mut run, run_marked);
            run_marked = marked;
        }
        run.push(c);
    }
    flush(&mut spans, &mut run, run_marked);
    spans
}

#[derive(Clone, Copy)]
pub(crate) struct MenuRowStyle {
    pub theme: fn() -> Theme,
    pub scheme: fn() -> Scheme,
    pub corner: fn(f32) -> f32,
    /// Selection colours for the name and description. These styles use a separate hover fill.
    pub selected_text: fn() -> Option<(Color, Color)>,
    pub match_text: fn() -> Option<Color>,
}

impl Default for MenuRowStyle {
    fn default() -> Self {
        Self {
            theme,
            scheme,
            corner,
            selected_text: || None,
            match_text: || None,
        }
    }
}

fn row_font(t: Theme, heading: bool) -> FontFamily {
    let names = if heading {
        format!(
            "{}, {}, {}",
            t.heading_family, t.font_family, t.font_fallback
        )
    } else {
        format!("{}, {}", t.font_family, t.font_fallback)
    };
    FontFamily(names.into())
}

/// A row with an icon and label, lit under the pointer or while `selected` says so.
/// Its height and icon size follow the "large icons" setting.
pub fn menu_row(
    icon: impl IntoTextSource,
    label: impl IntoTextSource,
    look: RowLook,
    selected: impl Fn() -> bool + 'static,
) -> Div {
    menu_row_with(MenuRowStyle::default(), icon, label, look, selected)
}

pub(crate) fn menu_row_with(
    style: MenuRowStyle,
    icon: impl IntoTextSource,
    label: impl IntoTextSource,
    look: RowLook,
    selected: impl Fn() -> bool + 'static,
) -> Div {
    let ui = Interaction::new();
    let heading = look.heading;
    let selected = memo(move || !heading && selected());
    let selected_text = memo(style.selected_text);
    let match_text = memo(style.match_text);
    let name_color = move |normal| {
        if selected.get()
            && let Some((name, _)) = selected_text.get()
        {
            name
        } else {
            normal
        }
    };
    let icon = text_fn(icon);
    let large = memo(|| settings().with(|s| s.start_menu_large_icons));
    let icon = dyn_view(move || {
        let t = (style.theme)();
        let size = if large.get() {
            t.menu_icon_size
        } else {
            t.menu_icon_size_small
        };
        icon_box(icon.clone(), size)
    });
    let words = text_fn(label);
    let (bold, places) = (look.bold, look.places);
    let marks = look.marks.clone();
    let arrow_before = look.name_arrow.filter(|d| *d == Direction::Left);
    let arrow_after = look.name_arrow.filter(|d| *d != Direction::Left);
    let name = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(6.0_f32)
        .children(arrow_before.map(|d| glyph::arrow(d, ARROW_SIZE)))
        .dyn_style(move |s| {
            let t = (style.theme)();
            let c = (style.scheme)();
            let s = if bold || heading {
                s.font_weight(FontWeight::BOLD)
            } else if selected_text.get().is_some() {
                s.font_weight(FontWeight::SEMIBOLD)
            } else {
                s
            };
            if heading {
                s.font_family(row_font(t, true))
                    .text_size(t.font_size_small)
                    .letter_spacing(t.heading_spacing)
                    .text_color(c.menu_heading)
            } else {
                s.font_family(row_font(t, false))
                    .text_size(t.font_size)
                    .text_color(name_color(if places { c.places_text } else { c.text }))
            }
        })
        .child(dyn_view(move || {
            let now = words();
            if !marks.is_empty() {
                return rich_text(marked_spans(&now, &marks, match_text.get())).into_view();
            }
            text(if heading && (style.theme)().heading_caps {
                now.to_uppercase()
            } else {
                now
            })
            .into_view()
        }))
        .children(arrow_after.map(|d| glyph::arrow(d, ARROW_SIZE)));
    // The name keeps its width: only a name wider than the row alone is clipped.
    let label = div()
        .flex_1()
        .min_w(0.0)
        .flex()
        .flex_row()
        .items_center()
        .overflow_clip()
        .whitespace_nowrap()
        .child(name);
    let label = if look.description.is_empty() {
        label
    } else {
        label.child(description(
            style,
            selected,
            selected_text,
            look.description,
            look.description_marks,
        ))
    };
    let row = div()
        .relative()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(8.0_f32)
        .border(1.0_f32)
        .pl(5.0 + look.indent)
        .pr(5.0_f32)
        .select_none()
        .interaction(ui)
        .dyn_style(move |s| {
            let t = (style.theme)();
            let c = (style.scheme)();
            let height = if large.get() {
                t.menu_row_height
            } else {
                t.menu_row_height_small
            };
            let s = s.h(height).rounded((style.corner)(3.0));
            let hovered = !heading && ui.hovered();
            if hovered && !selected.get() && selected_text.get().is_some() {
                s.bg(c.hover).border_color(Color::TRANSPARENT)
            } else if selected.get() || hovered {
                s.bg(c.selection).border_color(c.selection_border)
            } else {
                s.bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT)
            }
        })
        .child(icon)
        .child(label);
    let row = if look.arrow {
        row.child(
            div()
                .flex_none()
                .dyn_style(move |s| {
                    s.text_size((style.theme)().font_size)
                        .text_color(name_color((style.scheme)().text_muted))
                })
                .child(glyph::arrow(Direction::Right, ARROW_SIZE)),
        )
    } else {
        row
    };
    match look.pin {
        Some((pinned, toggle)) => {
            row.child(pin_button(style, pinned, toggle, move || ui.hovered()))
        }
        None => row,
    }
}
