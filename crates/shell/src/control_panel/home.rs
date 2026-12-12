//! The home page of the Control Panel, which lists the categories and their links, and the page
//! of search results that replaces it while something is typed in the search box.

use super::state::{self, FoundTask};
use super::{heading, heading_text, note_box, path_steps};
use crate::paths::asset;
use crate::theme::{scheme, theme};
use crate::ui::{cp_link, cp_link_marked, cp_link_tinted};
use anti_webui::prelude::*;

/// The room between the two columns of categories, and between their rows.
const COLUMN_GAP: f32 = 40.0;
const ROW_GAP: f32 = 26.0;
/// The width a category asks for. Two of them and the gap fit from 640 pixels: the row then
/// holds two columns, each half of it; below that, one.
const CATEGORY_BASIS: f32 = 300.0;
/// The side of a category's icon.
const CATEGORY_ICON: f32 = 48.0;

/// A category of the home page: its icon (a picture of `assets/icons`), its name, the page its
/// name opens, and its links with the page each opens.
struct Category {
    icon: &'static str,
    name: &'static str,
    target: &'static str,
    links: &'static [(&'static str, &'static str)],
}

const CATEGORIES: &[Category] = &[
    Category {
        icon: "pictures",
        name: "Appearance and Personalization",
        target: "appearance",
        links: &[
            ("Choose light or dark", "appearance"),
            ("Change desktop background", "background"),
            ("Choose desktop gadgets", "gadgets"),
            ("Taskbar and Start menu", "taskbar"),
            ("Arrange windows on your screens", "placement"),
            ("Notification area icons", "notifications"),
        ],
    },
    Category {
        icon: "control-panel",
        name: "User Accounts",
        target: "account",
        links: &[
            ("Change your account picture", "account"),
            ("Lock screen and its picture", "lockscreen"),
        ],
    },
    Category {
        icon: "folder-open",
        name: "Files and Folders",
        target: "files",
        links: &[
            ("Preview files with Space", "files"),
            ("Recycle Bin and Start menu search", "files"),
        ],
    },
    Category {
        icon: "calendar",
        name: "Clock and Region",
        target: "clock",
        links: &[("Change the clock format", "clock")],
    },
    Category {
        icon: "run",
        name: "Ease of Access",
        target: "ease",
        links: &[("Turn off all unnecessary animations", "ease")],
    },
    Category {
        icon: "computer",
        name: "System",
        target: "about",
        links: &[
            (
                "Choose the programs that open your files and links",
                "defaults",
            ),
            ("Choose the programs that start when you log on", "startup"),
            ("Task Manager", "tasks"),
            ("Maintenance and recovery", "maintenance"),
            ("Fonts", "fonts"),
            ("Certificates", "certificates"),
            ("About this desktop", "about"),
        ],
    },
    Category {
        icon: "headphones",
        name: "Hardware and Sound",
        target: "devices",
        links: &[
            ("Pair and manage Bluetooth devices", "bluetooth"),
            ("View devices and printers", "devices"),
            ("Keyboard, mouse and touchpad", "input"),
            ("Manage audio devices", "sound"),
        ],
    },
    Category {
        icon: "network",
        name: "Network and Internet",
        target: "network",
        links: &[
            ("View network status and tasks", "network"),
            ("Manage saved network connections", "network"),
        ],
    },
];

/// `link` with its text wrapped at the width of its column, so that a long one is never cut off.
fn wrapping(link: Div) -> Div {
    link.min_w(0.0).dyn_style(|mut s| {
        s.white_space = Some(WhiteSpace::PreWrap);
        s
    })
}

/// "Adjust your computer's settings": the categories in two columns, each half the page, or in
/// one in a narrow window.
pub fn home_page() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(18.0)
        .child(heading("Adjust your computer's settings"))
        .child(categories())
}

/// The categories in a row that wraps. The layout chooses the columns in the pass that gives
/// the row its width: nothing reads a width back (see `src/md/features/control-panel.md`).
fn categories() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .column_gap(COLUMN_GAP)
        .row_gap(ROW_GAP)
        .children(
            CATEGORIES
                .iter()
                .enumerate()
                .map(|(order, category)| category_view(category, order)),
        )
}

/// A category: in Kernel, a bar in the category's colour (`category_colours`, by its place on
/// the page); then its icon, its name, and its links under the name.
fn category_view(category: &'static Category, order: usize) -> Div {
    // The category's colour, if the theme has them.
    let colour = move || {
        let colours = theme().category_colours;
        (!colours.is_empty()).then(|| colours[order % colours.len()])
    };
    let bar = div()
        .flex_none()
        .self_stretch()
        .dyn_style(move |s| match colour() {
            Some(c) => s.w(theme().heading_bar).bg(c),
            None => s.hidden(),
        });
    let name = wrapping(cp_link_tinted(
        category.name,
        true,
        move || colour().unwrap_or_else(|| scheme().link2),
        move || state::go(category.target),
    ))
    .font_weight(FontWeight::BOLD);
    let links = category
        .links
        .iter()
        .map(|&(label, page)| wrapping(cp_link(label, false, move || state::go(page))));
    div()
        .flex_grow(1.0)
        .flex_basis(CATEGORY_BASIS)
        .min_w(0.0)
        .flex()
        .flex_row()
        .items_start()
        .gap(14.0)
        .child(bar)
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
                .gap(4.0)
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
        .gap(10.0)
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
                    .gap(2.0)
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

    /// How many categories share the first line of the row.
    fn columns(row: NodeRef) -> usize {
        let id = row.get().expect("laid out");
        with_doc(|d| {
            let tops: Vec<i32> = d
                .get(id)
                .expect("node")
                .children
                .iter()
                .map(|c| d.get(*c).expect("child").abs.y)
                .collect();
            tops.iter().filter(|y| **y == tops[0]).count()
        })
    }

    #[test]
    fn each_resize_step_lays_out_its_columns_at_once() {
        let row = node_ref();
        let mut ui = Ui::new(move || div().w_full().child(categories().node_ref(row)));
        resize(&mut ui, 700);
        assert_eq!(columns(row), 2);
        // One update per step, as one frame of an interactive resize: the count is final at
        // once, on both sides of 640 and back.
        for width in (600..=700).rev().chain(600..=700).step_by(3) {
            resize(&mut ui, width);
            let wanted = if width >= 640 { 2 } else { 1 };
            assert_eq!(columns(row), wanted, "at {width} px");
        }
    }
}
