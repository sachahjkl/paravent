//! What the Start menu's search box and the launcher find (QML `Search`): the programs, the
//! Control Panel's tasks and the files, as rows ready to show, and the list of those rows.
//!
//! Before anything is typed, the rows are the programs started last, as many as the Control
//! Panel says, then every program by name: the launcher shows them, the Start menu shows its
//! own lists instead. While typing: the programs that match (the names fuzzily, then every typed
//! word in the other fields: `src/md/features/program-search.md`),
//! the Control Panel's tasks, then the files of the home folder whose names hold what is typed.
//!
//! The ranking runs in a task for each query; an answer to an older query is dropped, and the
//! rows of the last answer stay until the next one comes.

use crate::apps::{Latest, Program, ProgramIndex};
use crate::control_panel::state::find_tasks;
use crate::fuzzy;
use crate::paths::asset;
use crate::power::quoted;
use crate::settings::{home, settings};
use crate::theme::{item_radius, scheme, theme};
use crate::ui::{
    MenuLine, RowLook, marked_text, menu_row, rich_tooltip, shell_icon, with_context_menu,
};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::time::Duration;

/// The most programs a search lists.
const PROGRAM_LIMIT: usize = 8;
/// The most Control Panel tasks a search lists.
const TASK_LIMIT: usize = 5;
/// The most files a search lists.
const FILE_LIMIT: usize = 8;
/// The files are looked for this long after the last key.
const FILE_WAIT: Duration = Duration::from_millis(250);
/// The fewest characters the files are looked for with.
const FILE_MIN_CHARS: usize = 2;

/// What a row of the results stands for.
#[derive(Clone, PartialEq)]
pub(super) enum Found {
    /// The title of a group: not a choice.
    Heading(&'static str),
    /// Boxed: an application is many times the size of the other rows.
    Program(Box<Application>),
    /// A Control Panel task: what it says, and the page it opens.
    Task { text: String, page: String },
    /// A file or a folder, by path.
    File(String),
}

/// A row of the results. `pick` numbers the rows that can be chosen; a heading has none.
#[derive(Clone, PartialEq)]
pub(super) struct Row {
    pub found: Found,
    pub pick: Option<usize>,
    /// The letters of its label the typed text matched, highlighted (`fuzzy`).
    pub marks: Vec<usize>,
    /// For a program, the letters of its other fields the typed words matched.
    pub detail: DetailMarks,
}

/// The letters of a program's description, categories and keywords that the typed words
/// matched (indices in characters), highlighted on its row and in its tooltip. Computed with the
/// ranking, in its task.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct DetailMarks {
    /// In the text [`description`] gives.
    pub description: Vec<usize>,
    /// By the place in `Application::categories`, in the trimmed text.
    pub categories: Vec<Vec<usize>>,
    /// By the place in `Application::keywords`, in the trimmed text.
    pub keywords: Vec<Vec<usize>>,
}

impl DetailMarks {
    fn of(app: &Application, words: &[String]) -> Self {
        let each = |list: &[String]| list.iter().map(|s| word_marks(s.trim(), words)).collect();
        Self {
            description: description(app)
                .map(|d| word_marks(d, words))
                .unwrap_or_default(),
            categories: each(&app.categories),
            keywords: each(&app.keywords),
        }
    }
}

/// A search: what is typed, and what it finds. Each search box has its own.
#[derive(Clone, Copy)]
pub(super) struct Search {
    pub query: Signal<String>,
    pub rows: Memo<Vec<Row>>,
    pub pick_count: Memo<usize>,
}

/// The program's icon, a name of the icon theme or a file.
pub(super) fn app_icon(app: &Application) -> String {
    app.icon
        .clone()
        .unwrap_or_else(|| "application-x-executable".to_owned())
}

/// The last part of a path.
fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

/// Opens a file with the program the desktop chose for it (a folder in the file manager).
pub(super) fn open_file(path: &str) {
    crate::programs::run(&format!("xdg-open {}", quoted(path)));
}

/// What a query found, ranked in a task: the programs and the Control Panel's tasks, each with
/// the letters matched.
#[derive(Clone, Default, PartialEq)]
struct Ranked {
    /// The query, trimmed.
    query: String,
    programs: Vec<(Found, Vec<usize>, DetailMarks)>,
    tasks: Vec<(Found, Vec<usize>)>,
}

/// The files `fd` found for a query, ranked.
#[derive(Clone, Default, PartialEq)]
struct Files {
    /// The query, trimmed.
    query: String,
    found: Vec<(Found, Vec<usize>)>,
}

/// The rows of groups: a heading over each group that has rows, the rows numbered for the pick.
#[derive(Default)]
struct Rows {
    out: Vec<Row>,
    pick: usize,
}

impl Rows {
    fn group(&mut self, title: &'static str, list: impl IntoIterator<Item = (Found, Vec<usize>)>) {
        self.group_marked(
            title,
            list.into_iter()
                .map(|(found, marks)| (found, marks, DetailMarks::default())),
        );
    }

