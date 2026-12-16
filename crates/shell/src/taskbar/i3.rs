use super::{Bar, jump_list};
use crate::apps::{activate_group, title_of};
use crate::theme::bar_theme;
use crate::ui::MenuLine;
use anti_webui::prelude::*;

/// The title takes the space between the workspace buttons and the status area.
pub(super) fn active_title(bar: Bar) -> Div {
    let groups = bar.groups;
    let active = memo(move || {
        groups.with(|groups| {
            groups
                .iter()
                .flat_map(|group| &group.windows)
                .find(|window| window.activated && !window.minimized)
                .map(title_of)
        })
    });
    let menu = bar.clone();
    div()
        .flex_1()
        .min_w(0.0)
        .flex()
        .items_center()
        .overflow_clip()
        .whitespace_nowrap()
        .px(8.0_f32)
        .dyn_style(|s| s.h(bar_theme().taskbar_height))
        .focusable()
        .access(|a| a.role(Role::Button).label("Open window list"))
        .on_pointer_down(move |e| {
            if e.button == Some(PointerButton::Secondary) && active.with(Option::is_some) {
                e.stop_propagation();
                crate::start_menu::close();
                let at = RectI::new(e.position.x as i32, e.rect.y, 1, e.rect.height);
                menu.toggle_context_menu("active-window", at);
            }
        })
        .on_click(move |e| {
            let at = RectI::new(e.position.x as i32, e.rect.y, 1, e.rect.height);
            bar.toggle_context_menu("windows", at);
        })
        .child(crate::status::bar_text(move || {
            active.get().unwrap_or_default()
        }))
}

/// Keep access to pinned programs and minimized windows without a second row of buttons.
pub(super) fn window_lines(bar: &Bar) -> Vec<MenuLine> {
    let mut lines = Vec::new();
    for group in untrack(|| bar.groups.get()) {
        if group.windows.is_empty() {
            let name = group.name.clone();
            let icon = group.icon.clone();
            lines.push(MenuLine::item(name, move || activate_group(&group)).icon(icon));
            continue;
        }
        for window in group.windows {
            let active = window.activated && !window.minimized;
            lines.push(
                MenuLine::item(title_of(&window), move || {
                    let _ = window.activate();
                })
                .radio(active)
                .icon(&group.icon),
            );
        }
    }
    if lines.is_empty() {
        lines.push(MenuLine::heading("No windows"));
    }
    lines
}

pub(super) fn active_window_lines(bar: &Bar) -> Vec<MenuLine> {
    untrack(|| bar.groups.get())
        .iter()
        .find(|group| crate::apps::group_is_current(group))
        .map(jump_list::lines)
        .unwrap_or_default()
}

pub(super) fn desktop_glyph() -> Div {
    div()
        .absolute()
        .inset(0.0)
        .flex()
        .items_center()
        .justify_center()
        .pointer_events_none()
        .child(
            svg()
                .view_box(0.0, 0.0, 16.0, 16.0)
                .dyn_style(|s| {
                    let t = bar_theme();
                    s.size(t.tray_icon_size).text_color(t.text_on_glass)
                })
                .child(
                    svg::path("M1.5 2.5 H14.5 V11.5 H1.5 Z M8 11.5 V14 M5.5 14 H10.5")
                        .fill_none()
                        .stroke(SvgPaint::CurrentColor)
                        .stroke_width(1.0_f32),
                ),
        )
}
