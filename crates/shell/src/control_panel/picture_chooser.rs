//! The picture chooser for the desktop, the lock screen and the account.

use super::sub_heading;
use crate::desktop::wallpaper::{COLLECTION, find, resolve};
use crate::settings::home;
use crate::theme::{field_radius, item_radius, scheme, theme};
use crate::ui::{cp_button, font};
use anti_webui::prelude::*;
use std::cell::OnceCell;
use std::path::PathBuf;
use std::rc::Rc;

/// The space for a thumbnail and its padding, before a title.
const WIDE_CELL: (f32, f32) = (140.0, 88.0);
const SQUARE_CELL: f32 = 96.0;
/// The room between a cell's edge and its picture.
const CELL_PAD: f32 = 6.0;
/// The widest the field for a typed path gets.
const PATH_FIELD_WIDTH: f32 = 420.0;
/// The most pictures listed, and how deep the folders are searched.
const MOST_PICTURES: usize = 120;
const DEPTH: usize = 3;

thread_local! {
    static SYSTEM_PICTURE: OnceCell<Option<PathBuf>> = const { OnceCell::new() };
}

pub use crate::account::user_picture as user_picture_source;

/// The folders searched for pictures.
fn folders() -> Vec<String> {
    let home = home().map(|h| h.display().to_string()).unwrap_or_default();
    vec![
        crate::apps::user_dir("PICTURES", "Pictures"),
        format!("{home}/.local/share/backgrounds"),
        "/run/current-system/sw/share/backgrounds".into(),
        "/usr/share/backgrounds".into(),
        "/usr/share/wallpapers".into(),
    ]
}

/// Desktop and lock screen choices include the wallpaper collection. The account picker uses
/// square cells and shows only its default and files. The default submits an empty value.
pub fn picture_chooser(
    selected: impl Fn() -> String + 'static,
    built_in: impl Fn() -> PathBuf + 'static,
    built_in_label: &'static str,
    square: bool,
    on_chosen: impl Fn(String) + 'static,
) -> Div {
    let selected = memo(selected);
    let built_in: Rc<dyn Fn() -> PathBuf> = Rc::new(built_in);
    let on_chosen: Rc<dyn Fn(String)> = Rc::new(on_chosen);
    let script = format!(
        "find \"$@\" -maxdepth {DEPTH} -type f \\( -iname '*.jpg' -o -iname '*.jpeg' \
         -o -iname '*.png' -o -iname '*.webp' -o -iname '*.svg' \\) \
         2>/dev/null | sort | head -n {MOST_PICTURES}"
    );
    // `find` runs on a worker: the UI thread starts no process.
    let pictures = signal(Vec::<String>::new());
    let args: Vec<std::ffi::OsString> = ["-c".to_owned(), script, "find".to_owned()]
        .into_iter()
        .chain(folders())
        .map(Into::into)
        .collect();
    task(move || {
        crate::status::output_lines("sh", &args)
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
    })
    .then(move |found| pictures.set(found));
    let folder_cells = {
        let built_in = built_in.clone();
        let on_chosen = on_chosen.clone();
        move || {
            let built_in = built_in.clone();
            let on_chosen = on_chosen.clone();
            for_each(
                move || {
                    let mut paths = pictures.get();
                    if square {
                        paths.insert(0, String::new());
                    }
                    paths
                },
                String::clone,
                move |path: String| {
                    let title = path.is_empty().then_some(built_in_label);
                    cell(
                        path,
                        title,
                        square,
                        selected,
                        built_in.clone(),
                        on_chosen.clone(),
                    )
                },
            )
        }
    };

    let chooser = div().flex().flex_col().min_w(0.0).gap(10.0_f32);
    if square {
        return chooser
            .child(grid().child(folder_cells()))
            .child(path_status(move || {
                if pictures.with(Vec::is_empty) {
                    "No picture found in your Pictures folder. Type a path below.".to_owned()
                } else if selected.with(String::is_empty) {
                    built_in_label.to_owned()
                } else {
                    selected.get()
                }
            }))
            .child(path_row(on_chosen));
    }

    chooser
        .child(path_row(on_chosen.clone()))
        .child(show(
            move || selected.with(|value| !value.is_empty() && find(value).is_none()),
            move || path_status(move || selected.get()),
        ))
        .child(sub_heading("Paravent collection"))
        .child(collection_grid(
            built_in_label,
            selected,
            built_in,
            on_chosen,
        ))
        .child(show(
            move || !pictures.with(Vec::is_empty),
            move || {
                div()
                    .flex()
                    .flex_col()
                    .gap(10.0_f32)
                    .child(sub_heading("Pictures from folders"))
                    .child(grid().child(folder_cells()))
            },
        ))
}

fn collection_grid(
    built_in_label: &'static str,
    selected: Memo<String>,
    built_in: Rc<dyn Fn() -> PathBuf>,
    on_chosen: Rc<dyn Fn(String)>,
) -> Div {
    let collection = std::iter::once(("", built_in_label)).chain(COLLECTION.iter().copied());
    grid().children(collection.map(|(key, title)| {
        cell(
            key.to_owned(),
            Some(title),
            false,
            selected,
            built_in.clone(),
            on_chosen.clone(),
        )
    }))
}

fn grid() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .min_w(0.0)
        .gap(10.0_f32)
}

