//! The titles of the Alt+Tab panel, each under its window's thumbnail (QML `AltTabTitles`). The
//! compositor draws the panel (`src/alt-tab.tsx`), but a composition draws no text: it tells the
//! shell where its cells are with the event `alt-tab` on the shell's line, and the shell draws
//! the titles on a layer over the panel. The layer takes no input: the panel's grab has the
//! keyboard and the pointer.

use crate::theme::{item_radius, scheme, theme};
use crate::ui::{font, glyph, popup_frame};
use anti_webui::prelude::*;
use serde_json::Value;
use std::sync::OnceLock;

/// The titles' text, and the line round its letters.
const TITLE: Color = Color::WHITE;
const TITLE_OUTLINE: Color = rgba(0x00000066);
/// The room kept at each side of a title, in its cell.
const TITLE_INSET: f32 = 6.0;

/// A cell of the panel: where its title goes, in the output's logical pixels, and the title.
#[derive(Clone, Debug, PartialEq)]
struct Cell {
    x: f32,
    y: f32,
    width: f32,
    title: String,
    icon: Option<String>,
    workspace: Option<u64>,
}

/// The Alt+Tab panel while it is open.
#[derive(Clone, Debug, PartialEq)]
struct Panel {
    output: String,
    selected: usize,
    title_height: f32,
    cells: Vec<Cell>,
}

static PANEL: OnceLock<SharedSignal<Option<Panel>>> = OnceLock::new();

fn panel() -> &'static SharedSignal<Option<Panel>> {
    PANEL.get_or_init(|| shared_signal(None))
}

fn number(v: &Value, key: &str) -> f32 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn parse(payload: &Value) -> Option<Panel> {
    let cells = payload
        .get("cells")?
        .as_array()?
        .iter()
        .map(|c| Cell {
            x: number(c, "x"),
            y: number(c, "y"),
            width: number(c, "width"),
            icon: c.get("icon").and_then(Value::as_str).map(str::to_owned),
            workspace: c.get("workspace").and_then(Value::as_u64),
            title: c
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        })
        .collect();
    Some(Panel {
        output: payload.get("output")?.as_str()?.to_owned(),
        selected: payload.get("selected").and_then(Value::as_u64).unwrap_or(0) as usize,
        title_height: number(payload, "titleHeight"),
        cells,
    })
}

/// The compositor's `alt-tab` event: `{ output, selected, titleHeight, cells: [{ x, y, width,
/// title, icon?, workspace? }] }`, or `null` when the panel closes. Can be called from any thread.
pub fn alt_tab_event(payload: Option<&Value>) {
    panel().set(payload.and_then(parse));
}

/// Whether the panel is open on the output named `output_name`. Reading it tracks it.
pub(super) fn shown_on(output_name: &str) -> bool {
    panel().with(|p| p.as_ref().is_some_and(|p| p.output == output_name))
}

/// The titles of the panel on the output named `output_name`.
pub(super) fn view(output_name: String) -> Div {
    div()
        .size_full()
        .relative()
        .select_none()
        .child(dyn_view(move || {
            let Some(now) = panel().get().filter(|p| p.output == output_name) else {
                return div();
            };
            if let Some(first) = now.cells.first().filter(|c| c.icon.is_some()) {
                return popup_frame()
                    .absolute()
                    .left(first.x - 1.0)
                    .top(first.y - 1.0)
                    .w(first.width + 2.0)
                    .children(
                        now.cells
                            .into_iter()
                            .enumerate()
                            .map(|(i, cell)| action_row(cell, now.title_height, i == now.selected)),
                    );
            }
            let titles: Vec<Div> = now
                .cells
                .into_iter()
                .enumerate()
                .map(|(i, cell)| title(cell, now.title_height, i == now.selected))
                .collect();
            div().absolute().inset(0.0).children(titles)
        }))
}