    fn group_marked(
        &mut self,
        title: &'static str,
        list: impl IntoIterator<Item = (Found, Vec<usize>, DetailMarks)>,
    ) {
        let mut list = list.into_iter().peekable();
        if list.peek().is_none() {
            return;
        }
        self.out.push(Row {
            found: Found::Heading(title),
            pick: None,
            marks: Vec::new(),
            detail: DetailMarks::default(),
        });
        for (found, marks, detail) in list {
            self.out.push(Row {
                found,
                pick: Some(self.pick),
                marks,
                detail,
            });
            self.pick += 1;
        }
    }
}

impl Search {
    pub fn new() -> Self {
        let query = signal(String::new());
        let typed = memo(move || query.with(|q| q.trim().to_owned()));
        let files = signal(Files::default());
        let ranked = signal(Ranked::default());
        find_files(typed, files);
        rank_queries(typed, ranked);
        let recent_count = memo(|| settings().with(|s| s.launcher_recent_count).max(0) as usize);
        let rows = memo(move || {
            let typed = typed.get();
            let mut rows = Rows::default();
            let plain = |a: Application| (Found::Program(Box::new(a)), Vec::new());
            if typed.is_empty() {
                let recent = crate::apps::recent_programs();
                rows.group(
                    "Recent",
                    recent.into_iter().take(recent_count.get()).map(plain),
                );
                let index = crate::apps::program_index();
                rows.group(
                    "All Programs",
                    index.programs.iter().map(|p| plain(p.entry.clone())),
                );
            } else {
                ranked.with(|r| {
                    rows.group_marked("Programs", r.programs.iter().cloned());
                    rows.group("Control Panel", r.tasks.iter().cloned());
                });
                files.with(|f| {
                    if f.query == typed {
                        rows.group("Files", f.found.iter().cloned());
                    }
                });
            }
            rows.out
        });
        let pick_count = memo(move || rows.with(|r| r.iter().filter(|r| r.pick.is_some()).count()));
        Self {
            query,
            rows,
            pick_count,
        }
    }

    /// Something is typed.
    pub fn active(&self) -> bool {
        self.query.with(|q| !q.trim().is_empty())
    }

    /// The row with that pick number.
    pub fn row_at(&self, pick: usize) -> Option<Row> {
        untrack(|| {
            self.rows
                .with(|r| r.iter().find(|r| r.pick == Some(pick)).cloned())
        })
    }

    /// Return in a search box: the row picked, else the text run as a command, as Run... does.
    /// `true` when something was done.
    pub fn accept(&self, pick: usize) -> bool {
        if !untrack(|| self.active()) {
            return false;
        }
        let count = untrack(|| self.pick_count.get());
        if count > 0
            && let Some(row) = self.row_at(pick.min(count - 1))
        {
            choose(&row);
            return true;
        }
        crate::apps::run_typed(&self.query.get_untracked())
    }
}

/// Does what a row stands for: starts the program, opens the task's page, or opens the file.
pub(super) fn choose(row: &Row) {
    match &row.found {
        Found::Heading(_) => {}
        Found::Program(app) => crate::apps::launch(app),
        Found::Task { page, .. } => crate::control_panel::open_page(page),
        Found::File(path) => open_file(path),
    }
}

/// Ranks the programs and the Control Panel's tasks in a task each time the query (or the
/// programs) change. An answer to an older query is dropped.
fn rank_queries(typed: Memo<String>, ranked: Signal<Ranked>) {
    let latest = Latest::new();
    effect(move || {
        let query = typed.get();
        let index = crate::apps::program_index();
        let ticket = latest.next();
        if query.is_empty() {
            ranked.set_if_changed(Ranked::default());
            return;
        }
        // A copy for the task; a new launch does not need to sort the results again.
        let launches = crate::apps::launch_counts();
        task(move || rank(&query, &index, &launches)).then(move |found| {
            if latest.is_current(ticket) {
                ranked.set_if_changed(found);
            }
        });
    });
}

/// What `typed` (trimmed, not empty) finds. It goes over every program: run it in a task.
/// `launches`: how often each program (by id) was started from the shell.
fn rank(typed: &str, index: &ProgramIndex, launches: &HashMap<String, i64>) -> Ranked {
    let query = fold(typed.trim());
    let words = query_words(typed);
    let mut fuzzy: Vec<Option<(u32, Vec<usize>)>> = vec![None; index.programs.len()];
    for m in fuzzy::rank(typed, index.programs.iter().enumerate(), |(_, p)| {
        p.entry.name.clone()
    }) {
        fuzzy[m.item.0] = Some((m.score, m.marks));
    }
    let mut placed: Vec<(Place, usize)> = index
        .programs
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let app = &p.entry;
            let place = place(
                &query,
                &words,
                &app.name,
                &Haystack::of(p),
                fuzzy[i].as_ref().map(|(score, _)| *score),
                launches.get(&app.id).copied().unwrap_or(0),
            )?;
            Some((place, i))
        })
        .collect();
    placed.sort_unstable();
    let programs = placed
        .into_iter()
        .take(PROGRAM_LIMIT)
        .map(|(_, i)| {
            let app = index.programs[i].entry.clone();
            let marks = fuzzy[i].take().map(|(_, marks)| marks).unwrap_or_default();
            let detail = DetailMarks::of(&app, &words);
            (Found::Program(Box::new(app)), marks, detail)
        })
        .collect();
    let tasks = find_tasks(typed)
        .into_iter()
        .take(TASK_LIMIT)
        .map(|f| {
            let found = Found::Task {
                text: f.task.text.to_string(),
                page: f.task.page.to_string(),
            };
            (found, f.marks)
        })
        .collect();
    Ranked {
        query: typed.to_owned(),
        programs,
        tasks,
    }
}

