//! The compositor frames the Control Panel. Home and search use its full width.
//! On a settings page the sidebar exposes one category at a time.
//!
//! Everything here is kept in the settings, except the light or dark choice, which is the
//! system's own and is read by every program.
//!
//! `paravent-shell msg controlpanel open`, `openPage <page>` and `close` drive it.

mod appearance;
pub mod home;
pub mod pages_a;
pub mod pages_b;
pub mod picture_chooser;
pub mod state;
mod tools;

use crate::theme::{field_radius, scheme, theme};
use crate::ui::glyph::{self, Direction};
use crate::ui::{
    MenuLine, desktop_icon, font, popup_menu, section_title_with, themed_scroll_gutter,
    vertical_gradient,
};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::outputs;

/// The window's title. The taskbar knows the Control Panel's window by it.
pub const TITLE: &str = "Control Panel";
/// The window's size when it first opens, in logical pixels: wide enough for the home page's two
/// columns (see `src/md/features/control-panel.md`).
const WIDTH: i32 = 1000;
const HEIGHT: i32 = 680;
/// The smallest the user can make it.
const MIN_WIDTH: i32 = 640;
const MIN_HEIGHT: i32 = 420;
/// The most of the main screen it takes when it opens: of its width, and of its height less
/// the taskbar.
const MOST_OF_WIDTH: f32 = 0.9;
const MOST_OF_HEIGHT: f32 = 0.85;
/// The toolbar shares the page background so it does not look like a second caption.
const BAR_HEIGHT: f32 = 48.0;
/// The width of the pane of links.
const SIDE_WIDTH: f32 = 230.0;
const SEARCH_MAX_WIDTH: f32 = 280.0;
/// The height of the path and the search box.
const FIELD_HEIGHT: f32 = 30.0;
/// The room around a page.
const PAGE_PAD_X: f32 = 28.0;
const PAGE_PAD_TOP: f32 = 16.0;
const PAGE_PAD_BOTTOM: f32 = 26.0;

/// Answers the `controlpanel` commands. Call once, from the shell's root.
pub fn install() {
    crate::ipc::handle("controlpanel", |function, args| match function {
        "open" => {
            open();
            Ok(String::new())
        }
        "openPage" => {
            open_page(args.first().map(String::as_str).unwrap_or(""));
            Ok(String::new())
        }
        "close" => {
            close();
            Ok(String::new())
        }
        _ => Err(format!("no function {function}")),
    });
}

/// Opens the Control Panel on its home page.
pub fn open() {
    open_page("");
}

/// Opens the Control Panel on `page` ("appearance", "background", ...; "" for the home page).
/// When it is open already, it goes to that page.
pub fn open_page(page: &str) {
    if state::window().is_some() {
        state::go(page);
        return;
    }
    state::open_at(page);
    let (width, height) = untrack(open_size);
    let options = WindowOptions::new()
        .title(TITLE)
        .size(width, height)
        .min_size(MIN_WIDTH, MIN_HEIGHT)
        .top_level()
        .background(untrack(|| scheme().page));
    state::set_window(Some(open_window(options, window_view)));
}

/// The size the window opens at: the last one of this session, else the first one, kept within
/// the main screen.
fn open_size() -> (i32, i32) {
    let wanted = state::kept_size().unwrap_or((WIDTH, HEIGHT));
    let primary = crate::desktop::primary_output_name();
    let screen = outputs()
        .into_iter()
        .find(|o| o.name == primary)
        .map(|o| (o.logical_size.width, o.logical_size.height));
    match screen {
        Some(screen) => fit(wanted, screen, crate::theme::bar_theme().taskbar_height),
        None => wanted,
    }
}

/// `wanted`, no larger than the room of a screen of `screen` with a taskbar of `taskbar`, and
/// no smaller than the minimum size.
fn fit(wanted: (i32, i32), screen: (i32, i32), taskbar: f32) -> (i32, i32) {
    let most_width = (screen.0 as f32 * MOST_OF_WIDTH) as i32;
    let most_height = ((screen.1 as f32 - taskbar) * MOST_OF_HEIGHT) as i32;
    (
        wanted.0.min(most_width).max(MIN_WIDTH),
        wanted.1.min(most_height).max(MIN_HEIGHT),
    )
}

