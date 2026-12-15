use super::{files, preview};
use crate::control_panel::note;
use crate::theme::scheme;
use crate::ui::{cp_button, cp_link, desktop_icon, themed_scroll_gutter};
use anti_webui::prelude::*;
use std::process::Command;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Entry {
    uri: String,
    path: String,
    date: String,
}

fn entry(line: &str) -> Option<Entry> {
    let (uri, attrs) = line.split_once('\t')?;
    if !uri.starts_with("trash:///") {
        return None;
    }
    let path = attrs.split_once("\ttrash::orig-path=")?.1;
    let (path, date) = path
        .rsplit_once(" trash::deletion-date=")
        .unwrap_or((path, ""));
    Some(Entry {
        uri: uri.into(),
        path: path.into(),
        date: date.replace('T', " "),
    })
}

fn gio(args: &[&str]) -> Result<String, String> {
    let out = Command::new("gio")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn list() -> Result<Vec<Entry>, String> {
    let output = gio(&[
        "list",
        "-u",
        "-h",
        "-a",
        "trash::orig-path,trash::deletion-date",
        "trash:///",
    ])?;
    let mut entries = output.lines().filter_map(entry).collect::<Vec<_>>();
    if entries.len() != output.lines().count() {
        return Err(
            "Some locations are not available. Open the file manager to view all items.".into(),
        );
    }
    entries.sort_by(|a, b| b.date.cmp(&a.date).then(a.path.cmp(&b.path)));
    Ok(entries)
}

type Rows = Arc<Vec<Entry>>;

#[derive(Clone, Copy)]
struct Bin {
    rows: Signal<Option<Rows>>,
    message: Signal<String>,
    confirm: Signal<bool>,
    page: Signal<usize>,
}

impl Bin {
    fn refresh(self, restore: Option<Rows>) {
        self.confirm.set(false);
        self.rows.set(None);
        self.message.set(
            if restore.is_some() {
                "Restoring…"
            } else {
                "Loading…"
            }
            .into(),
        );
        crate::background::off_thread(
            move || {
                let mut message = String::new();
                if let Some(selected) = restore {
                    let current: std::collections::HashSet<_> = list()?.into_iter().collect();
                    for item in selected.iter() {
                        if !current.contains(item) {
                            message = "The Recycle Bin changed. Check the remaining items.".into();
                            break;
                        }
                        // GIO refuses an occupied destination unless --force is given.
                        if let Err(e) = gio(&["trash", "--restore", &item.uri]) {
                            message = e;
                            break;
                        }
                    }
                }
                list().map(|rows| (rows, message))
            },
            move |result: Result<_, String>| {
                let (rows, message) = result.unwrap_or_else(|e| (Vec::new(), e));
                self.message.set(message);
                self.page.set(0);
                self.rows.set(Some(Arc::new(rows)));
                files::refresh();
            },
        );
    }

    fn body(self, rows: Rows) -> Div {
        const SIZE: usize = 40;
        let page = self.page.get();
        let mut bar = div()
            .flex()
            .flex_row()
            .gap(8.0_f32)
            .items_center()
            .child(cp_button("Refresh", move || self.refresh(None)));
        if !rows.is_empty() {
            if self.confirm.get() {
                let all = rows.clone();
                bar = bar
                    .child(cp_button(
                        format!("Restore {} items?", rows.len()),
                        move || self.refresh(Some(all.clone())),
                    ))
                    .child(cp_button("Cancel", move || self.confirm.set(false)));
            } else {
                bar = bar.child(cp_button("Restore all", move || self.confirm.set(true)));
            }
        }
        if page > 0 {
            bar = bar.child(cp_button("Previous", move || self.page.set(page - 1)));
        }
        if (page + 1) * SIZE < rows.len() {
            bar = bar.child(cp_button("Next", move || self.page.set(page + 1)));
        }
        let mut list = div().flex().flex_col().gap(12.0_f32);
        if rows.is_empty() && self.message.get().is_empty() {
            list = list.child(note("The Recycle Bin is empty."));
        }
        for item in rows.iter().skip(page * SIZE).take(SIZE) {
            let one = Arc::new(vec![item.clone()]);
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(10.0_f32)
                    .child(desktop_icon("file", 24.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(0.0)
                            .flex()
                            .flex_col()
                            .child(text(item.path.clone()))
                            .child(note(item.date.clone())),
                    )
                    .child(cp_link("Restore", false, move || {
                        self.refresh(Some(one.clone()))
                    })),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(14.0_f32)
            .size_full()
            .child(bar)
            .child(themed_scroll_gutter(list).flex_1().min_h(0.0))
    }
}

pub(super) fn open() {
    let options = WindowOptions::new()
        .title("Recycle Bin")
        .size(740, 500)
        .top_level()
        .background(untrack(|| scheme().page));
    open_window(options, || {
        let bin = Bin {
            rows: signal(None),
            message: signal(String::new()),
            confirm: signal(false),
            page: signal(0),
        };
        bin.refresh(None);
        preview::frame(false)
            .child(crate::control_panel::note_text(move || bin.message.get()))
            .child(div().flex_1().min_h(0.0).child(dyn_view(move || {
                bin.rows
                    .get()
                    .map(|rows| bin.body(rows))
                    .unwrap_or_else(div)
            })))
            .child(cp_link("Open in file manager", false, || {
                files::open_path("trash:///")
            }))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_keeps_the_uri_distinct_from_the_original_path() {
        let line = "trash:///report%202.1\t12\t(regular)\ttrash::orig-path=/home/me/report 2 trash::deletion-date=2026-12-11T08:30:01";
        let row = entry(line).unwrap();
        assert_eq!(row.uri, "trash:///report%202.1");
        assert_eq!(row.path, "/home/me/report 2");
        assert_eq!(row.date, "2026-12-11 08:30:01");
        assert!(entry(&line.replace("trash:///", "file:///")).is_none());
    }
}
