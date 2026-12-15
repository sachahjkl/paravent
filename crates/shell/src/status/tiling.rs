use super::{Panel, bar_cell, close, icon_width, is_open, small_text, toggle};
use crate::compositor::{active_workspace, layout_mode, select_workspace};
use crate::settings::set_tiling;
use crate::theme::{Align, away_from_bar, theme};
use crate::ui::{MenuLine, bar_menu_options, popup_menu, shell_tooltip};
use anti_webui::prelude::*;

pub(super) fn icon(output: &str) -> Div {
    let active_output = output.to_owned();
    let click_output = active_output.clone();
    let menu_output = active_output.clone();
    let access_output = active_output.clone();
    let anchor = node_ref();
    let button = bar_cell(icon_width, 2.0, move || {
        is_open(&active_output, Panel::Tiling)
    })
    .node_ref(anchor)
    .focusable()
    .access(move |a| {
        let label = match (layout_mode(), active_workspace()) {
            (true, Some(index)) => format!("Window layout: Tiling, workspace {}", index + 1),
            _ => format!("Window layout: {}", mode_name()),
        };
        a.role(Role::Button)
            .label(label)
            .expanded(is_open(&access_output, Panel::Tiling))
    })
    .on_click(move |_| toggle(&click_output, Panel::Tiling))
    .child(
        div()
            .flex()
            .items_center()
            .gap(4.0_f32)
            .px(4.0_f32)
            .pointer_events_none()
            .child(dyn_view(|| layout_icon(layout_mode())))
            .child(show(
                || layout_mode() && active_workspace().is_some(),
                || {
                    small_text(
                        || active_workspace().map_or_else(String::new, |n| (n + 1).to_string()),
                        || theme().text_on_glass,
                    )
                },
            )),
    )
    .child(popup_menu(
        move || is_open(&menu_output, Panel::Tiling),
        || close(Panel::Tiling),
        untrack(|| bar_menu_options(anchor)),
        menu_lines,
    ));
    shell_tooltip(button, untrack(|| away_from_bar(Align::Center)), || {
        mode_name().to_owned()
    })
}

fn mode_name() -> &'static str {
    if layout_mode() { "Tiling" } else { "Desktop" }
}

fn layout_icon(tiling: bool) -> Svg {
    let path = if tiling {
        "M1.5 2.5 H14.5 V13.5 H1.5 Z M8.5 2.5 V13.5 M8.5 8 H14.5"
    } else {
        "M1.5 5.5 V1.5 H10.5 V4.5 M4.5 11.5 H1.5 V5.5 H4.5 M4.5 4.5 H14.5 V14.5 H4.5 Z M4.5 8 H14.5"
    };
    svg()
        .view_box(0.0, 0.0, 16.0, 16.0)
        .flex_none()
        .dyn_style(|s| {
            s.size(theme().tray_icon_size)
                .text_color(theme().text_on_glass)
        })
        .child(
            svg::path(path)
                .fill_none()
                .stroke(SvgPaint::CurrentColor)
                .stroke_width(1.0_f32)
                .line_join(LineJoin::Round),
        )
}

fn menu_lines() -> Vec<MenuLine> {
    let tiling = layout_mode();
    let active = active_workspace();
    let mut lines = vec![
        MenuLine::item("Desktop", || set_tiling(false)).radio(!tiling),
        MenuLine::item("Tiling", || set_tiling(true)).radio(tiling),
        MenuLine::separator(),
        MenuLine::heading("Workspaces"),
    ];
    for index in 0..4 {
        let line = MenuLine::item(format!("Workspace {}", index + 1), move || {
            select_workspace(index);
        })
        .radio(active == Some(index))
        .enabled(active.is_some());
        lines.push(if tiling {
            line.keys(format!("Super+{}", index + 1))
        } else {
            line
        });
    }
    lines.extend([
        MenuLine::separator(),
        MenuLine::item("Window placement settings", || {
            crate::control_panel::open_page("placement");
        }),
        MenuLine::item("Animation settings", || {
            crate::control_panel::open_page("ease");
        }),
    ]);
    lines
}
