//! Home and search share the same destinations and category symbols as the sidebar.

use super::state::{self, CATEGORIES, Category, FoundTask};
use super::{heading_text, note_box, path_steps, symbol};
use crate::theme::scheme;
use crate::ui::{cp_link, cp_link_marked};
use anti_webui::prelude::*;

const GAP: f32 = 24.0;
const COLUMN: f32 = 346.0;

fn wrapping(link: Div) -> Div {
    link.min_w(0.0).dyn_style(|mut s| {
        s.white_space = Some(WhiteSpace::PreWrap);
        s
    })
}

fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .column_gap(GAP)
        .row_gap(GAP)
}

pub fn home_page() -> Div {
    // Wrap pairs together so the last two groups never form a third column.
    row().children(CATEGORIES.chunks(2).map(|pair| {
        row()
            .flex_grow(1.0_f32)
            .flex_basis(2.0 * COLUMN + GAP)
            .min_w(0.0)
            .children(pair.iter().map(category_view))
    }))
}

fn category_view(category: &'static Category) -> Div {
    let links = category
        .pages
        .iter()
        .map(|&(key, label)| wrapping(cp_link(label, true, move || state::go(key))));
    div()
        .flex_grow(1.0_f32)
        .flex_basis(COLUMN)
        .min_w(0.0)
        .flex()
        .flex_row()
        .items_start()
        .gap(16.0_f32)
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(48.0)
                .dyn_style(move |s| {
                    s.bg(scheme().side_top)
                        .text_color(category.color())
                        .rounded(12.0_f32)
                })
                .child(symbol(category.symbol, 28.0)),
        )
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .flex()
                .flex_col()
                .items_start()
                .gap(6.0_f32)
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .dyn_style(|s| s.text_size(crate::theme::theme().font_size + 4.0))
                        .pb(2.0_f32)
                        .child(category.name),
                )
                .children(links),
        )
}

/// Keep the highest ranked task per page. Enter uses the same first hit.
fn destinations(query: &str) -> Vec<FoundTask> {
    let mut seen = std::collections::BTreeSet::new();
    state::search(query)
        .into_iter()
        .filter(|hit| seen.insert(hit.task.page))
        .collect()
}

pub fn search_page() -> Div {
    let query = state::query();
    let results = memo(move || destinations(&query.get()));
    div()
        .flex()
        .flex_col()
        .gap(20.0_f32)
        .child(heading_text(move || {
            results.with(|groups| match groups.len() {
                0 => "No settings found".to_owned(),
                1 => "1 matching page".to_owned(),
                n => format!("{n} matching pages"),
            })
        }))
        .child(dyn_view(move || {
            div()
                .flex()
                .flex_col()
                .gap(18.0_f32)
                .children(results.get().into_iter().map(|hit| {
                    let page = state::page_info(hit.task.page);
                    let category = CATEGORIES.iter().find(|c| c.name == page.category).unwrap();
                    let target = if hit.marks.is_empty() {
                        page.title
                    } else {
                        hit.task.text
                    };
                    let mut details = div()
                        .flex_1()
                        .min_w(0.0)
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(4.0_f32)
                        .child(wrapping(cp_link_marked(
                            target,
                            &hit.marks,
                            true,
                            move || state::go(page.key),
                        )));
                    if target == page.title {
                        details = details.child(note_box().child(category.name));
                    } else {
                        details = details.child(
                            note_box().child(path_steps(&[page.category, page.title], false)),
                        );
                    }
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(12.0_f32)
                        .child(
                            div()
                                .dyn_style(move |s| s.text_color(category.color()))
                                .child(symbol(category.symbol, 23.0)),
                        )
                        .child(details)
                }))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anti_webui::core::Ui;
    use anti_webui::core::event::WindowEvent;
    use anti_webui::core::geometry::{Scale, SizeI};
    use anti_webui::core::tree::with_doc;

    #[test]
    fn each_setting_has_one_destination() {
        let mut keys = std::collections::BTreeSet::new();
        for group in CATEGORIES {
            for &(key, _) in group.pages {
                assert!(keys.insert(key), "duplicate page {key}");
                assert!(
                    state::TASKS.iter().any(|task| task.page == key),
                    "not searchable: {key}"
                );
            }
        }
        for task in state::TASKS {
            assert!(
                keys.contains(task.page),
                "unknown destination {}",
                task.page
            );
        }
        assert_eq!(destinations("tiling gaps")[0].task.page, "placement");
        assert_eq!(destinations("tiling").len(), 1);
    }

    #[test]
    fn columns_wrap_without_losing_any_links() {
        let row = node_ref();
        let mut ui = Ui::new(move || div().w_full().child(home_page().node_ref(row)));
        for (width, expected) in [(567, 1), (716, 2), (927, 2), (1456, 4), (715, 1)] {
            ui.handle_event(WindowEvent::Resized {
                size: SizeI::new(width, 1200),
                scale: Scale::ONE,
            });
            ui.update();
            with_doc(|d| {
                let mut columns = std::collections::BTreeSet::new();
                let mut count = 0;
                for pair in &d.get(row.get().unwrap()).unwrap().children {
                    for group in &d.get(*pair).unwrap().children {
                        let rect = d.get(*group).unwrap().abs;
                        assert!(rect.x >= 0 && rect.x + rect.width <= width);
                        columns.insert(rect.x);
                        count += 1;
                    }
                }
                assert_eq!(count, CATEGORIES.len());
                assert_eq!(columns.len(), expected, "at {width} px");
            });
        }
    }
}
