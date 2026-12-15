//! The home page of the Control Panel, which lists the categories and their links, and the page
//! of search results that replaces it while something is typed in the search box.

use super::state::{self, FoundTask};
use super::{heading, heading_text, note_box, path_steps};
use crate::paths::asset;
use crate::ui::{cp_link, cp_link_marked};
use anti_webui::prelude::*;

const COLUMN_GAP: f32 = 32.0;
const CATEGORY_GAP: f32 = 20.0;
const COLUMN_WIDTH: f32 = 370.0;
const CATEGORY_ICON: f32 = 48.0;

/// A category of the home page: its icon (a picture of `assets/icons`), its name, the page its
/// name opens, and its links with the page each opens.
struct Category {
    icon: &'static str,
    name: &'static str,
    target: &'static str,
    links: &'static [(&'static str, &'static str)],
}

const APPEARANCE: Category = Category {
    icon: "pictures",
    name: "Appearance and Personalization",
    target: "appearance",
    links: &[
        ("Choose light or dark", "appearance"),
        ("Change desktop background", "background"),
        ("Adjust display settings", "display"),
        ("Choose desktop gadgets", "gadgets"),
        ("Taskbar and Start menu", "taskbar"),
        ("Arrange windows on your screens", "placement"),
        ("Notification area icons", "notifications"),
    ],
};
const ACCOUNTS: Category = Category {
    icon: "control-panel",
    name: "User Accounts",
    target: "account",
    links: &[
        ("Change your account picture", "account"),
        ("Lock screen and its picture", "lockscreen"),
    ],
};
const FILES: Category = Category {
    icon: "folder-open",
    name: "Files and Folders",
    target: "files",
    links: &[
        ("Preview files with Space", "files"),
        ("Recycle Bin and Start menu search", "files"),
    ],
};
const CLOCK: Category = Category {
    icon: "calendar",
    name: "Clock and Region",
    target: "clock",
    links: &[("Change the clock format", "clock")],
};
const ACCESS: Category = Category {
    icon: "run",
    name: "Ease of Access",
    target: "ease",
    links: &[("Turn off all unnecessary animations", "ease")],
};
const SYSTEM: Category = Category {
    icon: "computer",
    name: "System",
    target: "about",
    links: &[
        ("Choose default programs", "defaults"),
        ("Change startup programs", "startup"),
        ("Task Manager", "tasks"),
        ("Maintenance and recovery", "maintenance"),
        ("Fonts", "fonts"),
        ("Certificates", "certificates"),
        ("About this desktop", "about"),
    ],
};
const HARDWARE: Category = Category {
    icon: "headphones",
    name: "Hardware and Sound",
    target: "devices",
    links: &[
        ("Pair and manage Bluetooth devices", "bluetooth"),
        ("View devices and printers", "devices"),
        ("Keyboard, mouse and touchpad", "input"),
        ("Manage audio devices", "sound"),
    ],
};
const NETWORK: Category = Category {
    icon: "network",
    name: "Network and Internet",
    target: "network",
    links: &[
        ("View network status and tasks", "network"),
        ("Manage saved network connections", "network"),
    ],
};

const PAIRS: [[&[Category]; 2]; 2] = [
    [&[APPEARANCE], &[SYSTEM]],
    [&[HARDWARE, NETWORK, ACCESS], &[ACCOUNTS, FILES, CLOCK]],
];

/// `link` with its text wrapped at the width of its column, so that a long one is never cut off.
fn wrapping(link: Div) -> Div {
    link.min_w(0.0).dyn_style(|mut s| {
        s.white_space = Some(WhiteSpace::PreWrap);
        s
    })
}

pub fn home_page() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(18.0_f32)
        .child(heading("Adjust your computer's settings"))
        .child(categories())
}

fn wrapping_row() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .column_gap(COLUMN_GAP)
        .row_gap(CATEGORY_GAP)
}

// Wrap a whole pair before rounding can leave one of the halves a pixel too narrow.
fn categories() -> Div {
    wrapping_row().children(PAIRS.into_iter().map(|pair| {
        wrapping_row()
            .flex_grow(1.0_f32)
            .flex_basis(2.0 * COLUMN_WIDTH + COLUMN_GAP)
            .min_w(0.0)
            .children(pair.into_iter().map(|stack| {
                div()
                    .flex_grow(1.0_f32)
                    .flex_basis(COLUMN_WIDTH)
                    .min_w(0.0)
                    .flex()
                    .flex_col()
                    .gap(CATEGORY_GAP)
                    .children(stack.iter().map(category_view))
            }))
    }))
}