/// The tiers, as `Haystack::fields` holds them, best first. A program's tier is the worst
/// field one of the typed words needed.
const NAME: usize = 0;
const ALIASES: usize = 1;
const ABOUT: usize = 2;
const COMMAND: usize = 3;

/// The typed words, folded ([`fold`]).
fn query_words(typed: &str) -> Vec<String> {
    typed.split_whitespace().map(fold).collect()
}

/// A character as the search compares it: in lower case, without its accent ("É": "e"), a
/// combining mark dropped. Each character folds on its own, so that a match maps back to the
/// characters of the text as written. Nucleo's table maps one letter to one letter (as its own
/// matching of the names does), and a ligature ("œ", "ß") stays one letter: no place moves.
fn fold_char(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase()
        .map(nucleo_matcher::chars::normalize)
        .filter(|c| !is_combining(*c))
}

/// A text folded letter by letter ([`fold_char`]).
fn fold(text: &str) -> String {
    text.chars().flat_map(fold_char).collect()
}

/// A combining accent: text written decomposed ("e" then U+0301) carries its accent this way.
fn is_combining(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036f}')
}

/// The words a program can be found by, in lower case, by tier: its name; its generic name and
/// keywords; its comment and categories; its command and desktop file id.
#[derive(Default)]
struct Haystack {
    fields: [Vec<String>; 4],
}

impl Haystack {
    fn of(program: &Program) -> Self {
        let app = &program.entry;
        let mut hay = Self::default();
        hay.add(NAME, &app.name);
        hay.add(ALIASES, app.generic_name.as_deref().unwrap_or_default());
        for keyword in &app.keywords {
            hay.add(ALIASES, keyword);
        }
        hay.add(ABOUT, app.comment.as_deref().unwrap_or_default());
        for category in &app.categories {
            hay.add(ABOUT, category);
        }
        hay.add(
            COMMAND,
            command_name(program.exec.as_deref().unwrap_or_default()),
        );
        hay.add(COMMAND, app.id.trim_end_matches(".desktop"));
        hay
    }

    fn add(&mut self, tier: usize, text: &str) {
        self.fields[tier].extend(field_words(text));
    }

    /// The tier `words` (in lower case) need, or `None` when one of them matches nowhere. A
    /// word matches the start of a word of a field.
    #[cfg(test)]
    fn tier(&self, words: &[String]) -> Option<usize> {
        self.found(words).map(|(tier, _)| tier)
    }

    /// The tier `words` (in lower case) need, and whether one of them is a whole word of that
    /// tier's fields; `None` when one of them matches nowhere.
    fn found(&self, words: &[String]) -> Option<(usize, bool)> {
        let mut worst = 0;
        for word in words {
            let best = self
                .fields
                .iter()
                .position(|field| field.iter().any(|w| w.starts_with(word.as_str())))?;
            worst = worst.max(best);
        }
        let whole = words
            .iter()
            .any(|word| self.fields[worst].iter().any(|w| w == word));
        Some((worst, whole))
    }
}

/// The words of a field, folded (see [`word_spans`], [`fold`]).
fn field_words(text: &str) -> Vec<String> {
    word_spans(text).into_iter().map(|(_, w)| fold(w)).collect()
}

/// The words of a field as written, each with the place of its first character: split at each
/// character that is not a letter, a digit or a combining accent, a CamelCase word also giving
/// its parts (`TextEditor`: `TextEditor`, `Text`, `Editor`). The ranking and the marks both read
/// these, so that a mark shows exactly what found the program.
fn word_spans(text: &str) -> Vec<(usize, &str)> {
    let mut runs = Vec::new();
    let mut start: Option<(usize, usize)> = None;
    for (count, (byte, c)) in text.char_indices().enumerate() {
        if c.is_alphanumeric() || is_combining(c) {
            start.get_or_insert((byte, count));
        } else if let Some((from, at)) = start.take() {
            runs.push((at, &text[from..byte]));
        }
    }
    if let Some((from, at)) = start {
        runs.push((at, &text[from..]));
    }
    let mut out = Vec::new();
    for (at, word) in runs {
        out.push((at, word));
        let mut parts = Vec::new();
        let (mut part_byte, mut part_char) = (0, 0);
        let mut last_lower = false;
        for (i, (byte, c)) in word.char_indices().enumerate() {
            if c.is_uppercase() && last_lower {
                parts.push((at + part_char, &word[part_byte..byte]));
                (part_byte, part_char) = (byte, i);
            }
            last_lower = c.is_lowercase() || c.is_ascii_digit();
        }
        if !parts.is_empty() {
            parts.push((at + part_char, &word[part_byte..]));
            out.extend(parts);
        }
    }
    out
}

