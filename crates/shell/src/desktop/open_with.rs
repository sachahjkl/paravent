//! The Open with window: the programs that open the files, then every other one, and "Always
//! use the selected program to open this kind of file". OK opens the files with the program
//! chosen and, with the box ticked, makes it the default of their types. See
//! `src/md/features/file-menu.md`.

use super::file_types;
use super::files::Item;
use crate::theme::{scheme, theme};
use crate::ui::{RowLook, cp_button, cp_check, cp_default_button, font, menu_row, themed_scroll};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;

const WIDTH: i32 = 460;
const HEIGHT: i32 = 520;

/// Opens the window for `items`, the box ticked when `always`.
pub fn open(items: Vec<Item>, always: bool) {
    let items: Vec<Item> = items.into_iter().filter(|i| !i.kind.is_system()).collect();
    if items.is_empty() {
        return;
    }
    let options = WindowOptions::new()
        .title("Open with")
        .size(WIDTH, HEIGHT)
        .top_level()
        .background(untrack(|| scheme().page));
    open_window(options, move || view(Rc::new(items), always));
}

fn view(items: Rc<Vec<Item>>, always: bool) -> Div {
    let types: Vec<&file_types::FileType> = items.iter().map(|i| &i.file_type).collect();
    let recommended = file_types::common_programs(&types);
    let others: Vec<Application> = apps()
        .all()
        .into_iter()
        .filter(|a| !recommended.iter().any(|r| r.id == a.id))
        .collect();
    let chosen = signal(recommended.first().map(|a| a.id.clone()));
    let always = signal(always);
    let programs: Rc<Vec<Application>> =
        Rc::new(recommended.iter().chain(&others).cloned().collect());

    let confirm = {
        let items = items.clone();
        let programs = programs.clone();
        move || {
            let Some(id) = chosen.get_untracked() else {
                return;
            };
            let Some(program) = programs.iter().find(|p| p.id == id) else {
                return;
            };
            if always.get_untracked() {
                let mut mimes: Vec<String> =
                    items.iter().map(|i| i.file_type.mime.clone()).collect();
                mimes.dedup();
                file_types::set_default(id.clone(), mimes);
            }
            let paths = items.iter().map(|i| PathBuf::from(&i.path)).collect();
            file_types::open_with(program, paths);
            close_window();
        }
    };
    let confirm: Rc<dyn Fn()> = Rc::new(confirm);

    let row = |program: &Application| {
        let id = program.id.clone();
        let picked = id.clone();
        let twice = confirm.clone();
        menu_row(
            program.icon.clone().unwrap_or_default(),
            program.name.clone(),
            RowLook::default(),
            move || chosen.with(|c| c.as_deref() == Some(id.as_str())),
        )
        .on_click(move |e| {
            chosen.set(Some(picked.clone()));
            if e.click_count >= 2 {
                twice();
            }
        })
    };
    let heading = |label: &str| {
        menu_row(
            "",
            label.to_owned(),
            RowLook {
                heading: true,
                ..RowLook::default()
            },
            || false,
        )
    };
    let mut list: Vec<Div> = Vec::new();
    if !recommended.is_empty() {
        list.push(heading("Recommended programs"));
        list.extend(recommended.iter().map(row));
    }
    list.push(heading("Other programs"));
    list.extend(others.iter().map(row));

    let file_line = if items.len() == 1 {
        format!("File: {}", items[0].label())
    } else {
        format!("Files: {} items", items.len())
    };
    let ok = confirm.clone();
    let root = node_ref();
    set_timeout(std::time::Duration::ZERO, move || root.focus());
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .p(14.0_f32)
        .focusable()
        .node_ref(root)
        .on_key_down(move |e| match e.key {
            Key::Named(NamedKey::Escape) => {
                e.prevent_default();
                close_window();
            }
            Key::Named(NamedKey::Enter) => {
                e.prevent_default();
                ok();
            }
            _ => {}
        })
        .dyn_style(|s| {
            let c = scheme();
            s.bg(c.page)
                .font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text)
        })
        .child("Choose the program you want to use to open this file:")
        .child(file_line)
        .child(
            themed_scroll(div().flex().flex_col().p(2.0_f32).children(list))
                .flex_1()
                .min_h(0.0)
                .border(1.0_f32)
                .dyn_style(|s| {
                    let c = scheme();
                    s.bg(c.field).border_color(c.menu_divider)
                }),
        )
        .child(cp_check(
            "Always use the selected program to open this kind of file",
            always,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(8.0_f32)
                .child(cp_default_button("OK", move || confirm()).w(75.0))
                .child(cp_button("Cancel", close_window).w(75.0)),
        )
}