fn path_status(value: impl IntoTextSource) -> Div {
    div()
        .min_w(0.0)
        .overflow_clip()
        .whitespace_nowrap()
        .dyn_style(|s| {
            s.font_family(font())
                .text_size(theme().font_size_small)
                .text_color(scheme().text_muted)
        })
        .child(text(value))
}

fn cell(
    value: String,
    title: Option<&'static str>,
    square: bool,
    selected: Memo<String>,
    built_in: Rc<dyn Fn() -> PathBuf>,
    on_chosen: Rc<dyn Fn(String)>,
) -> Div {
    let ui = Interaction::new();
    let (width, height) = if square {
        (SQUARE_CELL, SQUARE_CELL)
    } else {
        WIDE_CELL
    };
    let is_selected = {
        let value = value.clone();
        memo(move || selected.with(|current| *current == value))
    };
    let source = {
        let value = value.clone();
        move || {
            if value.is_empty() {
                built_in()
            } else if square {
                PathBuf::from(&value)
            } else {
                resolve(&value)
            }
        }
    };
    let label = title.unwrap_or(&value).to_owned();
    div()
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .gap(4.0_f32)
        .w(width)
        .p(CELL_PAD - 1.0)
        .border(1.0_f32)
        .focusable()
        .select_none()
        .cursor(CursorIcon::Pointer)
        .interaction(ui)
        .access(move |a| {
            a.role(Role::Button)
                .label(label.as_str())
                .selected(is_selected.get())
        })
        .on_click(move |_| on_chosen(value.clone()))
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.rounded(item_radius());
            if is_selected.get() {
                s.bg(c.selection).border_color(c.selection_border)
            } else if ui.hovered() || ui.focus_visible() {
                s.bg(c.hover).border_color(c.selection_border)
            } else {
                s.bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT)
            }
        })
        .child(
            img(source)
                .w_full()
                .h(height - 2.0 * CELL_PAD)
                .object_fit(ObjectFit::Cover)
                .overflow_clip()
                .pointer_events_none(),
        )
        .children(title.filter(|_| !square).map(|title| {
            div()
                .dyn_style(|s| {
                    s.font_family(font())
                        .text_size(theme().font_size_small)
                        .text_color(scheme().text)
                })
                .pointer_events_none()
                .child(title)
        }))
}

/// A field to type a picture's path in, and its button. `~/` is the home folder.
fn path_row(on_chosen: Rc<dyn Fn(String)>) -> Div {
    let typed = signal(String::new());
    let focused = signal(false);
    let use_path = Rc::new(move || {
        let path = typed.get_untracked().trim().to_owned();
        let path = match (path.strip_prefix("~/"), home()) {
            (Some(rest), Some(home)) => home.join(rest).display().to_string(),
            _ => path,
        };
        if path.is_empty() {
            return;
        }
        on_chosen(path);
        typed.set(String::new());
    });
    let on_submit = use_path.clone();
    let field = div()
        .flex_1()
        .min_w(0.0)
        .max_w(PATH_FIELD_WIDTH)
        .h(24.0)
        .flex()
        .flex_row()
        .items_center()
        .px(6.0_f32)
        .border(1.0_f32)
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
        .child(
            text_input()
                .value(typed)
                .placeholder("/path/to/picture.jpg")
                .access(|a| a.label("Picture path"))
                .flex_1()
                .min_w(0.0)
                .on_focus_change(move |on| focused.set(on))
                .on_submit(move |_| on_submit())
                .dyn_style(|s| {
                    let c = scheme();
                    s.font_family(font())
                        .text_size(theme().font_size)
                        .text_color(c.text)
                        .caret_color(c.text)
                }),
        );
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(8.0_f32)
        .child(field)
        .child(cp_button("Use this", move || use_path()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anti_webui::core::Ui;
    use anti_webui::core::event::WindowEvent;
    use anti_webui::core::geometry::{PointF, Scale, SizeI};
    use anti_webui::core::tree::with_doc;
    use std::cell::Cell;

    #[test]
    fn the_collection_wraps_and_submits_stored_values() {
        let grid = node_ref();
        let chosen = Rc::new(Cell::new(None));
        let seen = chosen.clone();
        let mut ui = Ui::new(move || {
            collection_grid(
                "Theme default",
                memo(String::new),
                Rc::new(PathBuf::new),
                Rc::new(move |value| seen.set(Some(value))),
            )
            .w_full()
            .node_ref(grid)
        });
        for width in [320, 260] {
            ui.handle_event(WindowEvent::Resized {
                size: SizeI::new(width, 600),
                scale: Scale::ONE,
            });
            ui.update();
            let (default, first) = with_doc(|doc| {
                let tiles = &doc.get(grid.get().unwrap()).unwrap().children;
                assert_eq!(tiles.len(), COLLECTION.len() + 1);
                let bounds = |index: usize| doc.get(tiles[index]).unwrap().abs;
                (bounds(0), bounds(1))
            });
            assert_eq!(default.y == first.y, width == 320);
            for (bounds, expected) in [(first, COLLECTION[0].0), (default, "")] {
                for pressed in [true, false] {
                    ui.handle_event(WindowEvent::PointerButton {
                        position: PointF::new(bounds.x as f32 + 10.0, bounds.y as f32 + 10.0),
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::default(),
                        time: 0,
                    });
                }
                assert_eq!(chosen.take().as_deref(), Some(expected));
            }
        }
    }
}