/// How many characters at the start of `word` (as written) the typed word (folded) matches,
/// case and accents ignored; `None` when `word` does not start with it.
fn matched_chars(word: &str, typed: &str) -> Option<usize> {
    // Folded letter by letter: a letter can fold to more than one ("İ") or to none (a
    // combining accent), and the count stays one of the letters as written.
    let mut folded = String::new();
    let mut letters = word.chars();
    let mut count = 0;
    for c in letters.by_ref() {
        count += 1;
        folded.extend(fold_char(c));
        if folded.len() >= typed.len() {
            break;
        }
    }
    if !folded.starts_with(typed) {
        return None;
    }
    // The accents written after the last letter matched belong to it.
    Some(
        count
            + letters
                .take_while(|c| fold_char(*c).next().is_none())
                .count(),
    )
}

/// The characters of `text` that the typed words (in lower case) match at the start of a word,
/// sorted, each once.
fn word_marks(text: &str, words: &[String]) -> Vec<usize> {
    let mut marks = BTreeSet::new();
    for (at, word) in word_spans(text) {
        for typed in words {
            if let Some(n) = matched_chars(word, typed) {
                marks.extend(at..at + n);
            }
        }
    }
    marks.into_iter().collect()
}

/// The file name of the program an `Exec` line runs, past an `env` and its `NAME=value` words.
/// The rest of the line (`/nix/store/…/bin`, the arguments) is the same for many programs.
fn command_name(exec: &str) -> &str {
    let mut rest = exec.trim_start();
    loop {
        // A word in double quotes can hold spaces (`"/opt/My App/app" %F`).
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        let name = word.rsplit('/').next().unwrap_or(word);
        if word.is_empty() || !(name == "env" || word.contains('=')) {
            return name;
        }
        rest = after.trim_start();
    }
}

/// What a program is, for its row: the comment, else the generic name; none when it is only the
/// name again.
pub(super) fn description(app: &Application) -> Option<&str> {
    describe(
        &app.name,
        app.comment.as_deref(),
        app.generic_name.as_deref(),
    )
}

fn describe<'a>(name: &str, comment: Option<&'a str>, generic: Option<&'a str>) -> Option<&'a str> {
    [comment, generic]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .filter(|s| s.to_lowercase() != name.trim().to_lowercase())
}

/// Where a program goes in the results; the smaller comes first. The fields compare in their
/// order (see `src/md/features/program-search.md`).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    /// 0: the name is the query; 1: it starts with the query; 2: every word starts a word of
    /// the name and one is a whole word of it; 3: every word starts a word of the name; 4: a
    /// fuzzy match of the name; 5 and on: `ALIASES`, `ABOUT`, `COMMAND`.
    class: u8,
    /// In a tier of the other fields: no typed word is a whole word of the tier's fields.
    partial: bool,
    /// Nucleo's score of a fuzzy match, the higher the better.
    score: Reverse<u32>,
    /// In characters.
    name_length: usize,
    launches: Reverse<i64>,
    /// In lower case.
    name: String,
}

/// The place of a program named `name`, or `None` when the query does not find it. `query` is
/// the trimmed typed text folded ([`fold`]), `words` its words; `fuzzy` nucleo's score of the
/// name; `launches` how often it was started from the shell.
fn place(
    query: &str,
    words: &[String],
    name: &str,
    hay: &Haystack,
    fuzzy: Option<u32>,
    launches: i64,
) -> Option<Place> {
    let lower = fold(name.trim());
    let found = hay.found(words);
    let (class, partial, score) = if lower == query {
        (0, false, 0)
    } else if lower.starts_with(query) {
        (1, false, 0)
    } else if let Some((NAME, whole)) = found {
        (if whole { 2 } else { 3 }, false, 0)
    } else if let Some(score) = fuzzy {
        (4, false, score)
    } else {
        let (tier, whole) = found?;
        (4 + tier as u8, !whole, 0)
    };
    Some(Place {
        class,
        partial,
        score: Reverse(score),
        name_length: lower.chars().count(),
        launches: Reverse(launches),
        name: lower,
    })
}

/// Keep one snapshot while the user refines a query. On large home folders a
/// bounded snapshot alone misses names, so search beyond it with a targeted walk.
const INDEX_LIMIT: usize = 50_000;

fn names(home: &std::path::Path, pattern: &str, limit: usize) -> Vec<String> {
    let Ok(out) = std::process::Command::new("fd")
        .args([
            "--print0",
            "--max-results",
            &limit.to_string(),
            "--ignore-case",
            "--",
        ])
        .arg(pattern)
        .arg(home)
        .output()
    else {
        return Vec::new();
    };
    out.stdout
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .filter_map(|s| std::str::from_utf8(s).ok())
        .map(|s| s.trim_end_matches('/').to_owned())
        .collect()
}