/// Closes the Control Panel.
pub fn close() {
    if let Some(window) = state::window() {
        window.close();
    }
    state::set_window(None);
    state::reset_navigation();
}

// ----- the page styles, for every page ----------------------------------------------------------

/// A page's title, in the page heading colour, 8 px over the text.
pub fn heading(label: impl Into<String>) -> Div {
    heading_text(label.into())
}

/// [`heading`], with text that can change.
pub fn heading_text(label: impl IntoTextSource) -> Div {
    div()
        .dyn_style(|s| {
            s.font_family(font())
                .text_size(theme().font_size + 8.0)
                .text_color(scheme().page_heading)
        })
        .child(text(label))
}

/// The title of a part of a page: the theme's section title in the page heading colour, 2 px
/// over the text, with room above it.
pub fn sub_heading(label: impl Into<String>) -> Div {
    section_title_with(label.into(), || scheme().page_heading)
        .pt(10.0_f32)
        .dyn_style(|s| s.text_size(theme().font_size + 2.0))
}

/// A line of explanation, in the muted text colour. It wraps.
pub fn note(label: impl Into<String>) -> Div {
    note_text(label.into())
}

/// [`note`], with text that can change.
pub fn note_text(label: impl IntoTextSource) -> Div {
    note_box().child(text(label))
}

/// A box in the look of [`note_text`], for what is more than one text.
pub fn note_box() -> Div {
    div().dyn_style(|s| {
        s.font_family(font())
            .text_size(theme().font_size)
            .text_color(scheme().text_muted)
    })
}

// ----- the window ----------------------------------------------------------------------------

fn window_view() -> Div {
    let owner = current_window();
    on_cleanup(move || {
        // A new IPC request can reopen the panel before the old window finishes closing.
        if state::window().is_some_and(|window| window != owner) {
            return;
        }
        state::set_window(None);
        state::reset_navigation();
    });
    let shown = memo(state::shown_page);
    let content = div()
        .flex_1()
        .min_w(0.0)
        .min_h(0.0)
        .flex()
        .flex_col()
        // Built again for each page, so that each page shows from its top.
        .child(dyn_view(move || {
            let key = shown.get();
            // The gutter keeps the page's width when the bar comes or goes: the home page's
            // columns follow that width.
            state::page_scroll(
                div()
                    .flex()
                    .flex_col()
                    .px(PAGE_PAD_X)
                    .pt(PAGE_PAD_TOP)
                    .pb(PAGE_PAD_BOTTOM)
                    .child(untrack(|| page_view(key))),
            )
            .flex_1()
            .min_h(0.0)
        }));
    let search = node_ref();
    let panel = node_ref();
    request_frame(move |_| panel.focus());
    div()
        .w_full()
        .h_full()
        .focusable()
        .node_ref(panel)
        .on_key_down(move |e| {
            match &e.key {
                Key::Named(NamedKey::ArrowLeft) if e.modifiers.alt => state::back(),
                Key::Named(NamedKey::ArrowRight) if e.modifiers.alt => state::forward(),
                Key::Character(key) if e.modifiers.ctrl && key.eq_ignore_ascii_case("f") => {
                    request_frame(move |_| search.focus());
                }
                _ => return,
            }
            e.prevent_default();
        })
        .flex()
        .flex_col()
        .on_resized(|w, h| state::keep_size((w.round() as i32, h.round() as i32)))
        .dyn_style(|s| {
            let c = scheme();
            s.bg(c.page)
                .font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text)
        })
        .child(address_bar(search, shown))
        .child(
            div()
                .flex_1()
                .min_h(0.0)
                .flex()
                .flex_row()
                .child(show(
                    move || !matches!(shown.get(), "home" | "search"),
                    side_pane,
                ))
                .child(content),
        )
}

