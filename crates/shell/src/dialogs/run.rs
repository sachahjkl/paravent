//! The Run dialog (Super+R), as Windows 7 shows it (QML `RunDialog`, `RunState`): a normal
//! window that the compositor frames, moves and resizes, with the run icon and the sentence,
//! the Open field with the history under its arrow, then OK and Cancel. See
//! `src/md/features/run-dialog.md`.
//!
//! The field starts with the last command, selected. Typing opens the suggestions under it
//! (`completion`): the history, the programs, the commands of `PATH`, the names of a path; the
//! first one that continues the text completes it inline, the rest selected. Down and Up move in
//! the suggestions, Tab (or Right on a picked one) puts one in the field, Return runs the picked
//! one, else the text. Without suggestions, Down, F4 or the arrow opens the history. Escape
//! closes the list, then the dialog. What
//! a line does follows from its first word: an address opens, an executable file or a program
//! of `PATH` runs (the whole line, through the shell), another path that exists opens. A
//! command whose program cannot be found stays in the field, with a message under it.
//!
//! The history and the suggestions are popups under the field: they can leave the window, and
//! the compositor flips them over the field at the bottom of the screen.

mod completion;

use super::frame::button_band;
use super::run_close;
use crate::apps::{Latest, run_in_order};
use crate::paths::{asset, state_dir};
use crate::theme::{item_radius, scheme, theme};
use crate::ui::{cp_button, dark_look, font, ink_asset, marked_text, popup_frame, shell_icon};
use anti_webui::prelude::*;
use completion::{Entry, Kind, Suggestion};
use serde_json::Value;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// How many commands the history keeps, as Windows' RunMRU.
const HISTORY_KEPT: usize = 26;
/// The window's size when it opens, and the smallest the user can make it.
pub const WIDTH: i32 = 420;
pub const HEIGHT: i32 = 196;
pub const MIN_WIDTH: i32 = 340;
pub const MIN_HEIGHT: i32 = 180;
/// The space between the field and its lists.
const LIST_GAP: i32 = 2;
/// The height of the field, and of a row of the history.
const FIELD_HEIGHT: f32 = 24.0;
const HISTORY_ROW_HEIGHT: f32 = 20.0;
/// The width of the field's arrow.
const ARROW_WIDTH: f32 = 18.0;
/// The arrow under the pointer or while the list is open.
const ARROW_HOT_DARK: Color = rgb(0x2a4660);
const ARROW_HOT_LIGHT: Color = rgb(0xe3f4fc);
/// The chosen row of the history, its text, and the selection in the field: Windows' blue.
const PICKED: Color = rgb(0x3399ff);
const PICKED_TEXT: Color = Color::WHITE;
/// The "Cannot find" message.
const NOT_FOUND_DARK: Color = rgb(0xff8a80);
const NOT_FOUND_LIGHT: Color = rgb(0xc42b1c);
/// The band of buttons.
const BAND_DARK: Color = rgb(0x1b242d);
const BAND_LIGHT: Color = rgb(0xf0f0f0);

const SENTENCE: &str = "Type the name of a program, folder, document, or Internet resource, and it will be opened for you.";

// ----- the history -------------------------------------------------------------------------------

fn history_path() -> PathBuf {
    state_dir().join("run-history.json")
}