fn find_files(typed: Memo<String>, files: Signal<Files>) {
    use std::sync::{Arc, OnceLock};
    let pending: Rc<Cell<Option<Timeout>>> = Rc::default();
    let index = std::cell::RefCell::new(Arc::new(OnceLock::new()));
    let enabled = memo(|| settings().with(|s| s.file_search));
    let generation = Rc::new(Cell::new(0_u64));
    effect(move || {
        let wanted = typed.get();
        let ticket = generation.get().wrapping_add(1);
        generation.set(ticket);
        if let Some(t) = pending.take() {
            t.cancel();
        }
        if !enabled.get() || wanted.is_empty() {
            index.replace(Arc::new(OnceLock::new()));
            files.set_if_changed(Files::default());
            return;
        }
        if wanted.chars().count() < FILE_MIN_CHARS {
            return;
        }
        let Some(home) = home() else { return };
        let snapshot = index.borrow().clone();
        let latest = generation.clone();
        pending.set(Some(set_timeout(FILE_WAIT, move || {
            task(move || {
                let paths = snapshot.get_or_init(|| names(&home, "", INDEX_LIMIT));
                let mut matches = fuzzy::rank(&wanted, paths, |p| file_name(p));
                let extra;
                if paths.len() >= INDEX_LIMIT {
                    extra = names(&home, &fuzzy::file_pattern(&wanted), 256);
                    matches.extend(fuzzy::rank(&wanted, &extra, |p| file_name(p)));
                    matches.sort_by_key(|m| Reverse(m.score));
                }
                let mut seen = BTreeSet::new();
                let found = matches
                    .into_iter()
                    .filter(|m| seen.insert(m.item))
                    .take(FILE_LIMIT)
                    .map(|m| (Found::File(m.item.clone()), m.marks))
                    .collect();
                Files {
                    query: wanted,
                    found,
                }
            })
            .then(move |found| {
                if files.is_alive() && latest.get() == ticket {
                    files.set_if_changed(found);
                }
            });
        })));
    });
}

/// The menu of a program, on a right click: open it, and pin it to the taskbar or the Start
/// menu, or take it off. `done` runs after Open.
pub(super) fn program_lines(app: &Application, done: fn()) -> Vec<MenuLine> {
    let pinned = crate::apps::is_pinned(app);
    let on_taskbar = crate::apps::is_taskbar_pinned(app);
    let (open, taskbar, start) = (app.clone(), app.clone(), app.clone());
    vec![
        MenuLine::item("Open", move || {
            crate::apps::launch(&open);
            done();
        }),
        MenuLine::separator(),
        MenuLine::item(
            if on_taskbar {
                "Unpin from Taskbar"
            } else {
                "Pin to Taskbar"
            },
            move || crate::apps::set_taskbar_pinned(&taskbar, !on_taskbar),
        ),
        MenuLine::item(
            if pinned {
                "Unpin from Start Menu"
            } else {
                "Pin to Start Menu"
            },
            move || crate::apps::set_pinned(&start, !pinned),
        ),
    ]
}

/// The rows of a search: a heading over each group, then its rows, the one picked lit; with
/// nothing found while typing, "Run “…”", which Return runs. Choosing a row runs `done`.
/// `program_menus`: a program row has its menu on a right click (the Start menu's).
pub(super) fn results(search: Search, pick: Signal<usize>, done: fn(), program_menus: bool) -> Div {
    // Keyed: a row whose key stays keeps its node, so that only new rows are built.
    let list = div().flex().flex_col().child(for_each(
        move || search.rows.get(),
        row_key,
        move |row| result_row(row, pick, done, program_menus),
    ));
    let run = show(
        move || search.active() && search.pick_count.get() == 0,
        move || {
            menu_row(
                asset("icons/run.png").to_string_lossy().into_owned(),
                move || {
                    format!(
                        "Run \u{201C}{}\u{201D}",
                        search.query.with(|q| q.trim().to_owned())
                    )
                },
                RowLook::default(),
                || true,
            )
            .on_click(move |_| {
                if search.accept(0) {
                    done();
                }
            })
        },
    );
    div().flex().flex_col().child(list).child(run)
}

/// What a row is built from: its kind, what it stands for, its pick and its marks.
type RowKey = (u8, String, Option<usize>, Vec<usize>, DetailMarks);

fn row_key(row: &Row) -> RowKey {
    let (kind, what) = match &row.found {
        Found::Heading(title) => (0, (*title).to_owned()),
        Found::Program(app) => (1, format!("{}\n{}", app.id, app.name)),
        Found::Task { page, text } => (2, format!("{page}:{text}")),
        Found::File(path) => (3, path.clone()),
    };
    (kind, what, row.pick, row.marks.clone(), row.detail.clone())
}

fn result_row(row: Row, pick: Signal<usize>, done: fn(), program_menus: bool) -> Div {
    let (icon, label) = match &row.found {
        Found::Heading(title) => (String::new(), (*title).to_owned()),
        Found::Program(app) => (app_icon(app), app.name.clone()),
        Found::Task { text, .. } => (
            asset("icons/control-panel.png")
                .to_string_lossy()
                .into_owned(),
            text.clone(),
        ),
        Found::File(path) => (crate::apps::file_icon(path), file_name(path)),
    };
    let heading = matches!(row.found, Found::Heading(_));
    let mine = row.pick;
    let selected = move || mine.is_some() && mine == Some(pick.get());
    let el = node_ref();
    // The picked row is kept in sight as the keys move the pick.
    effect(move || {
        if selected() {
            el.scroll_into_view();
        }
    });
    let chosen = row.clone();
    let line = menu_row(
        icon,
        label,
        RowLook {
            heading,
            marks: row.marks.clone(),
            description: match &row.found {
                Found::Program(app) => description(app).unwrap_or_default().to_owned(),
                _ => String::new(),
            },
            description_marks: row.detail.description.clone(),
            ..Default::default()
        },
        selected,
    )
    .node_ref(el);
    if heading {
        return line;
    }
    let line = match &row.found {
        Found::Program(app) => {
            let app = app.clone();
            let detail = row.detail.clone();
            // Beside the row: away from the list and from the typed text above it.
            rich_tooltip(line, Placement::RightStart, TOOLTIP_WIDTH, move || {
                program_details(&app, &detail)
            })
        }
        _ => line,
    };
    let line = line.on_click(move |_| {
        choose(&chosen);
        done();
    });
    match (&row.found, program_menus) {
        (Found::Program(app), true) => {
            let app = app.clone();
            with_context_menu(line, move || program_lines(&app, done))
        }
        _ => line,
    }
}

