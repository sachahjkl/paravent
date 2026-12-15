//! The Properties window of icons of the desktop: the icon and the name, the type and the
//! program that opens it, the folder, the sizes and the dates. A window for each opening, as the
//! Explorer's. What the disk says is read on workers: the dates at once, the size of what a
//! folder holds when it is summed. See `src/md/features/file-menu.md`.

use super::file_types::{self, FOLDER_DESCRIPTION};
use super::files::Item;
use crate::theme::{field_radius, scheme, theme};
use crate::ui::{cp_button, cp_default_button, font, shell_icon};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const WIDTH: i32 = 380;
const HEIGHT: i32 = 470;
/// The column of the labels.
const LABEL_WIDTH: f32 = 96.0;
const ICON_SIZE: f32 = 32.0;

/// The dates of one file or folder, in seconds since 1970.
#[derive(Clone, Copy, Debug, Default)]
struct Dates {
    created: Option<i64>,
    modified: Option<i64>,
    accessed: Option<i64>,
}

/// What a set of files and folders adds up to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sum {
    size: u64,
    on_disk: u64,
    files: u64,
    folders: u64,
}

fn dates_of(path: &Path) -> Dates {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Dates::default();
    };
    let secs = |t: std::io::Result<std::time::SystemTime>| {
        t.ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
    };
    Dates {
        created: secs(meta.created()),
        modified: secs(meta.modified()),
        accessed: secs(meta.accessed()),
    }
}

/// Adds what is at `path` to `sum`: a folder and all it holds, links not followed. The folders
/// given are not counted, only those inside them.
fn add_up(path: &Path, sum: &mut Sum, top: bool) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if meta.is_dir() {
        if !top {
            sum.folders += 1;
        }
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                add_up(&entry.path(), sum, false);
            }
        }
    } else {
        sum.files += 1;
        sum.size += meta.len();
        sum.on_disk += meta.blocks() * 512;
    }
}

/// A size as the Explorer writes it: three figures and a unit, then the bytes in full.
fn size_text(bytes: u64) -> String {
    let full = grouped(bytes);
    let units = ["KB", "MB", "GB", "TB"];
    if bytes == 1 {
        return "1 byte (1 byte)".to_owned();
    }
    if bytes < 1024 {
        return format!("{full} bytes ({full} bytes)");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    value /= 1024.0;
    while value >= 1000.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    // Cut, not rounded, to three figures.
    let digits = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    let scale = 10f64.powi(digits);
    let shown = (value * scale).floor() / scale;
    format!(
        "{shown:.prec$} {} ({full} bytes)",
        units[unit],
        prec = digits as usize
    )
}

/// A number with a comma between each group of three figures.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "3 files, 1 folder".
fn count_text(files: u64, folders: u64) -> String {
    let plural = |n: u64, one: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{} {one}s", grouped(n))
        }
    };
    format!("{}, {}", plural(files, "file"), plural(folders, "folder"))
}

fn date_text(unix: Option<i64>) -> String {
    let Some(unix) = unix else {
        return String::new();
    };
    let t = LocalTime::at(unix);
    format!(
        "{}, {}",
        crate::status::long_date(&t),
        crate::status::short_time(&t)
    )
}

/// Opens the Properties window of `items` (the system icons are left out).
pub fn open(items: Vec<Item>) {
    let items: Vec<Item> = items.into_iter().filter(|i| !i.kind.is_system()).collect();
    let Some(first) = items.first() else { return };
    let title = if items.len() == 1 {
        format!("{} Properties", first.label())
    } else {
        "Properties".to_owned()
    };
    let options = WindowOptions::new()
        .title(title)
        .size(WIDTH, HEIGHT)
        .top_level()
        .background(untrack(|| scheme().page));
    open_window(options, move || view(Rc::new(items)));
}