/// The commands run from the dialog, last first. It reads the disk: call it on a worker thread.
fn load_history() -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(history_path()) else {
        return Vec::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Array(list)) => list
            .into_iter()
            .map(|v| match v {
                Value::String(s) => s,
                other => other.to_string(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Puts `command` first in the history, once, and writes it out, on the writer thread.
fn remember(command: &str) {
    let command = command.to_owned();
    run_in_order(move || {
        let mut list = load_history();
        list.retain(|entry| *entry != command);
        list.insert(0, command);
        list.truncate(HISTORY_KEPT);
        let path = history_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, Value::from(list).to_string());
    });
}

// ----- running -----------------------------------------------------------------------------------

/// Prints what to do with the first word: open, run or missing.
const DECIDE: &str = r#"w=$1
case $w in "~") w=$HOME ;; "~/"*) w=$HOME/${w#"~/"} ;; esac
case $w in
  [a-zA-Z]*:*) echo open ;;
  /*|./*|../*|"$HOME"*)
    if [ -f "$w" ] && [ -x "$w" ]; then echo run
    elif [ -e "$w" ]; then echo open
    else echo missing; fi ;;
  *) if command -v -- "$w" >/dev/null; then echo run; else echo missing; fi ;;
esac"#;

fn home() -> PathBuf {
    crate::settings::home().unwrap_or_else(|| PathBuf::from("/"))
}

/// `~` and `~/...` in the home folder, for xdg-open.
fn expand_home(text: &str) -> String {
    let home = home().to_string_lossy().into_owned();
    if text == "~" {
        home
    } else if let Some(rest) = text.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        text.to_owned()
    }
}

/// Starts a program from the home folder, in a scope of its own (`crate::spawn`).
fn spawn_detached(program: &str, args: &[&str]) {
    let argv: Vec<String> = std::iter::once(program)
        .chain(args.iter().copied())
        .map(str::to_owned)
        .collect();
    crate::spawn::start_program(&argv, Some(&home()));
}

/// What to do with the line, from its first word: "open", "run" or "missing".
fn decide(line: &str) -> Task<String> {
    let word = line.split_whitespace().next().unwrap_or("").to_owned();
    task(move || {
        std::process::Command::new("sh")
            .args(["-c", DECIDE, "sh", &word])
            .current_dir(home())
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_else(|_| "missing".into())
    })
}

// ----- the dialog --------------------------------------------------------------------------------

/// What the dialog holds while it is open.
#[derive(Clone, Copy)]
struct State {
    history: Signal<Vec<String>>,
    typed: Signal<String>,
    list_open: Signal<bool>,
    /// The history row picked with the keys or the pointer while the list is open.
    pick: Signal<usize>,
    /// The last line that could not be found, for the message.
    not_found: Signal<String>,
    field: NodeRef,
    /// What was typed, without the inline completion: what the suggestions match.
    query: Signal<String>,
    suggestions: Signal<Vec<Suggestion>>,
    /// The suggestion picked with the keys or the pointer; none until then.
    chosen: Signal<Option<usize>>,
    /// Escape closed the suggestions: the next edit opens them again.
    hushed: Signal<bool>,
    /// The applications and the commands of `PATH`, made once in a task when the dialog opens.
    sources: Signal<Arc<Vec<Suggestion>>>,
    /// The suggestions are found in a task per query: only the last answer counts.
    ranking: Latest,
    /// The query of the last edit, when it made the text longer: its answer completes the field.
    inline_wanted: Signal<Option<String>>,
    /// The names of the folder last read for a path, and the folder being read.
    listing: Signal<Option<(PathBuf, Arc<Vec<Entry>>)>>,
    listing_wanted: Signal<Option<PathBuf>>,
    /// The field with its arrow: the lists hang from it.
    combo: NodeRef,
}

impl State {
    /// Puts `text` in the field, all of it selected, and gives the field the keyboard.
    fn fill(&self, text: &str, last_length: &Cell<usize>) {
        self.field.set_text(text, (0, text.len()));
        self.typed.set(text.to_owned());
        last_length.set(text.chars().count());
        self.field.focus();
    }

    /// Closes the history and the suggestions; the next edit opens the suggestions again.
    fn close_lists(&self) {
        self.list_open.set(false);
        self.hushed.set(true);
    }

    fn choose(&self, index: usize, last_length: &Cell<usize>) {
        let Some(entry) = self.history.with_untracked(|h| h.get(index).cloned()) else {
            return;
        };
        self.list_open.set(false);
        self.hushed.set(true);
        self.fill(&entry, last_length);
    }

    /// Opens or closes the history, on its first row.
    fn toggle_list(&self) {
        self.pick.set(0);
        let any = self.history.with_untracked(|h| !h.is_empty());
        self.list_open.update(|open| *open = !*open && any);
    }

    /// The suggestions show: something matches, and neither the history nor Escape hides them.
    fn suggesting(&self) -> bool {
        !self.list_open.get() && !self.hushed.get() && self.suggestions.with(|s| !s.is_empty())
    }

    /// Finds the suggestions of the query again, in a task; they come with none picked.
    fn refresh(&self) {
        if !self.query.is_alive() {
            return;
        }
        let query = self.query.get_untracked();
        let ticket = self.ranking.next();
        let work: Box<dyn FnOnce() -> Vec<Suggestion> + Send> = if query.trim().is_empty() {
            self.show_found(ticket, &query, Vec::new());
            return;
        } else if let Some((dir, start)) = completion::split_path(&query) {
            let folder = completion::resolve_dir(dir, &home());
            let entries = self.listing.with_untracked(|l| match l {
                Some((read, entries)) if *read == folder => Some(entries.clone()),
                _ => None,
            });
            let Some(entries) = entries else {
                self.read_folder(folder);
                self.show_found(ticket, &query, Vec::new());
                return;
            };
            let (dir, start) = (dir.to_owned(), start.to_owned());
            Box::new(move || completion::path_suggestions(&dir, &start, &entries))
        } else {
            let history = self.history.get_untracked();
            let sources = self.sources.get_untracked();
            let query = query.clone();
            Box::new(move || {
                let recent = completion::history_suggestions(&history);
                completion::rank(&query, recent.iter().chain(sources.iter()))
            })
        };
        let state = *self;
        task(work).then(move |found| state.show_found(ticket, &query, found));
    }

    /// Shows the suggestions found for `query`, unless another query was asked for since. When
    /// the edit that asked made the text longer, the first one that continues it completes the
    /// field inline, the rest selected: typing on replaces it.
    fn show_found(&self, ticket: u64, query: &str, mut found: Vec<Suggestion>) {
        if !self.ranking.is_current(ticket) {
            return;
        }
        found.retain(|s| s.app.is_some() || s.text != query);
        self.chosen.set(None);
        self.suggestions.set(found);
        if self.inline_wanted.get_untracked().as_deref() != Some(query) {
            return;
        }
        self.inline_wanted.set(None);
        if self.typed.with_untracked(|t| t != query) {
            return;
        }
        let Some(full) = self
            .suggestions
            .with_untracked(|s| completion::inline(query, s))
        else {
            return;
        };
        let length = query.chars().count();
        let cut = full
            .char_indices()
            .nth(length)
            .map_or(full.len(), |(at, _)| at);
        self.field.set_text(&full, (cut, full.len()));
        self.typed.set(full);
    }

    /// Moves the pick in the suggestions: `further` to the next one, else back to the field.
    fn step(&self, further: bool) {
        let chosen = self.chosen.get_untracked();
        let shown = self.suggestions.with_untracked(Vec::len);
        self.chosen.set(if further {
            Some(chosen.map_or(0, |i| (i + 1).min(shown.saturating_sub(1))))
        } else {
            chosen.and_then(|i| i.checked_sub(1))
        });
    }

    /// Reads the names of `folder` in a task, then finds the suggestions again, unless another
    /// folder is wanted by then.
    fn read_folder(&self, folder: PathBuf) {
        if self.listing_wanted.get_untracked().as_ref() == Some(&folder) {
            return;
        }
        self.listing_wanted.set(Some(folder.clone()));
        let state = *self;
        let wanted = folder.clone();
        task(move || completion::list_dir(&wanted)).then(move |entries| {
            if !state.query.is_alive()
                || state.listing_wanted.get_untracked().as_ref() != Some(&folder)
            {
                return;
            }
            state.listing_wanted.set(None);
            state.listing.set(Some((folder, Arc::new(entries))));
            state.refresh();
        });
    }

    /// Puts a suggestion in the field, the caret at its end, and finds the suggestions of it:
    /// the names inside a folder.
    fn take(&self, index: usize, last_length: &Cell<usize>) {
        let Some(text) = self
            .suggestions
            .with_untracked(|s| s.get(index).map(|s| s.text.clone()))
        else {
            return;
        };
        self.field.set_text(&text, (text.len(), text.len()));
        self.typed.set(text.clone());
        last_length.set(text.chars().count());
        self.inline_wanted.set(None);
        self.query.set(text);
        self.hushed.set(false);
        self.refresh();
    }
}

/// Opens the Run window while `wanted` says so, and closes it when it stops saying so. Closing
/// the window from its frame calls [`run_close`]. Call once, from `dialogs::install`.
pub fn follow(wanted: impl Fn() -> bool + 'static) {
    let wanted = memo(wanted);
    let window: Rc<std::cell::RefCell<Option<WindowHandle>>> = Rc::default();
    effect(move || {
        let open = window.borrow().as_ref().is_some_and(WindowHandle::is_open);
        if wanted.get() == open {
            return;
        }
        if open {
            if let Some(handle) = window.borrow_mut().take() {
                handle.close();
            }
            return;
        }
        let options = WindowOptions::new()
            .title("Run")
            .size(WIDTH, HEIGHT)
            .min_size(MIN_WIDTH, MIN_HEIGHT)
            .top_level()
            .background(untrack(|| scheme().page));
        let handle = open_window(options, || {
            on_cleanup(run_close);
            view()
        });
        *window.borrow_mut() = Some(handle);
    });
}

/// The content of the Run window: the page, its room, then the band of buttons.
fn view() -> Div {
    let state = State {
        history: signal(Vec::new()),
        typed: signal(String::new()),
        list_open: signal(false),
        pick: signal(0usize),
        not_found: signal(String::new()),
        field: node_ref(),
        query: signal(String::new()),
        suggestions: signal(Vec::new()),
        chosen: signal(None),
        hushed: signal(false),
        sources: signal(Arc::new(Vec::new())),
        ranking: Latest::new(),
        inline_wanted: signal(None),
        listing: signal(None),
        listing_wanted: signal(None),
        combo: node_ref(),
    };
    // The applications and the commands of `PATH`: the commands are read from the disk, the
    // programs' `Exec` lines come from the index.
    let index = untrack(crate::apps::program_index);
    task(move || {
        let commands = completion::scan_commands(&completion::path_dirs());
        let programs = index
            .programs
            .iter()
            .filter_map(|p| Some((&p.entry, p.exec.as_deref()?)));
        completion::sources(programs, &commands)
    })
    .then(move |sources| {
        if state.query.is_alive() {
            state.sources.set(Arc::new(sources));
            if !state.hushed.get_untracked() && !state.query.with_untracked(String::is_empty) {
                state.refresh();
            }
        }
    });
    // The length before the last edit: completion follows typing, not deleting.
    let last_length = Rc::new(Cell::new(0));
    // The history, read in a task. The field then starts with the last command, unless
    // something was typed by then.
    {
        let last_length = last_length.clone();
        request_frame(move |_| state.field.focus());
        task(load_history).then(move |history| {
            let first = history.first().cloned().unwrap_or_default();
            state.history.set(history);
            if state.typed.with_untracked(String::is_empty)
                && state.query.with_untracked(String::is_empty)
            {
                request_frame(move |_| state.fill(&first, &last_length));
            }
        });
    }
    // A second Run while the first is checked waits for it.
    let checking = Rc::new(Cell::new(false));
    let accept = Rc::new(move || {
        state.list_open.set(false);
        state.hushed.set(true);
        let line = state.typed.get_untracked().trim().to_owned();
        if line.is_empty() || checking.get() {
            return;
        }
        state.not_found.set(String::new());
        checking.set(true);
        let checking = checking.clone();
        decide(&line).then(move |verdict| {
            checking.set(false);
            match verdict.as_str() {
                "missing" => state.not_found.set(line),
                verdict => {
                    remember(&line);
                    if verdict == "open" {
                        spawn_detached("xdg-open", &[&expand_home(&line)]);
                    } else {
                        spawn_detached("sh", &["-c", &line]);
                    }
                    run_close();
                }
            }
        });
    });

    div()
        .w_full()
        .h_full()
        .flex()
        .flex_col()
        .dyn_style(|s| {
            let c = scheme();
            s.bg(c.page)
                .text_color(c.text)
                .font_family(font())
                .text_size(theme().font_size)
        })
        // A press anywhere in the window closes the lists, as a press elsewhere closes a menu.
        .on_pointer_down(move |_| state.close_lists())
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(14.0_f32)
                .pt(16.0_f32)
                .px(14.0_f32)
                .pb(14.0_f32)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(14.0_f32)
                        .child(
                            img(asset("icons/run.png"))
                                .flex_none()
                                .size(32.0)
                                .object_fit(ObjectFit::Contain),
                        )
                        .child(div().flex_1().min_w(0.0).child(SENTENCE)),
                )
                .child(open_row(state, last_length, accept.clone()))
                .child(not_found_line(state)),
        )
        // The room a taller window gives: the buttons stay at the bottom.
        .child(div().flex_1().min_h(0.0))
        .child(button_band(
            (BAND_DARK, BAND_LIGHT),
            None,
            fragment([
                cp_button("OK", {
                    let accept = accept.clone();
                    move || accept()
                })
                .into_view(),
                cp_button("Cancel", run_close).into_view(),
            ]),
        ))
}

/// "Open:" and the field, with its arrow and the history under it.
fn open_row(state: State, last_length: Rc<Cell<usize>>, accept: Rc<dyn Fn()>) -> Div {
    let field_ui = Interaction::new();
    let keys_length = last_length.clone();
    let list_length = last_length.clone();
    // Runs a suggestion: an application as the Start menu starts it, anything else as if typed.
    let run_suggestion: Rc<dyn Fn(usize)> = {
        let last_length = last_length.clone();
        let accept = accept.clone();
        Rc::new(move |index| {
            let Some(chosen) = state.suggestions.with_untracked(|s| s.get(index).cloned()) else {
                return;
            };
            match &chosen.app {
                Some(app) => {
                    remember(&chosen.text);
                    crate::apps::launch(app);
                    run_close();
                }
                None => {
                    state.fill(&chosen.text, &last_length);
                    accept();
                }
            }
        })
    };
    let keys_run = run_suggestion.clone();
    let field = text_input()
        .value(state.typed)
        .node_ref(state.field)
        .interaction(field_ui)
        .flex_1()
        .min_w(0.0)
        .ml(5.0)
        .mr(4.0)
        .dyn_style(|s| {
            s.font_family(font())
                .text_size(theme().font_size)
                .text_color(scheme().text)
                .selection_color(PICKED)
        })
        // The window lost the keyboard: the lists, which take no grab, go with it.
        .on_focus_change(move |focused| {
            if !focused {
                state.close_lists();
            }
        })
        .on_input(move |typed| {
            state.not_found.set(String::new());
            let length = typed.chars().count();
            let grew = length > last_length.get();
            last_length.set(length);
            state.list_open.set(false);
            state.hushed.set(false);
            // Completion follows typing, not deleting: the answer completes the field.
            state.inline_wanted.set(grew.then(|| typed.to_owned()));
            state.query.set(typed.to_owned());
            state.refresh();
        })
        .on_key_down(move |e| {
            let count = state.history.with_untracked(Vec::len);
            let open = state.list_open.get_untracked();
            let suggesting = untrack(|| state.suggesting());
            let chosen = state.chosen.get_untracked();
            match e.key {
                Key::Named(NamedKey::Enter) => {
                    if open {
                        state.choose(state.pick.get_untracked(), &keys_length);
                    } else if suggesting && let Some(index) = chosen {
                        keys_run(index);
                    } else {
                        accept();
                    }
                }
                Key::Named(NamedKey::Escape) => {
                    if open {
                        state.list_open.set(false);
                    } else if suggesting {
                        state.hushed.set(true);
                    } else {
                        run_close();
                    }
                }
                Key::Named(NamedKey::ArrowUp) => {
                    if open {
                        state.pick.update(|p| *p = p.saturating_sub(1));
                    } else if suggesting {
                        state.step(false);
                    }
                }
                Key::Named(NamedKey::ArrowDown) => {
                    if open {
                        state
                            .pick
                            .update(|p| *p = (*p + 1).min(count.saturating_sub(1)));
                    } else if suggesting {
                        state.step(true);
                    } else {
                        state.pick.set(0);
                        state.list_open.set(count > 0);
                    }
                }
                Key::Named(NamedKey::Tab) if !open && suggesting => {
                    state.take(chosen.unwrap_or(0), &keys_length);
                }
                Key::Named(NamedKey::ArrowRight) if !open && suggesting && chosen.is_some() => {
                    state.take(chosen.unwrap_or(0), &keys_length);
                }
                Key::Named(NamedKey::F(4)) => state.toggle_list(),
                _ => return,
            }
            e.prevent_default();
        });

    let arrow_ui = Interaction::new();
    let arrow = div()
        .flex_none()
        .w(ARROW_WIDTH)
        .self_stretch()
        .m(1.0)
        .flex()
        .items_center()
        .justify_center()
        .interaction(arrow_ui)
        .on_pointer_down(move |e| {
            e.stop_propagation();
            state.toggle_list();
            state.field.focus();
        })
        .dyn_style(move |s| {
            if arrow_ui.hovered() || state.list_open.get() {
                s.bg(if dark_look() {
                    ARROW_HOT_DARK
                } else {
                    ARROW_HOT_LIGHT
                })
            } else {
                s.bg(Color::TRANSPARENT)
            }
        })
        .child(
            img(|| ink_asset("combo-arrow.svg"))
                .w(7.0)
                .h(4.0)
                .object_fit(ObjectFit::Contain),
        );

    let combo = div()
        .node_ref(state.combo)
        .flex()
        .flex_row()
        .items_center()
        .size_full()
        .border(1.0_f32)
        .dyn_style(move |s| {
            let c = scheme();
            s.bg(c.field).border_color(if field_ui.focused() {
                c.field_focus
            } else {
                c.field_border
            })
        })
        .child(field)
        .child(arrow);

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(10.0_f32)
        .child(
            div()
                .flex_none()
                .h(FIELD_HEIGHT)
                .flex()
                .items_center()
                .child("Open:"),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_w(0.0)
                .h(FIELD_HEIGHT)
                .child(combo)
                .child(history_list(state, list_length))
                .child(suggestion_list(state, run_suggestion)),
        )
}

/// The size of a suggestion's icon.
const SUGGESTION_ICON: f32 = 16.0;

/// A list under the field, as wide as it, in a popup: it can leave the window, and the
/// compositor flips it over the field when it does not fit under it. It takes no grab, so the
/// field keeps the keys; the dialog closes it (`State::close_lists`).
fn list_popup(state: State, list: Div) -> Popup {
    popup()
        .kind(PopupKind::List)
        .placement(Placement::BelowStart)
        .anchor(state.combo)
        .match_anchor_width()
        .gap(LIST_GAP)
        // A press between the rows keeps the list: the window's own press closes it.
        .child(list.on_pointer_down(|e| e.stop_propagation()))
}

/// The suggestions, under the field, in a popup's frame.
fn suggestion_list(state: State, run: Rc<dyn Fn(usize)>) -> Show {
    show(
        move || state.suggesting(),
        move || {
            let run = run.clone();
            let rows = popup_frame()
                .px(1.0_f32)
                .py(2.0_f32)
                .child(dyn_view(move || {
                    let rows: Vec<Div> = state
                        .suggestions
                        .get()
                        .into_iter()
                        .enumerate()
                        .map(|(i, s)| suggestion_row(state, i, s, run.clone()))
                        .collect();
                    div().flex().flex_col().children(rows)
                }));
            list_popup(state, rows)
        },
    )
}

/// The icon of a suggestion: the program's, a command's, the run icon for the history, a
/// folder's or a file's.
fn suggestion_icon(s: &Suggestion) -> String {
    let file = |name: &str| asset(name).to_string_lossy().into_owned();
    match s.kind {
        Kind::Application => crate::apps::entry_icon(s.app.as_ref()),
        Kind::Command => crate::apps::FALLBACK_ICON.to_owned(),
        Kind::Recent => file("icons/run.png"),
        Kind::Folder => file("icons/folder.png"),
        Kind::File => crate::apps::file_icon(&s.text),
    }
}

/// A suggestion: its icon, its label with the matched letters marked, and its kind, muted.
fn suggestion_row(state: State, index: usize, s: Suggestion, run: Rc<dyn Fn(usize)>) -> Div {
    let lit = move || state.chosen.get() == Some(index);
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(7.0_f32)
        .mx(1.0)
        .px(4.0_f32)
        .border(1.0_f32)
        .on_hover(move |on| {
            if on {
                state.chosen.set(Some(index));
            }
        })
        .on_pointer_down(move |e| {
            e.stop_propagation();
            run(index);
        })
        .dyn_style(move |st| {
            let t = theme();
            let c = scheme();
            let st = st.h(t.popup_item_height).rounded(item_radius());
            if lit() {
                st.bg(c.selection).border_color(c.selection_border)
            } else {
                st.bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT)
            }
        })
        .child(shell_icon(suggestion_icon(&s), SUGGESTION_ICON))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .overflow_clip()
                .whitespace_nowrap()
                .dyn_style(|st| {
                    st.font_family(font())
                        .text_size(theme().font_size)
                        .text_color(scheme().text)
                })
                .child(marked_text(&s.label, &s.marks)),
        )
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .dyn_style(|st| {
                    st.font_family(font())
                        .text_size(theme().font_size_small)
                        .text_color(scheme().text_muted)
                })
                .child(s.kind.word()),
        )
}

/// The history, under the field in a popup, while it is open.
fn history_list(state: State, last_length: Rc<Cell<usize>>) -> Show {
    show(
        move || state.list_open.get(),
        move || {
            let last_length = last_length.clone();
            let rows = div()
                .flex()
                .flex_col()
                .p(1.0_f32)
                .border(1.0_f32)
                .dyn_style(|s| {
                    let c = scheme();
                    s.bg(c.field)
                        .border_color(c.field_border)
                        .font_family(font())
                        .text_size(theme().font_size)
                })
                .child(dyn_view(move || {
                    let rows: Vec<Div> = state
                        .history
                        .get()
                        .into_iter()
                        .enumerate()
                        .map(|(i, entry)| history_row(state, i, entry, last_length.clone()))
                        .collect();
                    div().flex().flex_col().children(rows)
                }));
            list_popup(state, rows)
        },
    )
}

fn history_row(state: State, index: usize, entry: String, last_length: Rc<Cell<usize>>) -> Div {
    let picked = move || state.pick.get() == index;
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(HISTORY_ROW_HEIGHT)
        .pl(5.0_f32)
        .overflow_clip()
        .whitespace_nowrap()
        .on_hover(move |on| {
            if on {
                state.pick.set(index);
            }
        })
        .on_pointer_down(move |e| {
            e.stop_propagation();
            state.choose(index, &last_length);
        })
        .dyn_style(move |s| {
            if picked() {
                s.bg(PICKED).text_color(PICKED_TEXT)
            } else {
                s.bg(Color::TRANSPARENT).text_color(scheme().text)
            }
        })
        .child(entry)
}

/// "Cannot find …", while the line that could not be found is still in the field.
fn not_found_line(state: State) -> Div {
    div()
        .pl(50.0_f32)
        .dyn_style(move |s| {
            let shown = state.not_found.with(|missing| {
                !missing.is_empty() && state.typed.with(|typed| typed.trim() == missing.as_str())
            });
            let s = s.text_color(if dark_look() {
                NOT_FOUND_DARK
            } else {
                NOT_FOUND_LIGHT
            });
            if shown { s } else { s.hidden() }
        })
        .child(text(move || {
            let missing = state.not_found.get();
            let word = missing.split_whitespace().next().unwrap_or("");
            format!("Cannot find \u{201c}{word}\u{201d}. Check the name, then try again.")
        }))
}
