use super::{Panel, bar_cell, bar_text, close, icon_width, is_open, toggle};
use crate::compositor::{
    WORKSPACE_COUNT, active_workspace, layout_mode, occupied_workspaces, select_workspace, send,
};
use crate::settings::set_tiling;
use crate::theme::{bar_at_top, bar_is_i3, bar_scheme, bar_theme};
use crate::ui::{MenuLine, bar_menu_options, popup_menu, wheel_steps};
use anti_webui::prelude::*;
use serde_json::json;
use std::cell::Cell;

const WORKSPACE_DIGIT_WIDTH: f32 = 18.0;
const WORKSPACE_DOUBLE_DIGIT_WIDTH: f32 = 24.0;

pub(super) fn controls(output: &str) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .child(show(
            || layout_mode() && !bar_is_i3(),
            || workspace_strip(false),
        ))
        .child(mode_button(output))
}

pub(crate) fn workspaces() -> Div {
    workspace_strip(true)
}

fn workspace_strip(compact: bool) -> Div {
    let rest = Cell::new(0.0);
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .on_scroll(move |event| {
            let steps = wheel_steps(event, &rest) % WORKSPACE_COUNT as i32;
            if steps != 0 {
                event.stop_propagation();
                send("stepWorkspace", json!(-steps));
            }
        })
        .child(for_each(
            listed_workspaces,
            |index| *index,
            move |index| {
                workspace_button(index, compact, move || active_workspace() == Some(index))
            },
        ))
}

fn listed_workspaces() -> Vec<usize> {
    include_active(occupied_workspaces(), active_workspace())
}

fn include_active(mut occupied: Vec<usize>, active: Option<usize>) -> Vec<usize> {
    if let Some(active) = active
        && let Err(position) = occupied.binary_search(&active)
    {
        occupied.insert(position, active);
    }
    occupied
}

fn workspace_button(
    index: usize,
    compact: bool,
    active: impl Fn() -> bool + Copy + 'static,
) -> Div {
    let number = index + 1;
    let width = if number < 10 {
        WORKSPACE_DIGIT_WIDTH
    } else {
        WORKSPACE_DOUBLE_DIGIT_WIDTH
    };
    bar_cell(move || width, 2.0, move || !compact && active())
        .w(width)
        .dyn_style(move |s| {
            if compact && active() {
                s.bg(bar_scheme().selection)
            } else {
                s
            }
        })
        .focusable()
        .access(move |a| {
            a.role(Role::Radio)
                .label(format!("Workspace {number}"))
                .checked(active())
        })
        .on_click(move |_| {
            close(Panel::Tiling);
            select_workspace(index);
        })
        .child(bar_text(number.to_string()).dyn_style(move |s| {
            let t = bar_theme();
            s.text_size(if compact {
                t.font_size
            } else {
                t.font_size_small
            })
        }))
        .child(show(active, move || {
            div()
                .absolute()
                .left(0.0)
                .right(0.0)
                .h(2.0)
                .pointer_events_none()
                .dyn_style(move |s| {
                    if compact {
                        let s = s.bg(bar_scheme().selection_border);
                        if bar_at_top() {
                            s.bottom(0.0)
                        } else {
                            s.top(0.0)
                        }
                    } else {
                        s.bottom(2.0).bg(bar_theme().text_on_glass)
                    }
                })
        }))
}