fn view(items: Rc<Vec<Item>>) -> Div {
    let one = items.len() == 1;
    let first = items[0].clone();
    let paths: Vec<PathBuf> = items.iter().map(|i| PathBuf::from(&i.path)).collect();
    let any_folder = items.iter().any(Item::is_dir);

    // The dates of one icon, at once; what the icons add up to, which for a folder takes a
    // walk through all it holds.
    let dates = signal(None::<Dates>);
    let sum = signal(None::<Sum>);
    if one {
        let path = paths[0].clone();
        crate::background::off_thread(move || dates_of(&path), move |d| dates.set(Some(d)));
    }
    let walked = paths.clone();
    crate::background::off_thread(
        move || {
            let mut s = Sum::default();
            for path in &walked {
                add_up(path, &mut s, true);
            }
            s
        },
        move |s| sum.set(Some(s)),
    );

    let files_count = items.iter().filter(|i| !i.is_dir()).count() as u64;
    let folders_count = items.len() as u64 - files_count;
    let heading = if one {
        first.label()
    } else {
        count_text(files_count, folders_count)
    };
    let icon = first.icon();
    let location = super::files::parent_of(&first.path);
    let same_folder = items
        .iter()
        .all(|i| super::files::parent_of(&i.path) == location);

    let mut rows: Vec<Div> = vec![header(icon, heading), rule()];

    // The type, and what opens it.
    let descriptions: Vec<&str> = items
        .iter()
        .map(|i| i.file_type.description.as_str())
        .collect();
    let type_text = if one {
        let d = &first.file_type.description;
        if first.is_dir() || first.suffix.is_empty() {
            d.clone()
        } else {
            format!("{d} (.{})", first.suffix)
        }
    } else if descriptions.iter().all(|d| *d == descriptions[0]) {
        format!("All of type {}", descriptions[0])
    } else {
        "Multiple types".to_owned()
    };
    let label = if one && !first.is_dir() {
        "Type of file:"
    } else {
        "Type:"
    };
    rows.push(fact(label, type_text));
    let all_files = items
        .iter()
        .all(|i| i.kind == super::files::Kind::File && i.link.is_none());
    let one_type = items
        .iter()
        .all(|i| i.file_type.mime == first.file_type.mime);
    if all_files && one_type && first.file_type.description != FOLDER_DESCRIPTION {
        rows.push(opens_with(items.clone()));
    }
    rows.push(rule());

    // Where, and how big.
    rows.push(fact(
        "Location:",
        if one || !same_folder {
            location
        } else {
            format!("All in {location}")
        },
    ));
    if let Some(target) = first.link.clone().filter(|_| one) {
        rows.push(fact("Target:", target));
    }
    let waiting = || "Calculating\u{2026}".to_owned();
    rows.push(fact_live("Size:", move || {
        sum.get().map_or_else(waiting, |s| size_text(s.size))
    }));
    rows.push(fact_live("Size on disk:", move || {
        sum.get().map_or_else(waiting, |s| size_text(s.on_disk))
    }));
    if any_folder {
        rows.push(fact_live("Contains:", move || {
            sum.get()
                .map_or_else(waiting, |s| count_text(s.files, s.folders))
        }));
    }

    if one {
        rows.push(rule());
        rows.push(fact_live("Created:", move || {
            date_text(dates.get().and_then(|d| d.created))
        }));
        if !first.is_dir() {
            rows.push(fact_live("Modified:", move || {
                date_text(dates.get().and_then(|d| d.modified))
            }));
            rows.push(fact_live("Accessed:", move || {
                date_text(dates.get().and_then(|d| d.accessed))
            }));
        }
    }

    let root = node_ref();
    set_timeout(std::time::Duration::ZERO, move || root.focus());
    div()
        .size_full()
        .flex()
        .flex_col()
        .focusable()
        .node_ref(root)
        .on_key_down(|e| {
            if matches!(e.key, Key::Named(NamedKey::Escape | NamedKey::Enter)) {
                e.prevent_default();
                close_window();
            }
        })
        .dyn_style(|s| {
            let c = scheme();
            s.bg(c.page)
                .font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text)
        })
        .child(
            div()
                .flex_1()
                .min_h(0.0)
                .flex()
                .flex_col()
                .gap(8.0_f32)
                .p(14.0_f32)
                .children(rows),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .px(14.0_f32)
                .pb(12.0_f32)
                .child(cp_default_button("OK", close_window).w(75.0)),
        )
}

/// The icon and, in a field, the name.
fn header(icon: String, name: String) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(12.0_f32)
        .child(
            div()
                .w(LABEL_WIDTH - 12.0)
                .child(shell_icon(icon, ICON_SIZE)),
        )
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .h(22.0)
                .px(4.0_f32)
                .flex()
                .items_center()
                .border(1.0_f32)
                .overflow_clip()
                .whitespace_nowrap()
                .dyn_style(|s| {
                    let c = scheme();
                    s.bg(c.field)
                        .border_color(c.menu_divider)
                        .rounded(field_radius())
                })
                .child(name),
        )
}

/// The line between groups.
fn rule() -> Div {
    div().h(1.0).dyn_style(|s| s.bg(scheme().menu_divider))
}

fn fact(label: &'static str, value: String) -> Div {
    fact_live(label, move || value.clone())
}

/// A label and its value, which can change.
fn fact_live(label: &'static str, value: impl Fn() -> String + 'static) -> Div {
    div()
        .flex()
        .flex_row()
        .items_start()
        .child(div().flex_none().w(LABEL_WIDTH).child(label))
        .child(div().flex_1().min_w(0.0).child(text(value)))
}

/// "Opens with:", the program's icon and name, and Change….
fn opens_with(items: Rc<Vec<Item>>) -> Div {
    let types = items[0].file_type.types.clone();
    let program = memo(move || file_types::programs_for(&types).0.into_iter().next());
    let change = cp_button("Change\u{2026}", move || {
        super::open_with::open(items.to_vec(), true)
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .child(div().flex_none().w(LABEL_WIDTH).child("Opens with:"))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .flex()
                .flex_row()
                .items_center()
                .gap(6.0_f32)
                .child(shell_icon(
                    move || program.get().and_then(|p| p.icon).unwrap_or_default(),
                    16.0,
                ))
                .child(text(move || {
                    program
                        .get()
                        .map_or_else(|| "No program".to_owned(), |p| p.name)
                })),
        )
        .child(change.w(75.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_the_explorer_writes_them() {
        assert_eq!(size_text(0), "0 bytes (0 bytes)");
        assert_eq!(size_text(1), "1 byte (1 byte)");
        assert_eq!(size_text(1023), "1,023 bytes (1,023 bytes)");
        assert_eq!(size_text(1240), "1.21 KB (1,240 bytes)");
        assert_eq!(size_text(4096), "4.00 KB (4,096 bytes)");
        assert_eq!(size_text(150_000), "146 KB (150,000 bytes)");
        assert_eq!(size_text(5_000_000), "4.76 MB (5,000,000 bytes)");
        assert_eq!(count_text(1, 0), "1 file, 0 folders");
        assert_eq!(count_text(1200, 1), "1,200 files, 1 folder");
    }
}
