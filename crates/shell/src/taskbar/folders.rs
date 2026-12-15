use super::*;
use crate::ui::{bar_menu_options, desktop_icon, shell_tooltip};
use std::path::Path;

pub(crate) fn pin_folder(path: &str, pin: bool) {
    change(|s| {
        s.pinned_folders.retain(|p| p != path);
        if pin {
            s.pinned_folders.push(path.to_owned());
        }
    });
}

pub(crate) fn pin_line(path: String) -> MenuLine {
    let pinned = settings().with_untracked(|s| s.pinned_folders.contains(&path));
    MenuLine::item(
        if pinned {
            "Unpin from taskbar"
        } else {
            "Pin folder to taskbar"
        },
        move || pin_folder(&path, !pinned),
    )
}

fn entries(path: &str) -> std::io::Result<Vec<(bool, String, String)>> {
    let mut list = Vec::new();
    for entry in std::fs::read_dir(path)?.flatten().take(10000) {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() || kind.is_file() || kind.is_symlink() {
            list.push((
                !kind.is_dir(),
                name,
                entry.path().to_string_lossy().into_owned(),
            ));
        }
    }
    list.sort_unstable();
    list.truncate(16);
    Ok(list)
}

fn folder(label: String, path: String, root: bool) -> MenuLine {
    MenuLine::lazy_submenu(label, move || {
        let lines = signal(Rc::new(vec![MenuLine::heading("Loading…")]));
        let read = path.clone();
        let open = path.clone();
        let pin = path.clone();
        crate::background::off_thread(
            move || entries(&read),
            move |result| {
                if !lines.is_alive() {
                    return;
                }
                let mut menu = vec![
                    MenuLine::item("Open folder", move || crate::apps::open_path(&open)).bold(),
                ];
                if root {
                    menu.push(pin_line(pin));
                }
                menu.push(MenuLine::separator());
                match result {
                    Err(e) => menu.push(MenuLine::heading(e.to_string())),
                    Ok(items) if items.is_empty() => menu.push(MenuLine::heading("Empty folder")),
                    Ok(items) => {
                        let more = items.len() > 15;
                        for (file, name, path) in items.into_iter().take(15) {
                            if file {
                                menu.push(
                                    MenuLine::item(name, move || {
                                        crate::spawn::start_program(
                                            &["gio".into(), "open".into(), path.clone()],
                                            None,
                                        )
                                    })
                                    .icon(crate::paths::asset("icons/file.png").to_string_lossy()),
                                );
                            } else {
                                menu.push(folder(name, path, false));
                            }
                        }
                        if more {
                            menu.push(MenuLine::heading("Open the folder to see all items."));
                        }
                    }
                }
                lines.set(Rc::new(menu));
            },
        );
        lines
    })
    .icon(crate::paths::asset("icons/folder.png").to_string_lossy())
}

pub(super) fn button(bar: Bar) -> Div {
    let anchor = node_ref();
    let open = bar.folder_open;
    let visible = memo(|| settings().with(|s| s.folder_menu && !s.pinned_folders.is_empty()));
    effect(move || {
        if !visible.get() {
            open.set(false)
        }
    });
    let cell = div()
        .node_ref(anchor)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .dyn_style(move |s| {
            if visible.get() {
                let t = bar_theme();
                let width = if bar_is_i3() {
                    t.tray_icon_size + 8.0
                } else {
                    t.pinned_button_width
                };
                s.w(width).h(t.task_button_height)
            } else {
                s.hidden()
            }
        })
        .child(dyn_view(|| {
            let size = if bar_is_i3() {
                bar_theme().tray_icon_size
            } else {
                24.0
            };
            untrack(|| desktop_icon("folder", size))
        }))
        .on_click(move |_| {
            let show = !open.get_untracked();
            bar.close_popups();
            open.set(show);
        })
        .child(popup_menu(
            move || open.get(),
            move || open.set(false),
            untrack(|| bar_menu_options(anchor)),
            || {
                let mut menu = Vec::new();
                for path in settings().with(|s| s.pinned_folders.clone()) {
                    let name = Path::new(&path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&path)
                        .to_owned();
                    menu.push(folder(name, path, true));
                }
                menu.push(MenuLine::separator());
                menu.push(MenuLine::item("Manage folders", || {
                    crate::control_panel::open_page("taskbar")
                }));
                menu
            },
        ));
    shell_tooltip(cell, untrack(|| away_from_bar(Align::Center)), || {
        "Pinned folders".to_owned()
    })
}
