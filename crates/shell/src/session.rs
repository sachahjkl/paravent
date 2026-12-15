use crate::{
    apps, compositor,
    settings::{change, settings},
    ui::cp_button,
};
use anti_webui::prelude::*;
use serde_json::{Value, json};
use std::cell::Cell;

pub fn install() {
    let started = Cell::new(false);
    effect(move || {
        if started.get() || !compositor::available() || apps::program_index().programs.is_empty() {
            return;
        }
        started.set(true);
        let entries = settings().with_untracked(|s| {
            if !s.restore_session {
                return Vec::new();
            }
            s.saved_session
                .iter()
                .filter(|entry| entry["app"].as_str().and_then(apps::entry_for).is_some())
                .cloned()
                .collect()
        });
        compositor::request("startSession", json!(entries)).then(|reply| {
            let Some(Value::Array(rows)) = reply else {
                return;
            };
            for row in rows.iter().take(32) {
                if let Some(app) = row.as_str().and_then(apps::entry_for) {
                    let _ = app.launch_in(crate::spawn::scope_prefix(
                        app.id.trim_end_matches(".desktop"),
                    ));
                }
            }
        });
    });
}

pub fn controls() -> Div {
    let error = signal(String::new());
    let save = move || {
        compositor::request("saveSession", Value::Null).then(move |reply| {
            if !error.is_alive() {
                return;
            }
            let Some(Value::Array(mut rows)) = reply else {
                error.set("Cannot read open windows.".into());
                return;
            };
            rows.retain(|entry| entry["app"].as_str().and_then(apps::entry_for).is_some());
            if rows.is_empty() {
                error.set("No open window matches an installed program.".into());
                return;
            }
            error.set(String::new());
            change(|s| s.saved_session = rows);
        });
    };
    div()
        .flex()
        .flex_col()
        .gap(6.0_f32)
        .ml(44.0)
        .child(
            div()
                .flex()
                .flex_row()
                .gap(8.0_f32)
                .child(cp_button("Save open windows", save))
                .child(show(
                    || settings().with(|s| !s.saved_session.is_empty()),
                    move || {
                        cp_button("Forget session", move || {
                            error.set(String::new());
                            change(|s| {
                                s.saved_session.clear();
                                s.restore_session = false;
                            });
                        })
                    },
                )),
        )
        .child(crate::control_panel::note_text(move || {
            if !error.with(String::is_empty) {
                return error.get();
            }
            settings().with(|s| {
                if s.saved_session.is_empty() {
                    "No windows saved.".into()
                } else {
                    format!("Saved windows: {}", s.saved_session.len())
                }
            })
        }))
}