fn mode_button(output: &str) -> Div {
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
        a.role(Role::Button)
            .label(format!("Window layout: {}", mode_name()))
            .expanded(is_open(&access_output, Panel::Tiling))
    })
    .on_click(move |_| toggle(&click_output, Panel::Tiling))
    .child(dyn_view(|| layout_icon(layout_mode())))
    .child(popup_menu(
        move || is_open(&menu_output, Panel::Tiling),
        || close(Panel::Tiling),
        untrack(|| bar_menu_options(anchor)),
        menu_lines,
    ));
    super::cell_tooltip(button, || mode_name().to_owned())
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
            let t = bar_theme();
            s.size(t.tray_icon_size).text_color(t.text_on_glass)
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
    let occupied = occupied_workspaces();
    let mut lines = vec![
        MenuLine::item("Desktop", || set_tiling(false)).radio(!tiling),
        MenuLine::item("Tiling", || set_tiling(true)).radio(tiling),
    ];
    if let Some(active) = active {
        lines.extend([MenuLine::separator(), MenuLine::heading("Workspaces")]);
        for index in include_active(occupied.clone(), Some(active)) {
            let line = MenuLine::item(format!("Workspace {}", index + 1), move || {
                select_workspace(index);
            })
            .radio(active == index);
            lines.push(if tiling {
                line.keys(format!("Super+{}", (index + 1) % 10))
            } else {
                line
            });
        }
        if next_empty_workspace(active, &occupied).is_some() {
            lines.push(MenuLine::item(
                "Open an empty workspace",
                open_empty_workspace,
            ));
        }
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

pub(crate) fn empty_workspace_available() -> bool {
    empty_workspace().is_some()
}

pub(crate) fn open_empty_workspace() {
    if let Some(index) = empty_workspace() {
        select_workspace(index);
    }
}

fn empty_workspace() -> Option<usize> {
    active_workspace().and_then(|active| next_empty_workspace(active, &occupied_workspaces()))
}

fn next_empty_workspace(active: usize, occupied: &[usize]) -> Option<usize> {
    // The active workspace is already open even if it has no windows.
    (1..WORKSPACE_COUNT)
        .map(|offset| (active + offset) % WORKSPACE_COUNT)
        .find(|index| !occupied.contains(index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anti_webui::core::Ui;
    use anti_webui::core::event::WindowEvent;
    use anti_webui::core::geometry::{Scale, SizeI};
    use anti_webui::core::tree::with_doc;

    #[test]
    fn the_active_workspace_is_listed_even_without_windows() {
        assert_eq!(include_active(vec![], Some(9)), [9]);
        assert_eq!(include_active(vec![1, 5], Some(3)), [1, 3, 5]);
        assert_eq!(include_active(vec![1, 5], Some(5)), [1, 5]);
        assert_eq!(include_active(vec![1, 5], None), [1, 5]);
    }

    #[test]
    fn an_empty_workspace_is_next_in_order_and_never_the_current_one() {
        assert_eq!(next_empty_workspace(0, &[]), Some(1));
        assert_eq!(next_empty_workspace(2, &[2, 3, 5]), Some(4));
        assert_eq!(next_empty_workspace(8, &[0, 8, 9]), Some(1));
        assert_eq!(
            next_empty_workspace(9, &(0..WORKSPACE_COUNT - 1).collect::<Vec<_>>()),
            None
        );
    }

    #[test]
    fn ten_workspaces_fit_a_narrow_strip_without_shifting_on_selection() {
        assert_workspace_widths(false);
        assert_workspace_widths(true);
    }

    fn assert_workspace_widths(compact: bool) {
        let strip = node_ref();
        let active = signal(0);
        let mut ui = Ui::new(move || {
            div()
                .w_full()
                .flex()
                .flex_row()
                .node_ref(strip)
                .children(
                    (0..WORKSPACE_COUNT)
                        .map(|index| {
                            workspace_button(index, compact, move || active.get() == index)
                        })
                        .collect::<Vec<_>>(),
                )
                .child(bar_cell(icon_width, 2.0, || false))
        });
        ui.handle_event(WindowEvent::Resized {
            size: SizeI::new(214, 40),
            scale: Scale::ONE,
        });
        let bounds = || {
            with_doc(|doc| {
                let row = doc.get(strip.get().expect("laid out")).unwrap();
                assert_eq!(row.children.len(), WORKSPACE_COUNT + 1);
                let mut right = 0;
                let mut cells = Vec::new();
                for (index, id) in row.children.iter().enumerate() {
                    let cell = doc.get(*id).unwrap();
                    let rect = cell.abs;
                    assert_eq!(rect.x, right);
                    right += rect.width;
                    assert!(right <= row.abs.width);
                    if index < WORKSPACE_COUNT {
                        let label = doc.get(cell.children[1]).unwrap().abs;
                        assert!(label.width > 0 && label.x >= rect.x);
                        assert!(label.x + label.width <= right);
                        if compact && active.get() == index {
                            let fragment = doc.get(cell.children[2]).unwrap();
                            let indicator = doc.get(fragment.children[0]).unwrap().abs;
                            assert_eq!((indicator.x, indicator.width), (rect.x, rect.width));
                        }
                    }
                    cells.push(rect);
                }
                assert!(cells[9].width > cells[8].width);
                cells
            })
        };
        ui.update();
        let initial = bounds();
        active.set(9);
        ui.update();
        assert_eq!(bounds(), initial);
    }
}