fn category_view(category: &'static Category) -> Div {
    let name = wrapping(cp_link(category.name, true, move || {
        state::go(category.target)
    }))
    .font_weight(FontWeight::BOLD);
    let links = category
        .links
        .iter()
        .map(|&(label, page)| wrapping(cp_link(label, false, move || state::go(page))));
    div()
        .flex_none()
        .min_w(0.0)
        .flex()
        .flex_row()
        .items_start()
        .gap(12.0_f32)
        .child(
            img(asset(&format!("icons/{}.png", category.icon)))
                .flex_none()
                .size(CATEGORY_ICON)
                .object_fit(ObjectFit::Contain),
        )
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .flex()
                .flex_col()
                .gap(4.0_f32)
                .child(name)
                .children(links),
        )
}

/// The tasks the search box finds, best first, the matched letters highlighted, each with the
/// page it is on.
pub fn search_page() -> Div {
    let query = state::query();
    let found = memo(move || state::search(&query.get()));
    div()
        .flex()
        .flex_col()
        .gap(10.0_f32)
        .child(heading_text(move || {
            let typed = query.with(|q| q.trim().to_owned());
            if found.with(Vec::is_empty) {
                format!("No setting matches “{typed}”")
            } else {
                format!("Results for “{typed}”")
            }
        }))
        .child(for_each(
            move || found.get(),
            |found: &FoundTask| (found.task.text, found.marks.clone()),
            |found: FoundTask| {
                let task = found.task;
                let page = state::page_info(task.page);
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(2.0_f32)
                    .child(cp_link_marked(task.text, &found.marks, true, move || {
                        state::go(task.page)
                    }))
                    .child(note_box().child(path_steps(&[page.category, page.title], false)))
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anti_webui::core::Ui;
    use anti_webui::core::event::WindowEvent;
    use anti_webui::core::geometry::{Scale, SizeI};
    use anti_webui::core::tree::with_doc;

    fn resize(ui: &mut Ui, width: i32) {
        ui.handle_event(WindowEvent::Resized {
            size: SizeI::new(width, 900),
            scale: Scale::ONE,
        });
        ui.update();
    }

    #[test]
    fn home_reaches_every_side_page() {
        let pages: std::collections::BTreeSet<_> = PAIRS
            .into_iter()
            .flatten()
            .flatten()
            .flat_map(|category| category.links.iter().map(|&(_, page)| page))
            .collect();
        for key in state::SIDE_PAGES {
            assert!(pages.contains(key), "missing home link to {key}");
        }
    }

    fn check_columns(row: NodeRef, width: i32, expected: usize) {
        let id = row.get().expect("laid out");
        with_doc(|d| {
            let mut bottoms = std::collections::BTreeMap::new();
            let mut count = 0;
            for pair in &d.get(id).unwrap().children {
                for stack in &d.get(*pair).unwrap().children {
                    for category in &d.get(*stack).unwrap().children {
                        let rect = d.get(*category).unwrap().abs;
                        assert!(rect.x >= 0 && rect.x + rect.width <= width);
                        let bottom = bottoms.insert(rect.x, rect.y + rect.height);
                        assert_eq!(rect.y, bottom.map_or(0, |y| y + CATEGORY_GAP as i32));
                        count += 1;
                    }
                }
            }
            assert_eq!(count, 8);
            assert_eq!(bottoms.len(), expected, "at {width} px");
        });
    }

    #[test]
    fn each_resize_step_lays_out_its_columns_at_once() {
        let row = node_ref();
        let mut ui = Ui::new(move || div().w_full().child(categories().node_ref(row)));
        let steps = [
            (567, 1),
            (771, 1),
            (772, 2),
            (927, 2),
            (1575, 2),
            (1576, 4),
            (1927, 4),
        ];
        for (width, wanted) in steps.into_iter().chain(steps.into_iter().rev()) {
            resize(&mut ui, width);
            check_columns(row, width, wanted);
        }
    }
}