/// The widest a program's tooltip gets.
const TOOLTIP_WIDTH: f32 = 360.0;
/// The size of the icon in a program's tooltip.
const TOOLTIP_ICON: f32 = 48.0;

/// What a program's tooltip shows: its icon, its name, its whole description, then what its
/// `.desktop` file says of it, the letters the typed words matched highlighted. An empty part is
/// left out.
fn program_details(app: &Application, detail: &DetailMarks) -> Div {
    let about = description(app).map(str::to_owned);
    let head = div()
        .flex()
        .flex_row()
        .items_start()
        .gap(10.0_f32)
        .child(shell_icon(app_icon(app), TOOLTIP_ICON))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .flex()
                .flex_col()
                .gap(3.0_f32)
                .child(
                    div()
                        .dyn_style(|s| {
                            s.font_family(crate::ui::font())
                                .font_weight(FontWeight::BOLD)
                                .text_size(theme().font_size + 1.0)
                        })
                        .child(app.name.clone()),
                )
                .child(about.clone().map(|words| {
                    div()
                        .dyn_style(|s| {
                            s.font_family(crate::ui::font())
                                .text_size(theme().font_size)
                        })
                        .child(marked_text(&words, &detail.description))
                })),
        );
    // Each text trimmed, as `DetailMarks` marks it.
    fn marked<'a>(
        list: &'a [String],
        marks: &'a [Vec<usize>],
    ) -> impl Iterator<Item = (&'a str, &'a [usize])> {
        list.iter()
            .enumerate()
            .map(move |(i, s)| (s.trim(), marks.get(i).map_or(&[][..], Vec::as_slice)))
            .filter(|(s, _)| !s.is_empty())
    }
    let categories: Vec<(&str, &[usize])> = marked(&app.categories, &detail.categories).collect();
    // A keyword that is also a category is said once.
    let keywords: Vec<(&str, &[usize])> = marked(&app.keywords, &detail.keywords)
        .filter(|(k, _)| !categories.iter().any(|(c, _)| c.eq_ignore_ascii_case(k)))
        .collect();
    let generic = app
        .generic_name
        .as_deref()
        .map(str::trim)
        .filter(|g| {
            !g.is_empty()
                && !g.eq_ignore_ascii_case(app.name.trim())
                && about.as_deref().is_none_or(|a| !g.eq_ignore_ascii_case(a))
        })
        .map(str::to_owned);
    div()
        .flex()
        .flex_col()
        .gap(6.0_f32)
        .child(head)
        .child(chips(&categories, true))
        .child(chips(&keywords, false))
        .child(generic.map(|g| div().child(g)))
        .child(app.terminal.then(|| div().child("Runs in a terminal")))
        .child(
            div()
                .dyn_style(|s| s.text_color(scheme().text_muted))
                .child(app.id.clone()),
        )
}

/// Words as small chips in a row that wraps: filled for the categories, outlined for the
/// keywords. `None` for no words.
fn chips(words: &[(&str, &[usize])], filled: bool) -> Option<Div> {
    if words.is_empty() {
        return None;
    }
    let row = div().flex().flex_row().flex_wrap().gap(4.0_f32);
    Some(words.iter().fold(row, |row, (word, marks)| {
        row.child(
            div()
                .px(5.0_f32)
                .py(1.0_f32)
                .border(1.0_f32)
                .whitespace_nowrap()
                .dyn_style(move |s| {
                    let c = scheme();
                    let s = s.rounded(item_radius()).border_color(c.selection_border);
                    if filled { s.bg(c.selection) } else { s }
                })
                .child(marked_text(word, marks)),
        )
    }))
}