fn page_view(key: &str) -> View {
    match key {
        "search" => home::search_page().into_view(),
        "appearance" => pages_a::appearance_page().into_view(),
        "background" => pages_a::background_page().into_view(),
        "lockscreen" => pages_a::lock_page().into_view(),
        "account" => pages_a::account_page().into_view(),
        "taskbar" => pages_a::taskbar_page().into_view(),
        "notifications" => pages_a::notifications_page().into_view(),
        "clock" => pages_b::date_time_page().into_view(),
        "ease" => pages_b::ease_page().into_view(),
        "startup" => pages_b::startup_page().into_view(),
        "defaults" => pages_b::default_programs_page().into_view(),
        "sound" => pages_b::sound_page().into_view(),
        "devices" => pages_b::devices_page().into_view(),
        "tasks" => tools::processes::page().into_view(),
        "fonts" => tools::page(tools::Tool::Fonts).into_view(),
        "certificates" => tools::page(tools::Tool::Certificates).into_view(),
        "maintenance" => tools::maintenance::page().into_view(),
        "input" => pages_a::input_page().into_view(),
        "files" => pages_a::files_page().into_view(),
        "placement" => pages_a::placement_page().into_view(),
        "gadgets" => pages_a::gadgets_page().into_view(),
        "bluetooth" => crate::status::bluetooth_page().into_view(),
        "network" => pages_b::network_page().into_view(),
        "display" => pages_b::display_page().into_view(),
        "about" => pages_b::about_page().into_view(),
        _ => home::home_page().into_view(),
    }
}

/// The gradient of the pane of links.
fn side_fill() -> ShaderPaint {
    let c = scheme();
    vertical_gradient(&[(0.0, c.side_top), (1.0, c.side_bottom)])
}

fn symbol(path: &'static str, size: f32) -> Svg {
    svg()
        .view_box(0.0, 0.0, 24.0, 24.0)
        .flex_none()
        .w(size)
        .h(size)
        .child(
            svg::path(path)
                .fill_none()
                .stroke(SvgPaint::CurrentColor)
                .stroke_width(1.8_f32)
                .line_cap(LineCap::Round)
                .line_join(LineJoin::Round),
        )
}

fn chevron() -> Svg {
    symbol("M9 5L16 12L9 19", 12.0)
}

fn nav_button(label: &'static str, path: &'static str, enabled: fn() -> bool, action: fn()) -> Div {
    let ui = Interaction::new();
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .size(32.0)
        .select_none()
        .focusable()
        .interaction(ui)
        .access(move |a| a.role(Role::Button).label(label))
        .on_click(move |_| {
            if enabled() {
                action();
            }
        })
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.rounded(field_radius()).text_color(c.text);
            if !enabled() {
                s.opacity(0.35_f32)
            } else if ui.hovered() || ui.focus_visible() {
                s.bg(c.selection).cursor(CursorIcon::Pointer)
            } else {
                s.cursor(CursorIcon::Pointer)
            }
        })
        .child(symbol(path, 19.0))
}

fn address_bar(search: NodeRef, shown: Memo<&'static str>) -> Div {
    div()
        .flex()
        .flex_none()
        .flex_row()
        .items_center()
        .h(BAR_HEIGHT)
        .px(12.0_f32)
        .gap(4.0_f32)
        .child(nav_button(
            "Back",
            "M20 12H4 M11 5L4 12L11 19",
            state::can_back,
            state::back,
        ))
        .child(nav_button(
            "Forward",
            "M4 12H20 M13 5L20 12L13 19",
            state::can_forward,
            state::forward,
        ))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .flex()
                .flex_row()
                .items_center()
                .h(FIELD_HEIGHT)
                .border(1.0_f32)
                .select_none()
                .dyn_style(|s| {
                    let c = scheme();
                    s.rounded(field_radius())
                        .bg(c.field)
                        .border_color(c.field_border)
                })
                .child(
                    nav_button(
                        "Home",
                        "M2 11L12 3L22 11 M5 9V21H10V14H14V21H19V9",
                        || state::shown_page() != "home",
                        || state::go("home"),
                    )
                    .h(FIELD_HEIGHT - 2.0),
                )
                .child(dyn_view(move || breadcrumb(shown.get()))),
        )
        .child(search_box(search))
}