fn action_row(cell: Cell, height: f32, selected: bool) -> Div {
    let icon = cell.icon.as_deref().unwrap_or_default();
    let heading = icon == "heading";
    let row = div()
        .relative()
        .flex_none()
        .h(height)
        .mx(2.0)
        .border(1.0_f32)
        .flex()
        .flex_row()
        .items_center()
        .pl(8.0_f32)
        .pr(8.0_f32)
        .gap(9.0_f32)
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.rounded(item_radius()).border_color(Color::TRANSPARENT);
            if heading {
                s.font_weight(FontWeight::BOLD).text_color(c.menu_heading)
            } else if selected {
                s.bg(c.selection).border_color(c.selection_border)
            } else {
                s
            }
        })
        .child(action_icon(icon))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .overflow_clip()
                .whitespace_nowrap()
                .child(cell.title),
        );
    if heading {
        row.child(
            div()
                .absolute()
                .bottom(0.0)
                .left(6.0)
                .right(6.0)
                .h(1.0)
                .dyn_style(|s| s.bg(scheme().menu_divider)),
        )
    } else {
        row
    }
}

fn action_icon(icon: &str) -> Svg {
    let path = match icon {
        "close" => return glyph::cross(16.0),
        "minimize" => "M2 13 H14",
        "maximize" => "M2 2 H14 V14 H2 Z M2 5 H14",
        "restore" => "M5 5 V2 H14 V11 H11 M2 5 H11 V14 H2 Z",
        "exit-fullscreen" => "M1 5 H5 V1 M11 1 V5 H15 M1 11 H5 V15 M11 15 V11 H15",
        "snap-left" => "M1 2 H15 V14 H1 Z M8 2 V14 M3 5 V11 M5 5 V11",
        "snap-right" => "M1 2 H15 V14 H1 Z M8 2 V14 M11 5 V11 M13 5 V11",
        "switch" => "M6 4 V2 H15 V14 H6 V12 M1 8 H11 M8 5 L11 8 L8 11",
        _ => "M1 3 H15 V13 H1 Z M1 6 H15 M4 3 V6",
    };
    svg()
        .view_box(0.0, 0.0, 16.0, 16.0)
        .flex_none()
        .w(16.0)
        .h(16.0)
        .child(
            svg::path(path)
                .fill_none()
                .stroke(SvgPaint::CurrentColor)
                .stroke_width(1.4_f32)
                .line_join(LineJoin::Round),
        )
}

/// A title in its cell: centred, in white with a dark line round its letters, bold for the
/// selected window.
fn title(cell: Cell, height: f32, selected: bool) -> Div {
    let words = cell.title;
    let workspace_width = if cell.workspace.is_some() { 26.0 } else { 0.0 };
    let available = (cell.width - 2.0 * TITLE_INSET - workspace_width).max(0.0);
    // Measure the unclipped text once for all five layers, independently of the ellipsis.
    let clipped = signal(false);
    let layer = |dx: f32, dy: f32, color: Color| {
        let label = div().flex_none().child(words.clone());
        let label = if dx == 0.0 && dy == 0.0 {
            label.on_resized(move |width, _| clipped.set_if_changed(width > available + 0.5))
        } else {
            label
        };
        div()
            .absolute()
            .left(dx)
            .top(dy)
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_clip()
            .whitespace_nowrap()
            .text_color(color)
            .child(div().min_w(0.0).flex().overflow_clip().child(label))
            .child(show(move || clipped.get(), || div().flex_none().child("…")))
    };
    let title = div()
        .absolute()
        .left(workspace_width)
        .top(0.0)
        .w(available)
        .h(height)
        .dyn_style(move |s| {
            let s = s.font_family(font()).text_size(theme().font_size);
            if selected {
                s.font_weight(FontWeight::BOLD)
            } else {
                s
            }
        })
        .child(layer(-1.0, 0.0, TITLE_OUTLINE))
        .child(layer(1.0, 0.0, TITLE_OUTLINE))
        .child(layer(0.0, -1.0, TITLE_OUTLINE))
        .child(layer(0.0, 1.0, TITLE_OUTLINE))
        .child(layer(0.0, 0.0, TITLE));
    let mut row = div()
        .absolute()
        .left(cell.x + TITLE_INSET)
        .top(cell.y)
        .w((cell.width - 2.0 * TITLE_INSET).max(0.0))
        .h(height)
        .child(title);
    if let Some(workspace) = cell.workspace {
        row = row.child(
            div()
                .absolute()
                .left(0.0)
                .top(2.0)
                .w(22.0)
                .h(height - 4.0)
                .flex()
                .items_center()
                .justify_center()
                .text_color(TITLE)
                .dyn_style(|s| s.bg(rgba(0xffffff26)).rounded(3.0_f32).font_family(font()))
                .access(move |a| a.label(format!("Workspace {workspace}")))
                .child(workspace.to_string()),
        );
    }
    row
}