/// The search box's placeholder, in the scheme's own colour: the field's own one is a fainter
/// copy of the text's colour.
pub(super) fn placeholder(
    query: Signal<String>,
    words: &'static str,
    size: impl Fn() -> f32 + 'static,
) -> Div {
    div()
        .absolute()
        .inset(0.0)
        .flex()
        .items_center()
        .overflow_clip()
        .whitespace_nowrap()
        .pointer_events_none()
        .dyn_style(move |s| {
            let s = s
                .font_family(crate::ui::font())
                .text_size(size())
                .text_color(scheme().placeholder);
            if query.with(String::is_empty) {
                s
            } else {
                s.hidden()
            }
        })
        .child(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_of_shorter_names_then_launches_then_names() {
        let named = |n: &str, launches| (n.to_owned(), named_only(n), launches);
        let programs = [
            named("Foot Server", 0),
            named("Foot Client", 3),
            named("Footnotes", 0),
        ];
        assert_eq!(
            order("foot", &programs),
            ["Footnotes", "Foot Client", "Foot Server"]
        );
    }

    /// A program with a name and nothing else.
    fn named_only(name: &str) -> Haystack {
        hay(name, "", &[], "", &[], "", "")
    }

    /// The names of `programs` (name, fields, launches) in the order `typed` puts them, those it
    /// does not find left out. Nucleo gives the fuzzy scores, as in `rank`.
    fn order(typed: &str, programs: &[(String, Haystack, i64)]) -> Vec<String> {
        let query = typed.trim().to_lowercase();
        let words = query_words(typed);
        let mut fuzzy = vec![None; programs.len()];
        for m in fuzzy::rank(typed, programs.iter().enumerate(), |(_, p)| p.0.clone()) {
            fuzzy[m.item.0] = Some(m.score);
        }
        let mut placed: Vec<(Place, &str)> = programs
            .iter()
            .enumerate()
            .filter_map(|(i, (name, hay, launches))| {
                Some((
                    place(&query, &words, name, hay, fuzzy[i], *launches)?,
                    name.as_str(),
                ))
            })
            .collect();
        placed.sort();
        placed.into_iter().map(|(_, n)| n.to_owned()).collect()
    }

    fn program(name: &str, hay: Haystack) -> (String, Haystack, i64) {
        (name.to_owned(), hay, 0)
    }

    #[test]
    fn the_exact_name_comes_before_the_longer_ones() {
        let programs = [
            program("Foot Server", named_only("Foot Server")),
            program("Foot Client", named_only("Foot Client")),
            program("Foot", named_only("Foot")),
        ];
        assert_eq!(
            order("foot", &programs),
            ["Foot", "Foot Client", "Foot Server"]
        );
    }

    #[test]
    fn a_name_that_starts_with_the_query_comes_before_a_name_word() {
        let programs = [
            program("VS Code", named_only("VS Code")),
            program("Codec", named_only("Codec")),
            program("Code", named_only("Code")),
        ];
        assert_eq!(order("code", &programs), ["Code", "Codec", "VS Code"]);
    }

    #[test]
    fn a_name_word_comes_before_a_description() {
        let programs = [
            program("Apache", hay("Apache", "", &[], "HTTP server", &[], "", "")),
            program("Foot Server", named_only("Foot Server")),
        ];
        assert_eq!(order("server", &programs), ["Foot Server", "Apache"]);
    }

    #[test]
    fn a_whole_keyword_comes_before_a_keyword_start() {
        let programs = [
            program("Alpha", hay("Alpha", "", &["editors"], "", &[], "", "")),
            program("Zulu", hay("Zulu", "", &["editor"], "", &[], "", "")),
        ];
        assert_eq!(order("editor", &programs), ["Zulu", "Alpha"]);
    }

    #[test]
    fn all_words_in_the_name_come_before_one_in_the_description() {
        let programs = [
            program("Text", hay("Text", "", &[], "A small editor", &[], "", "")),
            program("Zed Text Editor", named_only("Zed Text Editor")),
        ];
        assert_eq!(order("text editor", &programs), ["Zed Text Editor", "Text"]);
    }

    /// A program's fields as `Haystack::of` reads them.
    fn hay(
        name: &str,
        generic: &str,
        keywords: &[&str],
        comment: &str,
        categories: &[&str],
        exec: &str,
        id: &str,
    ) -> Haystack {
        let mut h = Haystack::default();
        h.add(NAME, name);
        h.add(ALIASES, generic);
        for k in keywords {
            h.add(ALIASES, k);
        }
        h.add(ABOUT, comment);
        for c in categories {
            h.add(ABOUT, c);
        }
        h.add(COMMAND, command_name(exec));
        h.add(COMMAND, id.trim_end_matches(".desktop"));
        h
    }

    fn gedit() -> Haystack {
        hay(
            "gedit",
            "",
            &["notepad"],
            "Edit text files",
            &["GNOME", "GTK", "Utility", "TextEditor"],
            "/nix/store/abc-gedit-46/bin/gedit %U",
            "org.gnome.gedit.desktop",
        )
    }

    fn tier(h: &Haystack, typed: &str) -> Option<usize> {
        h.tier(&query_words(typed))
    }

    #[test]
    fn every_typed_word_must_match_somewhere() {
        let h = gedit();
        // Neither word is in the name: "text" from the comment, "editor" from a category.
        assert_eq!(tier(&h, "text editor"), Some(ABOUT));
        assert_eq!(tier(&h, "Text   EDITOR"), Some(ABOUT));
        assert_eq!(tier(&h, "text browser"), None);
    }

    #[test]
    fn a_program_takes_the_tier_its_worst_word_needs() {
        let h = gedit();
        assert_eq!(tier(&h, "ged"), Some(NAME));
        assert_eq!(tier(&h, "notepad"), Some(ALIASES));
        assert_eq!(tier(&h, "gedit notepad"), Some(ALIASES));
        assert_eq!(tier(&h, "utility"), Some(ABOUT));
        assert_eq!(tier(&h, "gnome"), Some(ABOUT));
        assert_eq!(tier(&h, "org"), Some(COMMAND));
    }

    #[test]
    fn a_word_matches_the_start_of_a_word_only() {
        let h = gedit();
        // Not "dit" inside "gedit" nor "Edit", not the store path of the command.
        assert_eq!(tier(&h, "dit"), None);
        assert_eq!(tier(&h, "store"), None);
        assert_eq!(tier(&h, "bin"), None);
        assert_eq!(tier(&h, "desktop"), None);
    }

    #[test]
    fn camel_case_words_give_their_parts() {
        assert_eq!(
            field_words("TextEditor; GTK"),
            ["texteditor", "text", "editor", "gtk"]
        );
        assert_eq!(
            field_words("LibreOffice-calc"),
            ["libreoffice", "libre", "office", "calc"]
        );
    }

    fn marks(text: &str, typed: &str) -> Vec<usize> {
        word_marks(text, &query_words(typed))
    }

    #[test]
    fn marks_each_typed_word_at_a_word_start() {
        // "text" at 5, "fil" at 10; "dit" is inside "Edit" and marks nothing.
        assert_eq!(
            marks("Edit text files", "TEXT fil dit"),
            [5, 6, 7, 8, 10, 11, 12]
        );
        assert_eq!(marks("Edit text files", "browser"), Vec::<usize>::new());
    }

    #[test]
    fn overlapping_matches_mark_each_letter_once() {
        assert_eq!(marks("Edit text", "te text t"), [5, 6, 7, 8]);
    }

    #[test]
    fn camel_case_parts_are_marked() {
        assert_eq!(marks("TextEditor", "edi"), [4, 5, 6]);
        assert_eq!(marks("TextEditor", "texted"), [0, 1, 2, 3, 4, 5]);
        assert_eq!(marks("LibreOffice Calc", "off ca"), [5, 6, 7, 12, 13]);
    }

    #[test]
    fn marks_are_characters_not_bytes() {
        // "É" is two bytes: "texte" starts at the 11th character, not the 12th byte.
        assert_eq!(marks("Éditeur de texte", "édi TEX"), [0, 1, 2, 11, 12, 13]);
        assert_eq!(
            word_spans("Éditeur de texte"),
            [(0, "Éditeur"), (8, "de"), (11, "texte")]
        );
    }

    #[test]
    fn accents_and_case_are_ignored_both_ways() {
        assert_eq!(marks("Éditeur de texte", "edi"), [0, 1, 2]);
        assert_eq!(marks("Editeur", "édi"), [0, 1, 2]);
        assert_eq!(marks("Éditeur", "EDITEUR"), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(field_words("Éditeur"), field_words("editeur"));
        assert_eq!(fold("Éditeur"), "editeur");
    }

    #[test]
    fn a_decomposed_accent_stays_with_its_letter() {
        // "E" then a combining acute: one word, and the accent marked with its letter.
        assert_eq!(marks("E\u{301}diteur de", "edi de"), [0, 1, 2, 3, 9, 10]);
    }

    #[test]
    fn ligatures_and_long_lower_cases_keep_the_places() {
        // "œ", "ß" stay one letter; "İ" folds to two letters but is one character.
        assert_eq!(marks("Œuvre édition", "edi"), [6, 7, 8]);
        assert_eq!(marks("Œuvre", "œu"), [0, 1]);
        assert_eq!(marks("Straße Maß", "maß"), [7, 8, 9]);
        assert_eq!(marks("İstanbul İzmir", "izm"), [9, 10, 11]);
    }

    #[test]
    fn the_order_ignores_accents() {
        let programs = [
            program("Editeurs", named_only("Editeurs")),
            program("Éditeur", named_only("Éditeur")),
        ];
        assert_eq!(order("editeur", &programs), ["Éditeur", "Editeurs"]);
        assert_eq!(order("ÉDITEUR", &programs), ["Éditeur", "Editeurs"]);
    }

    #[test]
    fn the_command_is_the_program_s_file_name() {
        assert_eq!(
            command_name("/nix/store/x-firefox/bin/firefox %u"),
            "firefox"
        );
        assert_eq!(
            command_name("env GDK_BACKEND=x11 /usr/bin/foo --bar"),
            "foo"
        );
        assert_eq!(command_name("\"/opt/My App/app\" %F"), "app");
        assert_eq!(command_name(""), "");
    }

    #[test]
    fn the_description_is_the_comment_else_the_generic_name_never_the_name() {
        assert_eq!(
            describe("Firefox", Some("Browse the Web"), Some("Web Browser")),
            Some("Browse the Web")
        );
        assert_eq!(
            describe("Firefox", Some("  "), Some("Web Browser")),
            Some("Web Browser")
        );
        assert_eq!(describe("Files", Some("files"), None), None);
        assert_eq!(describe("Files", None, None), None);
    }

    #[test]
    fn groups_have_a_heading_and_numbered_rows() {
        let mut rows = Rows::default();
        let file = |p: &str| (Found::File(p.to_owned()), Vec::new());
        rows.group("Empty", Vec::new());
        rows.group("Files", vec![file("/a"), file("/b")]);
        rows.group("More", vec![file("/c")]);
        let picks: Vec<Option<usize>> = rows.out.iter().map(|r| r.pick).collect();
        assert_eq!(picks, [None, Some(0), Some(1), None, Some(2)]);
        assert!(rows.out[0].found == Found::Heading("Files"));
    }
}