fn breadcrumb(key: &'static str) -> Div {
    let row = div()
        .flex_1()
        .min_w(0.0)
        .flex()
        .flex_row()
        .items_center()
        .gap(4.0_f32)
        .pr(6.0_f32);
    if key == "home" {
        return row;
    }

    let row = row.child(chevron());
    if key == "search" {
        return row.child("Search");
    }

    let page = state::page_info(key);
    let category = state::category_info(page.category).expect("a settings page has a category");
    row.child(category_menu(category, key))
        .child(chevron())
        .child(
            div()
                .min_w(0.0)
                .overflow_clip()
                .dyn_style(|mut s| {
                    s.white_space = Some(WhiteSpace::Pre);
                    s
                })
                .child(page.title),
        )
}

fn category_menu(category: &'static state::Category, current: &'static str) -> Div {
    let anchor = node_ref();
    let open = signal(false);
    let ui = Interaction::new();
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(4.0_f32)
        .px(4.0_f32)
        .h(FIELD_HEIGHT - 4.0)
        .cursor(CursorIcon::Pointer)
        .focusable()
        .node_ref(anchor)
        .interaction(ui)
        .access(move |a| {
            a.role(Role::Button)
                .label(category.name)
                .expanded(open.get())
        })
        .on_click(move |_| open.set(true))
        .dyn_style(move |s| {
            let s = s.rounded(field_radius());
            if open.get() || ui.hovered() || ui.focus_visible() {
                s.bg(scheme().selection)
            } else {
                s
            }
        })
        .child(category.name)
        .child(glyph::arrow(Direction::Down, 8.0))
        .child(popup_menu(
            move || open.get(),
            move || {
                open.set(false);
                anchor.focus();
            },
            MenuOptions::new()
                .anchor(anchor)
                .placement(Placement::BelowStart),
            move || {
                category
                    .pages
                    .iter()
                    .map(|&(key, label)| {
                        MenuLine::item(label, move || state::go(key)).radio(key == current)
                    })
                    .collect()
            },
        ))
}

/// Typing replaces the page with the tasks it finds (`state::search`).
/// Enter goes to the first; Escape empties it.
fn search_box(search: NodeRef) -> Div {
    let query = state::query();
    let focused = signal(false);
    let input = text_input()
        .value(query)
        .node_ref(search)
        .on_input(state::set_query)
        .placeholder("Search settings")
        .flex_1()
        .min_w(0.0)
        .on_focus_change(move |on| focused.set(on))
        .on_submit(|typed| {
            if let Some(found) = state::search(typed).first() {
                state::go(found.task.page);
            }
        })
        .on_key_down(move |e| {
            if e.key == Key::Named(NamedKey::Escape) {
                state::set_query("");
                e.prevent_default();
            }
        })
        .dyn_style(|s| {
            let c = scheme();
            s.font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text)
                .caret_color(c.text)
        });
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .h(FIELD_HEIGHT)
        .w(Length::Percent(30.0))
        .max_w(SEARCH_MAX_WIDTH)
        .border(1.0_f32)
        .overflow_clip()
        .gap(4.0_f32)
        .pl(6.0_f32)
        .pr(6.0_f32)
        .dyn_style(move |s| {
            let c = scheme();
            s.rounded(field_radius())
                .bg(c.field)
                .border_color(if focused.get() {
                    c.field_focus
                } else {
                    c.field_border
                })
        })
        .child(symbol(
            "M17 10a7 7 0 1 1-14 0a7 7 0 1 1 14 0 M15 15L21 21",
            17.0,
        ))
        .child(input)
        .child(show(
            move || query.with(|q| !q.is_empty()),
            move || {
                div()
                    .flex_none()
                    .cursor(CursorIcon::Pointer)
                    .access(|a| a.role(Role::Button).label("Clear search"))
                    .on_click(move |_| {
                        state::set_query("");
                        search.focus();
                    })
                    .child(glyph::cross(14.0))
            },
        ))
}

// ----- the pane of links -----------------------------------------------------------------------

/// Expand only one category, without navigating to a page on the user's behalf.
fn side_pane() -> Div {
    let expanded = signal(untrack(|| state::page_info(state::page()).category));
    effect(move || {
        expanded.set_if_changed(state::page_info(state::page()).category);
    });
    let groups =
        div()
            .flex()
            .flex_col()
            .p(8.0_f32)
            .gap(3.0_f32)
            .children(state::CATEGORIES.iter().map(move |category| {
                let name = category.name;
                let ui = Interaction::new();
                let title = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(9.0_f32)
                    .px(9.0_f32)
                    .py(10.0_f32)
                    .cursor(CursorIcon::Pointer)
                    .focusable()
                    .interaction(ui)
                    .select_none()
                    .access(move |a| a.role(Role::Button).label(name))
                    .on_click(move |_| {
                        expanded.set(if expanded.get_untracked() == name {
                            ""
                        } else {
                            name
                        })
                    })
                    .dyn_style(move |s| {
                        let s = s.rounded(field_radius());
                        if ui.hovered() || ui.focus_visible() {
                            s.bg(scheme().selection)
                        } else {
                            s
                        }
                    })
                    .child(desktop_icon(category.icon, 20.0))
                    .child(div().flex_1().min_w(0.0).child(name))
                    .child(dyn_view(move || {
                        glyph::arrow(
                            if expanded.get() == name {
                                Direction::Down
                            } else {
                                Direction::Right
                            },
                            9.0,
                        )
                    }));
                div().flex_none().flex().flex_col().child(title).child(show(
                    move || expanded.get() == name,
                    move || {
                        div().flex().flex_col().gap(2.0_f32).pb(6.0_f32).children(
                            category
                                .pages
                                .iter()
                                .map(|&(key, label)| page_link(key, label)),
                        )
                    },
                ))
            }));
    themed_scroll_gutter(groups)
        .flex_none()
        .w(SIDE_WIDTH)
        .min_h(0.0)
        .fill(side_fill)
}

fn page_link(key: &'static str, label: &'static str) -> Div {
    let ui = Interaction::new();
    div()
        .flex_none()
        .pl(37.0_f32)
        .pr(6.0_f32)
        .py(7.0_f32)
        .focusable()
        .interaction(ui)
        .select_none()
        .cursor(CursorIcon::Pointer)
        .access(move |a| a.role(Role::Link).label(label))
        .on_click(move |_| state::go(key))
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.rounded(field_radius());
            if state::page() == key {
                s.bg(c.selection).font_weight(FontWeight::BOLD)
            } else if ui.hovered() || ui.focus_visible() {
                s.bg(c.hover).underline()
            } else {
                s
            }
        })
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anti_webui::core::Ui;
    use anti_webui::core::event::WindowEvent;
    use anti_webui::core::geometry::{Scale, SizeI};
    use anti_webui::core::tree::with_doc;

    #[test]
    fn the_search_field_fits_at_the_minimum_width() {
        let search = node_ref();
        let mut ui = Ui::new(move || address_bar(search, memo(state::shown_page)).w_full());
        ui.handle_event(WindowEvent::Resized {
            size: SizeI::new(MIN_WIDTH, MIN_HEIGHT),
            scale: Scale::ONE,
        });
        state::open_at("input");
        for query in ["", "keyboard"] {
            state::set_query(query);
            ui.update();
            with_doc(|doc| {
                let input = doc.get(search.get().unwrap()).unwrap();
                let field = doc.get(input.parent.unwrap()).unwrap().abs;
                assert!(field.x + field.width <= MIN_WIDTH - 12);
                assert!(input.abs.width >= 128, "search input: {:?}", input.abs);
            });
        }
        state::reset_navigation();
    }

    #[test]
    fn the_first_size_fits_a_large_screen_whole() {
        // 3840 × 2160 at 1.875.
        assert_eq!(fit((WIDTH, HEIGHT), (2048, 1152), 40.0), (WIDTH, HEIGHT));
    }

    #[test]
    fn the_first_size_shrinks_to_a_small_screen() {
        assert_eq!(fit((WIDTH, HEIGHT), (1024, 768), 40.0), (921, 618));
    }

    #[test]
    fn the_size_never_goes_below_the_minimum() {
        assert_eq!(
            fit((WIDTH, HEIGHT), (640, 480), 40.0),
            (MIN_WIDTH, MIN_HEIGHT)
        );
    }
}
