//! The sticky notes of the desktop, as Windows 7's Sticky Notes: each is a plain text file in
//! `~/Notes`, and its screen, place, size and colour are a line of
//! `$XDG_STATE_HOME/paravent/notes-layout`, in z-order. See
//! `src/md/features/sticky-notes.md`.
//!
//! A note is a paper sheet with a band at the top. Drag the band to move it, to another screen
//! too, and its corner to size it. The band's + adds another note beside it and its × removes
//! this one (after a question when it has text). A right click opens its menu: the clipboard,
//! the colours, the screens, a new note, delete.

use super::files::trash_paths;
use super::icons::Desk;
use super::primary_output_name;
use crate::background::{off_thread_in, watch_folder};
use crate::paths::state_dir;
use crate::theme::corner;
use crate::ui::glyph;
use crate::ui::{MenuLine, cp_button, font, vertical_gradient};
use anti_webui::core::window::ResizeEdge;
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The size of a new note.
const NEW_WIDTH: f32 = 220.0;
const NEW_HEIGHT: f32 = 200.0;
/// The smallest a note can be made.
const MIN_WIDTH: f32 = 140.0;
const MIN_HEIGHT: f32 = 100.0;
/// The band at the top, the handle to move the note.
const BAND: f32 = 22.0;
/// The strip inside each edge that resizes the note, and the square at each corner. Both lie
/// in the margin round the text; a corner stays clear of the band's × .
const EDGE: f32 = 5.0;
const CORNER: f32 = 9.0;
/// Where a note's text starts from its sides, from its top, and ends from its bottom.
const TEXT_MARGIN: (f32, f32, f32) = (8.0, BAND + 4.0, 10.0);
/// How far from its note a new note made beside it goes.
const BESIDE: f32 = 24.0;
/// How long after the last key the text is written.
const SAVE_AFTER: Duration = Duration::from_millis(600);

/// The colours every sheet shares: a note is paper, not the theme.
const SHADOW: Color = rgba(0x00000040);
const INK: Color = rgb(0x2a2200);
/// The × under the pointer: red, as a close button.
const CLOSE_HOT: Color = rgb(0xc42b1c);
/// The question before a delete stands on the sheet, a little veiled.
const QUESTION_VEIL: Color = rgba(0xffffffb0);

/// The colour of a note: Windows 7's six.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteColor {
    Blue,
    Green,
    Pink,
    Purple,
    White,
    #[default]
    Yellow,
}

/// What a colour paints: the sheet's gradient and border, the band's gradient, the + and × at
/// rest, the corner's grip.
struct Palette {
    sheet_top: Color,
    sheet_bottom: Color,
    border: Color,
    band_top: Color,
    band_bottom: Color,
    band_ink: Color,
    grip: Color,
}

impl NoteColor {
    /// In the order of Windows 7's menu.
    const ALL: [NoteColor; 6] = [
        NoteColor::Blue,
        NoteColor::Green,
        NoteColor::Pink,
        NoteColor::Purple,
        NoteColor::White,
        NoteColor::Yellow,
    ];

    /// The name in the file.
    fn name(self) -> &'static str {
        match self {
            NoteColor::Blue => "blue",
            NoteColor::Green => "green",
            NoteColor::Pink => "pink",
            NoteColor::Purple => "purple",
            NoteColor::White => "white",
            NoteColor::Yellow => "yellow",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The name in the menu.
    fn label(self) -> &'static str {
        match self {
            NoteColor::Blue => "Blue",
            NoteColor::Green => "Green",
            NoteColor::Pink => "Pink",
            NoteColor::Purple => "Purple",
            NoteColor::White => "White",
            NoteColor::Yellow => "Yellow",
        }
    }

    fn palette(self) -> Palette {
        let p =
            |sheet: (u32, u32), border: u32, band: (u32, u32), band_ink: u32, grip: u32| Palette {
                sheet_top: rgb(sheet.0),
                sheet_bottom: rgb(sheet.1),
                border: rgb(border),
                band_top: rgb(band.0),
                band_bottom: rgb(band.1),
                band_ink: rgb(band_ink),
                grip: rgb(grip),
            };
        match self {
            NoteColor::Blue => p(
                (0xd7f0fb, 0xbfe6f7),
                0x6fa3bf,
                (0xc9ebf9, 0xaedcf1),
                0x2c5f78,
                0x86bcd6,
            ),
            NoteColor::Green => p(
                (0xd6f8cd, 0xbdeeb0),
                0x7aac62,
                (0xc7f2ba, 0xaae39a),
                0x3c6a2a,
                0x8fc47a,
            ),
            NoteColor::Pink => p(
                (0xfadcf4, 0xf3c4ea),
                0xc07ab3,
                (0xf6cdef, 0xebb2df),
                0x7a3a6c,
                0xd598c9,
            ),
            NoteColor::Purple => p(
                (0xe6defc, 0xd2c6f6),
                0x8f7cc6,
                (0xdcd2fa, 0xc6b8f0),
                0x4f3f86,
                0xa898d9,
            ),
            NoteColor::White => p(
                (0xffffff, 0xf2f2f2),
                0xa9a9a9,
                (0xf8f8f8, 0xe8e8e8),
                0x555555,
                0xc0c0c0,
            ),
            NoteColor::Yellow => p(
                (0xfdf8b4, 0xf8ef8e),
                0xb8a24a,
                (0xf8f09a, 0xefe27a),
                0x7a6a20,
                0xc9b85a,
            ),
        }
    }
}

/// One note.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// The name of its file in `~/Notes`.
    pub id: String,
    /// The connector name of its screen.
    pub screen: String,
    /// The top left, in the logical pixels of its screen.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: NoteColor,
    pub text: String,
}

impl Note {
    /// A note of the file `id`, with no line in the layout: yellow, of the default size, at a
    /// place of the cascade on the main screen.
    fn placed_by_default(id: &str, text: &str, screen: &str, step: usize) -> Self {
        let (x, y) = cascade(step);
        Self {
            id: id.to_owned(),
            screen: screen.to_owned(),
            x,
            y,
            width: NEW_WIDTH,
            height: NEW_HEIGHT,
            color: NoteColor::default(),
            text: text.to_owned(),
        }
    }

    /// A note of the former `notes.json`. `fallback_id` names a note it has without an id.
    fn from_json(v: &Value, fallback_id: &str) -> Option<Self> {
        let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|n| n as f32);
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        v.as_object()?;
        Some(Self {
            id: s("id")
                .filter(|id| !id.is_empty())
                .unwrap_or_else(|| fallback_id.to_owned()),
            screen: s("screen").unwrap_or_default(),
            x: f("x").unwrap_or(0.0),
            y: f("y").unwrap_or(0.0),
            width: f("width").unwrap_or(NEW_WIDTH).max(MIN_WIDTH),
            height: f("height").unwrap_or(NEW_HEIGHT).max(MIN_HEIGHT),
            color: s("color")
                .and_then(|c| NoteColor::from_name(&c))
                .unwrap_or_default(),
            text: s("text").unwrap_or_default(),
        })
    }
}

/// The notes of the former `notes.json`, or none when its text is not a list of notes.
fn parse(text: &str) -> Option<Vec<Note>> {
    let value = serde_json::from_str::<Value>(text).ok()?;
    Some(
        value
            .as_array()?
            .iter()
            .enumerate()
            .filter_map(|(i, v)| Note::from_json(v, &format!("restored-{i}")))
            .collect(),
    )
}

// ----- the files -------------------------------------------------------------------------------

/// The folder of the note files. Made with the first note.
fn notes_dir() -> PathBuf {
    crate::apps::home_dir().join("Notes")
}

fn layout_path(state: &Path) -> PathBuf {
    state.join("notes-layout")
}

/// Whether a file of the folder is a note: a visible `.txt` file, not an editor's temporary
/// (`.#name.txt`, `#name.txt#`, `name.txt~`), whose name fits in a layout line.
fn is_note_name(name: &str) -> bool {
    name.len() > ".txt".len()
        && name.ends_with(".txt")
        && !name.starts_with('.')
        && !name.starts_with('#')
        && !name.contains(['\t', '\n', '\r'])
}

/// The base of a note's file name: the local time it was made, as `2026-12-01 17.45.12`.
fn stamp_name(t: &LocalTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}.{:02}.{:02}",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    )
}

/// `base.txt`, else `base (2).txt`, `base (3).txt`... the first that is not `taken`.
fn unique_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut name = format!("{base}.txt");
    let mut n = 2;
    while taken(&name) {
        name = format!("{base} ({n}).txt");
        n += 1;
    }
    name
}

/// Where the notes that have no line in the layout go, one after the other.
fn cascade(step: usize) -> (f32, f32) {
    let offset = (step % 8) as f32 * BESIDE;
    (40.0 + offset, 40.0 + offset)
}

/// A note's line in the layout: its fields split by tabs. A connector name holds no tab; a
/// control character in one would break the line, so it is written as a space.
fn format_line(n: &Note) -> String {
    let screen: String = n
        .screen
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}",
        n.id,
        screen,
        n.x.round(),
        n.y.round(),
        n.width.round(),
        n.height.round(),
        n.color.name()
    )
}

/// A note of a layout line, without its text; none for a malformed line.
fn parse_line(line: &str) -> Option<Note> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [name, screen, x, y, width, height, color] = fields.as_slice() else {
        return None;
    };
    if !is_note_name(name) {
        return None;
    }
    let number = |s: &str| s.parse::<f32>().ok().filter(|v| v.is_finite());
    Some(Note {
        id: (*name).to_owned(),
        screen: (*screen).to_owned(),
        x: number(x)?,
        y: number(y)?,
        width: number(width)?.max(MIN_WIDTH),
        height: number(height)?.max(MIN_HEIGHT),
        color: NoteColor::from_name(color)?,
        text: String::new(),
    })
}

fn format_layout(notes: &[Note]) -> String {
    notes.iter().map(|n| format_line(n) + "\n").collect()
}

fn parse_layout(text: &str) -> Vec<Note> {
    text.lines().filter_map(parse_line).collect()
}

/// The notes of the layout's lines and of the files: a line whose file is gone is dropped, and so
/// is a second line of one file; a file without a line gets a place by default on `primary`.
/// `files` is sorted by name, which orders the new ones.
fn meet(lines: Vec<Note>, files: &[(String, String)], primary: &str) -> Vec<Note> {
    let mut texts: HashMap<&str, &str> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let mut notes = Vec::new();
    for mut line in lines {
        if let Some(text) = texts.remove(line.id.as_str()) {
            line.text = text.to_owned();
            notes.push(line);
        }
    }
    let mut step = 0;
    for (name, _) in files {
        if let Some(text) = texts.remove(name.as_str()) {
            notes.push(Note::placed_by_default(name, text, primary, step));
            step += 1;
        }
    }
    notes
}

/// The notes of the store, then those made before the files were read that they do not have.
fn merge(read: Vec<Note>, made: Vec<Note>) -> Vec<Note> {
    let mut list = read;
    for note in made {
        if !list.iter().any(|n| n.id == note.id) {
            list.push(note);
        }
    }
    list
}

/// What a reading of the folder changes in the notes.
#[derive(Debug, PartialEq)]
struct Folded {
    notes: Vec<Note>,
    /// The notes whose text another program changed, with that text: their editors must show
    /// it, and a draft of theirs is dropped.
    shown: Vec<(String, String)>,
}

/// Folds a reading of the folder into the notes. Only a `trusted` note (no writing of the shell
/// can make the reading out of date) takes the file's text or goes with its file. A note being
/// `edited` keeps its text: the file's text only becomes `known`, so the next writing replaces
/// it. A file that is no note, and is not being trashed, is a new note.
fn fold_in(
    notes: &[Note],
    files: &[(String, String)],
    known: &mut HashMap<String, String>,
    trusted: &dyn Fn(&str) -> bool,
    edited: &dyn Fn(&str) -> bool,
    trashing: &HashSet<String>,
    primary: &str,
) -> Folded {
    let present: HashMap<&str, &str> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let mut kept = Vec::new();
    let mut shown = Vec::new();
    for note in notes {
        let trust = trusted(&note.id);
        match present.get(note.id.as_str()) {
            None if trust => {
                known.remove(&note.id);
            }
            None => kept.push(note.clone()),
            Some(&text) => {
                let mut note = note.clone();
                if trust && known.get(&note.id).map(String::as_str) != Some(text) {
                    known.insert(note.id.clone(), text.to_owned());
                    if !edited(&note.id) {
                        note.text = text.to_owned();
                        shown.push((note.id.clone(), note.text.clone()));
                    }
                }
                kept.push(note);
            }
        }
    }
    let mut step = notes.len();
    for (name, text) in files {
        if trashing.contains(name) || kept.iter().any(|n| n.id == *name) {
            continue;
        }
        known.insert(name.clone(), text.clone());
        kept.push(Note::placed_by_default(name, text, primary, step));
        step += 1;
    }
    Folded { notes: kept, shown }
}

/// Whether a note keeps its own text over its file changed outside: only while it has the
/// keyboard and a draft that the shell did not write yet. A note that lost the keyboard had its
/// draft written then, and a draft equal to the file is no change of the user's.
fn keeps_own_text(focused: bool, draft: Option<&str>, known: Option<&str>) -> bool {
    focused && draft.is_some_and(|d| Some(d) != known)
}

/// Drops the drafts that are what the shell last wrote: they are saved, and a draft left behind
/// would later take the place of a newer text from outside.
fn forget_saved_drafts(drafts: &mut HashMap<String, String>, known: &HashMap<String, String>) {
    drafts.retain(|id, draft| known.get(id) != Some(draft));
}

/// The time of a former note id, a hex count of nanoseconds since 1970, if it is one of a
/// plausible year.
fn id_time(id: &str) -> Option<i64> {
    let nanos = u128::from_str_radix(id, 16).ok()?;
    let seconds = i64::try_from(nanos / 1_000_000_000).ok()?;
    // 2000 to 2100: a short hex word that is no time would else name a file of 1970.
    (946_684_800..4_102_444_800)
        .contains(&seconds)
        .then_some(seconds)
}

/// The notes of the former `notes.json`, each renamed to its file: the time of its id, else
/// `now`, in local time (`local`), clear of the names `taken` (which takes them).
fn convert(
    notes: Vec<Note>,
    now: i64,
    local: impl Fn(i64) -> LocalTime,
    taken: &mut HashSet<String>,
) -> Vec<Note> {
    notes
        .into_iter()
        .map(|mut note| {
            let time = local(id_time(&note.id).unwrap_or(now));
            let name = unique_name(&stamp_name(&time), |n| taken.contains(n));
            taken.insert(name.clone());
            note.id = name;
            note
        })
        .collect()
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Writes a file whole: a hidden partial file beside it, synced, then renamed over it. On a
/// worker only.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let partial = dir.join(format!(".{name}.partial"));
    let mut file = std::fs::File::create(&partial)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&partial, path)
}

/// Converts the former `notes.json` in `state` once: when it is there and the layout is not.
/// It goes only once every note file and the layout are written; a failed conversion takes back
/// the files it wrote, so the next one starts clean. On a worker only.
fn migrate(state: &Path, dir: &Path, local: impl Fn(i64) -> LocalTime) {
    let old = state.join("notes.json");
    let layout = layout_path(state);
    if layout.exists() {
        return;
    }
    let Ok(text) = std::fs::read_to_string(&old) else {
        return;
    };
    let Some(notes) = parse(&text) else {
        return;
    };
    let mut taken: HashSet<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    let notes = convert(notes, unix_now(), local, &mut taken);
    let mut made = Vec::new();
    let undo = |made: &[PathBuf]| {
        for path in made {
            let _ = std::fs::remove_file(path);
        }
    };
    for note in &notes {
        let path = dir.join(&note.id);
        if write_whole(&path, &note.text).is_err() {
            undo(&made);
            return;
        }
        made.push(path);
    }
    if write_whole(&layout, &format_layout(&notes)).is_err() {
        undo(&made);
        return;
    }
    let _ = std::fs::remove_file(&old);
}

/// The note files of the folder, by name, with their text. An empty list for a folder not made
/// yet; none for a folder that cannot be listed. On a worker only.
fn list_folder(dir: &Path) -> Option<Vec<(String, String)>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut files: Vec<(String, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if !is_note_name(&name) {
                return None;
            }
            let path = entry.path();
            if !std::fs::metadata(&path).ok()?.is_file() {
                return None;
            }
            let bytes = std::fs::read(&path).ok()?;
            Some((name, String::from_utf8_lossy(&bytes).into_owned()))
        })
        .collect();
    files.sort();
    Some(files)
}

/// What the store reads at its start.
struct Read {
    layout: String,
    files: Vec<(String, String)>,
}

/// Converts the former file if needed, then reads the layout and the folder. None when either
/// cannot be read: nothing is written then, so nothing is lost. On a worker only.
fn load() -> Option<Read> {
    let state = state_dir();
    let dir = notes_dir();
    migrate(&state, &dir, LocalTime::at);
    let layout = match std::fs::read_to_string(layout_path(&state)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return None,
    };
    Some(Read {
        layout,
        files: list_folder(&dir)?,
    })
}

/// The number of the last writing or removal that reached each note file, and the layout's: one
/// that comes after a newer one is dropped, so a file always ends as it was asked for last.
static WRITTEN: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
static WRITTEN_LAYOUT: Mutex<u64> = Mutex::new(0);

/// Whether writing `number` is still worth it, after `written`.
fn newer(number: u64, written: u64) -> bool {
    number > written
}

/// Writes a note's file, unless a newer writing or its removal came first. On a worker only.
fn write_note(dir: &Path, name: &str, text: &str, number: u64) {
    let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    let last = written.entry(name.to_owned()).or_insert(0);
    if !newer(number, *last) {
        return;
    }
    *last = number;
    let _ = write_whole(&dir.join(name), text);
}

/// Removes a note's file when it is empty. Whether it is left for the Recycle Bin (it has text).
/// On a worker only.
fn remove_note_file(dir: &Path, name: &str, number: u64) -> bool {
    let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    let last = written.entry(name.to_owned()).or_insert(0);
    if !newer(number, *last) {
        return false;
    }
    *last = number;
    let path = dir.join(name);
    match std::fs::read(&path) {
        Ok(bytes) if bytes.is_empty() => {
            let _ = std::fs::remove_file(&path);
            false
        }
        Ok(_) => true,
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

fn write_layout(number: u64, text: &str) {
    let mut written = WRITTEN_LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if !newer(number, *written) {
        return;
    }
    *written = number;
    let _ = write_whole(&layout_path(&state_dir()), text);
}

// ----- the store -------------------------------------------------------------------------------

/// What reaches a note's editor from another window (the menu's layer): the editor, and the
/// owner of the note's view, whose window an edit must run in.
#[derive(Clone, Copy)]
struct Handle {
    editor: EditorRef,
    owner: Owner,
    /// Which view registered it: a view that goes removes its own handle, not a newer one.
    serial: u64,
}

struct Store {
    /// The root the store lives in, and the results of its reading and writing.
    owner: Owner,
    /// In z-order: the last is drawn on top.
    notes: Signal<Vec<Note>>,
    /// The files have been read: until then, nothing is written, so as not to lose them.
    loaded: Cell<bool>,
    /// A reading of the files is under way.
    loading: Cell<bool>,
    /// A note changed before the files were read: it is written once they are.
    changed_early: Cell<bool>,
    /// The count of the writings and removals asked for (see [`WRITTEN`]).
    writes: Cell<u64>,
    /// The text of each note file as the shell last wrote or read it, by id.
    known: RefCell<HashMap<String, String>>,
    /// The number of the last writing or removal asked for each file.
    asked: RefCell<HashMap<String, u64>>,
    /// The writings of each file still on a worker.
    pending: RefCell<HashMap<String, u32>>,
    /// The files of deleted notes, until a reading of the folder no longer finds them.
    trashing: RefCell<HashSet<String>>,
    /// A reading of the folder is under way, and another change came meanwhile.
    scanning: Cell<bool>,
    rescan: Cell<bool>,
    /// The layout as last written or read.
    layout_text: RefCell<String>,
    /// A text from outside is being put into an editor: its change is no typing.
    pushing: Cell<bool>,
    /// The text typed in each note since it was last written, by id. Here and not in the view:
    /// a view can go (a move to another screen, a layer rebuilt) before its text is written.
    drafts: RefCell<HashMap<String, String>>,
    /// The root of the timer that writes the drafts, while one is pending.
    timer: Cell<Option<Owner>>,
    /// The id of the note added last, which takes the keyboard when it shows.
    last_added: Signal<String>,
    /// The id of the note being typed in, or "". The desktop layer holds the keyboard
    /// meanwhile.
    editing: Signal<String>,
    /// The id of the note that asks whether to delete it, or "".
    confirming: Signal<String>,
    /// The editor of each note shown, by id.
    editors: RefCell<HashMap<String, Handle>>,
    serials: Cell<u64>,
    /// The note's text had a selection when its menu opened.
    menu_selection: Cell<bool>,
    /// The desktop clipboard is watched (its first use waits, so it starts on a worker).
    clipboard_ready: Cell<bool>,
}

thread_local! {
    static STORE: Cell<Option<&'static Store>> = const { Cell::new(None) };
}

fn store() -> &'static Store {
    STORE.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (store, _) = create_root(|| -> &'static Store {
                Box::leak(Box::new(Store {
                    owner: Owner::current().expect("a root"),
                    notes: signal(Vec::new()),
                    loaded: Cell::new(false),
                    loading: Cell::new(false),
                    changed_early: Cell::new(false),
                    writes: Cell::new(0),
                    known: RefCell::default(),
                    asked: RefCell::default(),
                    pending: RefCell::default(),
                    trashing: RefCell::default(),
                    scanning: Cell::new(false),
                    rescan: Cell::new(false),
                    layout_text: RefCell::default(),
                    pushing: Cell::new(false),
                    drafts: RefCell::default(),
                    timer: Cell::new(None),
                    last_added: signal(String::new()),
                    editing: signal(String::new()),
                    confirming: signal(String::new()),
                    editors: RefCell::default(),
                    serials: Cell::new(0),
                    menu_selection: Cell::new(false),
                    clipboard_ready: Cell::new(false),
                }))
            });
            cell.set(Some(store));
            start_load(store);
            off_thread_in(
                Some(store.owner),
                || clipboard().available(),
                move |available| store.clipboard_ready.set(available),
            );
            store
        })
    })
}

/// Reads the notes and watches their folder, from the shell's root: call it before the first
/// desktop opens.
pub fn install() {
    store();
    watch_folder(&notes_dir(), folder_changed);
}

fn folder_changed() {
    let s = store();
    if s.loaded.get() {
        scan();
    } else {
        // The last reading failed: the folder can be readable now.
        start_load(s);
    }
}

fn start_load(s: &'static Store) {
    if s.loading.replace(true) {
        return;
    }
    off_thread_in(Some(s.owner), load, move |read| {
        s.loading.set(false);
        if let Some(read) = read {
            take_read(s, read);
        }
    });
}

/// The files are read: the notes made meanwhile stay, after them, and are written.
fn take_read(s: &'static Store, read: Read) {
    let primary = untrack(primary_output_name);
    let mut notes = meet(parse_layout(&read.layout), &read.files, &primary);
    {
        let trashing = s.trashing.borrow();
        notes.retain(|n| !trashing.contains(&n.id));
    }
    s.known.borrow_mut().extend(read.files);
    s.layout_text.replace(read.layout);
    s.notes
        .update(|made| *made = merge(notes, std::mem::take(made)));
    s.loaded.set(true);
    s.changed_early.set(false);
    sync();
}

/// Reads the folder again, on a worker, after a change in it. A change during a reading reads
/// it once more after.
fn scan() {
    let s = store();
    if s.scanning.replace(true) {
        s.rescan.set(true);
        return;
    }
    let from = s.writes.get();
    let settled: HashSet<String> = s.notes.with_untracked(|notes| {
        let pending = s.pending.borrow();
        notes
            .iter()
            .filter(|n| !pending.contains_key(&n.id))
            .map(|n| n.id.clone())
            .collect()
    });
    let dir = notes_dir();
    off_thread_in(
        Some(s.owner),
        move || list_folder(&dir),
        move |files| {
            s.scanning.set(false);
            if let Some(files) = files {
                take_scan(&files, from, &settled);
            }
            if s.rescan.take() {
                scan();
            }
        },
    );
}

/// Folds a reading of the folder into the notes. A note is trusted when it had no writing in
/// flight when the reading started (`settled`) and none was asked for since (`from`).
fn take_scan(files: &[(String, String)], from: u64, settled: &HashSet<String>) {
    let s = store();
    s.trashing
        .borrow_mut()
        .retain(|name| files.iter().any(|(f, _)| f == name));
    let trusted =
        |id: &str| settled.contains(id) && s.asked.borrow().get(id).copied().unwrap_or(0) <= from;
    let now = s.notes.get_untracked();
    // Decided before the reading changes `known`: a draft is the user's only against the text
    // the shell knew.
    let keeping: HashSet<String> = {
        let (drafts, known) = (s.drafts.borrow(), s.known.borrow());
        let focused = s.editing.get_untracked();
        now.iter()
            .filter(|n| {
                keeps_own_text(
                    focused == n.id,
                    drafts.get(&n.id).map(String::as_str),
                    known.get(&n.id).map(String::as_str),
                )
            })
            .map(|n| n.id.clone())
            .collect()
    };
    let edited = |id: &str| keeping.contains(id);
    let primary = untrack(primary_output_name);
    let folded = fold_in(
        &now,
        files,
        &mut s.known.borrow_mut(),
        &trusted,
        &edited,
        &s.trashing.borrow(),
        &primary,
    );
    if folded.notes != now {
        let gone = |id: &str| !id.is_empty() && !folded.notes.iter().any(|n| n.id == id);
        if s.editing.with_untracked(|e| gone(e)) {
            s.editing.set(String::new());
        }
        if s.confirming.with_untracked(|c| gone(c)) {
            s.confirming.set(String::new());
        }
        s.notes.set(folded.notes);
    }
    // The text from outside wins: a draft of the note would write the older text back.
    {
        let mut drafts = s.drafts.borrow_mut();
        for (id, _) in &folded.shown {
            drafts.remove(id);
        }
        forget_saved_drafts(&mut drafts, &s.known.borrow());
    }
    // The view keeps its own text: a note changed outside must reach its editor. The editor's
    // change event is no typing (`pushing`): a draft of it would only write the same text.
    for (id, text) in folded.shown {
        if let Some(h) = handle(&id) {
            h.owner.with(|| {
                let old = h.editor.text();
                if old != text {
                    s.pushing.set(true);
                    h.editor.replace(0..old.len(), &text);
                    s.pushing.set(false);
                }
            });
        }
    }
    sync();
}

/// The typed texts put into their notes. A draft of a note that is gone is dropped.
fn apply_drafts(notes: &mut [Note], drafts: HashMap<String, String>) {
    for (id, text) in drafts {
        if let Some(note) = notes.iter_mut().find(|n| n.id == id) {
            note.text = text;
        }
    }
}

/// Moves a note to the end of the list, on top of the others. Whether it moved.
fn to_front(notes: &mut Vec<Note>, id: &str) -> bool {
    match notes.iter().position(|n| n.id == id) {
        Some(i) if i + 1 < notes.len() => {
            let note = notes.remove(i);
            notes.push(note);
            true
        }
        _ => false,
    }
}

/// Changes the notes, with what was typed so far, then writes what changed.
fn change_notes(f: impl FnOnce(&mut Vec<Note>)) {
    let s = store();
    if let Some(timer) = s.timer.take() {
        timer.dispose();
    }
    let drafts = std::mem::take(&mut *s.drafts.borrow_mut());
    s.notes.update(|notes| {
        apply_drafts(notes, drafts);
        f(notes);
    });
    sync();
}

/// Changes one note, then writes what changed. The note's view keeps its own state, so this
/// rebuilds nothing: the note being typed in keeps its cursor.
fn change_note(id: &str, f: impl FnOnce(&mut Note)) {
    change_notes(|notes| {
        if let Some(note) = notes.iter_mut().find(|n| n.id == id) {
            f(note);
        }
    });
}

/// Writes what was typed and not written yet, now. Without a draft it still writes a note whose
/// file changed while it was typed in: the editor wins.
fn flush() {
    if store().drafts.borrow().is_empty() {
        sync();
    } else {
        change_notes(|_| {});
    }
}

/// A note's text changed: it is kept in the store at once, and written a moment after the last
/// change.
fn typed(id: &str, text: &str) {
    let s = store();
    if s.pushing.get() {
        return;
    }
    s.drafts.borrow_mut().insert(id.to_owned(), text.to_owned());
    if let Some(timer) = s.timer.take() {
        timer.dispose();
    }
    // A root of its own in the store's window, so that the timer lives as long as the store and
    // not as the view, and a newer key ends it with its root.
    let ((), root) = s.owner.with(|| {
        create_root(|| {
            let _ = set_timeout(SAVE_AFTER, flush);
        })
    });
    s.timer.set(Some(root));
}

fn next_number(s: &Store) -> u64 {
    let number = s.writes.get() + 1;
    s.writes.set(number);
    number
}

/// Writes, on workers, the file of each note whose text is not the one known, and the layout
/// when it changed.
fn sync() {
    let s = store();
    if !s.loaded.get() {
        s.changed_early.set(true);
        return;
    }
    let changed: Vec<(String, String)> = s.notes.with_untracked(|notes| {
        let known = s.known.borrow();
        notes
            .iter()
            .filter(|n| known.get(&n.id) != Some(&n.text))
            .map(|n| (n.id.clone(), n.text.clone()))
            .collect()
    });
    let dir = notes_dir();
    for (id, text) in changed {
        write_later(s, &dir, id, text);
    }
    let layout = s.notes.with_untracked(|n| format_layout(n));
    if *s.layout_text.borrow() != layout {
        let number = next_number(s);
        s.layout_text.replace(layout.clone());
        off_thread_in(
            Some(s.owner),
            move || write_layout(number, &layout),
            |()| {},
        );
    }
}

fn write_later(s: &'static Store, dir: &Path, id: String, text: String) {
    let number = next_number(s);
    s.asked.borrow_mut().insert(id.clone(), number);
    *s.pending.borrow_mut().entry(id.clone()).or_insert(0) += 1;
    s.known.borrow_mut().insert(id.clone(), text.clone());
    let dir = dir.to_owned();
    let name = id.clone();
    off_thread_in(
        Some(s.owner),
        move || write_note(&dir, &name, &text, number),
        move |()| {
            let mut pending = s.pending.borrow_mut();
            if let Some(count) = pending.get_mut(&id) {
                *count -= 1;
                if *count == 0 {
                    pending.remove(&id);
                }
            }
        },
    );
}

// ----- screens ---------------------------------------------------------------------------------

/// A screen where the desktop sees it: its place among the others and its size, in logical
/// pixels.
#[derive(Clone, Debug, PartialEq)]
struct Screen {
    name: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// The screens now. Reading it tracks the outputs.
fn screens() -> Vec<Screen> {
    outputs()
        .into_iter()
        .map(|o| Screen {
            name: o.name,
            x: o.position.x as f32,
            y: o.position.y as f32,
            width: o.logical_size.width as f32,
            height: o.logical_size.height as f32,
        })
        .collect()
}

/// The screen a note shows on: its own when it is connected, else the main screen.
fn home<'a>(saved: &'a str, connected: &[String], primary: &'a str) -> &'a str {
    if connected.iter().any(|c| c == saved) {
        saved
    } else {
        primary
    }
}

/// A place that keeps a box inside an area, its top left first when it is bigger.
fn keep_inside(x: f32, y: f32, width: f32, height: f32, area: (f32, f32)) -> (f32, f32) {
    (
        x.min(area.0 - width).max(0.0),
        y.min(area.1 - height).max(0.0),
    )
}

/// The box round all the screens: left, top, right, bottom.
fn bounds(screens: &[Screen]) -> Option<(f32, f32, f32, f32)> {
    screens.iter().fold(None, |acc, s| {
        let (l, t, r, b) = (s.x, s.y, s.x + s.width, s.y + s.height);
        Some(match acc {
            None => (l, t, r, b),
            Some((al, at, ar, ab)) => (al.min(l), at.min(t), ar.max(r), ab.max(b)),
        })
    })
}

/// Where a note dropped at `x`, `y` (the desktop's logical pixels, across the screens) goes:
/// the screen that holds the most of it, else the nearest to its centre, and its place in that
/// screen, kept inside it.
fn landing(
    screens: &[Screen],
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> Option<(String, f32, f32)> {
    let overlap = |s: &Screen| {
        let w = (x + width).min(s.x + s.width) - x.max(s.x);
        let h = (y + height).min(s.y + s.height) - y.max(s.y);
        w.max(0.0) * h.max(0.0)
    };
    let (cx, cy) = (x + width / 2.0, y + height / 2.0);
    let distance = |s: &Screen| {
        let dx = (s.x - cx).max(cx - (s.x + s.width)).max(0.0);
        let dy = (s.y - cy).max(cy - (s.y + s.height)).max(0.0);
        dx * dx + dy * dy
    };
    let best = screens
        .iter()
        .filter(|s| overlap(s) > 0.0)
        .max_by(|a, b| overlap(a).total_cmp(&overlap(b)))
        .or_else(|| {
            screens
                .iter()
                .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        })?;
    let (lx, ly) = keep_inside(
        x - best.x,
        y - best.y,
        width,
        height,
        (best.width, best.height),
    );
    Some((best.name.clone(), lx, ly))
}

/// The screen a note shows on now, and that screen. Untracked.
fn shown_on(note: &Note) -> (String, Option<Screen>) {
    untrack(|| {
        let all = screens();
        let names: Vec<String> = all.iter().map(|s| s.name.clone()).collect();
        let primary = primary_output_name();
        let on = home(&note.screen, &names, &primary).to_owned();
        let screen = all.into_iter().find(|s| s.name == on);
        (on, screen)
    })
}

// ----- what a note does ------------------------------------------------------------------------

fn find(id: &str) -> Option<Note> {
    store()
        .notes
        .with_untracked(|n| n.iter().find(|n| n.id == id).cloned())
}

/// A new empty note at a point of a screen, which takes the keyboard.
pub fn add(screen: &str, x: f32, y: f32) {
    let s = store();
    let id = s.notes.with_untracked(|notes| {
        let (trashing, known) = (s.trashing.borrow(), s.known.borrow());
        unique_name(&stamp_name(&LocalTime::now()), |name| {
            notes.iter().any(|n| n.id == name)
                || trashing.contains(name)
                || known.contains_key(name)
        })
    });
    let note = Note {
        id: id.clone(),
        screen: screen.to_owned(),
        x: x.max(0.0).round(),
        y: y.max(0.0).round(),
        width: NEW_WIDTH,
        height: NEW_HEIGHT,
        color: NoteColor::default(),
        text: String::new(),
    };
    change_notes(|notes| notes.push(note));
    s.last_added.set(id.clone());
    s.editing.set(id);
}

/// A new note beside one, on the screen it shows on, in its colour.
fn add_beside(id: &str) {
    let Some(note) = find(id) else { return };
    let (on, screen) = shown_on(&note);
    let (x, y) = match screen {
        Some(s) => keep_inside(
            note.x + BESIDE,
            note.y + BESIDE,
            NEW_WIDTH,
            NEW_HEIGHT,
            (s.width, s.height),
        ),
        None => (note.x + BESIDE, note.y + BESIDE),
    };
    add(&on, x, y);
    let new = store().last_added.get_untracked();
    change_note(&new, |n| n.color = note.color);
}

/// Removes a note and its line, and its file: an empty one at once, one with text to the
/// Recycle Bin.
fn remove(id: &str) {
    let s = store();
    s.drafts.borrow_mut().remove(id);
    // Until a reading of the folder no longer finds it, its file is no new note.
    s.trashing.borrow_mut().insert(id.to_owned());
    change_notes(|notes| notes.retain(|n| n.id != id));
    s.known.borrow_mut().remove(id);
    if s.editing.get_untracked() == id {
        s.editing.set(String::new());
    }
    if s.confirming.get_untracked() == id {
        s.confirming.set(String::new());
    }
    let number = next_number(s);
    s.asked.borrow_mut().insert(id.to_owned(), number);
    let path = notes_dir().join(id);
    let name = id.to_owned();
    off_thread_in(
        Some(s.owner),
        move || {
            let dir = path.parent().unwrap_or(Path::new("/")).to_owned();
            remove_note_file(&dir, &name, number).then_some(path)
        },
        |trash: Option<PathBuf>| {
            if let Some(path) = trash {
                trash_paths(&[&path.to_string_lossy()]);
            }
        },
    );
}

/// Delete: at once for an empty note, after a question for one with text.
fn ask_delete(id: &str) {
    let s = store();
    let typed = s.drafts.borrow().get(id).cloned();
    let text = typed
        .or_else(|| find(id).map(|n| n.text))
        .unwrap_or_default();
    if text.trim().is_empty() {
        remove(id);
    } else {
        s.confirming.set(id.to_owned());
    }
}

/// Puts a note on top of the others.
fn raise(id: &str) {
    let s = store();
    let last = s
        .notes
        .with_untracked(|n| n.last().is_some_and(|n| n.id == id));
    if !last {
        change_notes(|notes| {
            to_front(notes, id);
        });
    }
}

/// Puts a note on another screen, at the same place, kept inside it.
fn move_to_screen(id: &str, target: &Screen) {
    change_note(id, |n| {
        let (x, y) = keep_inside(n.x, n.y, n.width, n.height, (target.width, target.height));
        n.screen = target.name.clone();
        n.x = x.round();
        n.y = y.round();
    });
}

/// A note shown on `screen` is being typed in. Reading it tracks it.
pub fn editing_on(screen: &str) -> bool {
    let s = store();
    let id = s.editing.get();
    if id.is_empty() {
        return false;
    }
    let Some(saved) = s
        .notes
        .with(|n| n.iter().find(|n| n.id == id).map(|n| n.screen.clone()))
    else {
        return false;
    };
    let connected: Vec<String> = outputs().into_iter().map(|o| o.name).collect();
    home(&saved, &connected, &primary_output_name()) == screen
}

/// The pointer left the desktop: no note keeps the keyboard, and what was typed is written.
pub fn stop_editing() {
    store().editing.set_if_changed(String::new());
    flush();
}

// ----- the clipboard ---------------------------------------------------------------------------

fn handle(id: &str) -> Option<Handle> {
    store().editors.borrow().get(id).copied()
}

/// Puts text on the clipboard: the desktop's when it is watched, else the window's.
fn copy_text(h: Handle, text: String) {
    if store().clipboard_ready.get() {
        clipboard().set_text(text);
    } else {
        h.owner
            .with(|| set_clipboard(ClipboardKind::Clipboard, text));
    }
}

/// The text to paste, if the desktop's clipboard has some.
fn clipboard_text() -> Option<String> {
    if !store().clipboard_ready.get() {
        return None;
    }
    untrack(|| clipboard().text()).filter(|t| !t.is_empty())
}

/// Runs `f` on a note's editor, in its window, then gives it the keyboard back.
fn with_editor(id: &str, f: impl FnOnce(Handle)) {
    let Some(h) = handle(id) else { return };
    h.owner.with(|| {
        f(h);
        h.editor.focus();
    });
    store().editing.set_if_changed(id.to_owned());
}

fn cut(id: &str) {
    with_editor(id, |h| {
        let picked = h
            .editor
            .with(|e| (e.selection_range(), e.selected_text().to_owned()));
        if let Some(((a, b), text)) = picked.filter(|(_, t)| !t.is_empty()) {
            copy_text(h, text);
            h.editor.replace(a..b, "");
        }
    });
}

fn copy(id: &str) {
    with_editor(id, |h| {
        let text = h.editor.with(|e| e.selected_text().to_owned());
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            copy_text(h, text);
        }
    });
}

fn paste(id: &str) {
    let Some(text) = clipboard_text() else { return };
    with_editor(id, |h| {
        if let Some((a, b)) = h.editor.with(|e| e.selection_range()) {
            let end = a + text.len();
            h.editor.replace_and_select(a..b, &text, end, end);
        }
    });
}

fn select_all(id: &str) {
    with_editor(id, |h| {
        let length = h.editor.text().len();
        h.editor.select(0, length);
    });
}

// ----- the menu ----------------------------------------------------------------------------------

/// The lines of a note's menu, as things are now.
pub fn menu_lines(id: &str) -> Vec<MenuLine> {
    let Some(note) = find(id) else {
        return Vec::new();
    };
    let s = store();
    let selected = s.menu_selection.get();
    let can_paste = clipboard_text().is_some();
    let all = untrack(screens);
    let (on, _) = shown_on(&note);
    let id: Rc<str> = id.into();
    let run = |f: fn(&str)| {
        let id = id.clone();
        move || f(&id)
    };
    let colours = NoteColor::ALL.into_iter().map(|c| {
        let id = id.clone();
        MenuLine::item(c.label(), move || change_note(&id, |n| n.color = c)).radio(note.color == c)
    });
    let several = all.len() > 1;
    let targets: Vec<MenuLine> = all
        .into_iter()
        .map(|screen| {
            let here = screen.name == on;
            let label = screen.name.clone();
            let id = id.clone();
            MenuLine::item(label, move || move_to_screen(&id, &screen)).radio(here)
        })
        .collect();
    let mut lines = vec![
        MenuLine::item("Cut", run(cut))
            .keys("Ctrl+X")
            .enabled(selected),
        MenuLine::item("Copy", run(copy))
            .keys("Ctrl+C")
            .enabled(selected),
        MenuLine::item("Paste", run(paste))
            .keys("Ctrl+V")
            .enabled(can_paste),
        MenuLine::separator(),
        MenuLine::item("Select all", run(select_all)).keys("Ctrl+A"),
        MenuLine::separator(),
    ];
    lines.extend(colours);
    lines.extend([
        MenuLine::separator(),
        MenuLine::submenu("Move to screen", targets).enabled(several),
        MenuLine::separator(),
        MenuLine::item("New note", run(add_beside)).keys("Ctrl+N"),
        MenuLine::item("Delete note", run(ask_delete)).keys("Ctrl+D"),
    ]);
    lines
}

// ----- the view ----------------------------------------------------------------------------------

/// The notes shown on one desktop: those of its screen, and those of a screen not connected
/// when it is the main screen.
pub fn view(desk: Desk) -> impl IntoView {
    let s = store();
    let me = desk.screen.get_untracked();
    let primary = memo(primary_output_name);
    let connected = memo(|| {
        outputs()
            .into_iter()
            .map(|o| o.name)
            .collect::<Vec<String>>()
    });
    for_each(
        move || {
            let primary = primary.get();
            connected.with(|connected| {
                s.notes.with(|n| {
                    n.iter()
                        .filter(|n| home(&n.screen, connected, &primary) == me)
                        .cloned()
                        .collect()
                })
            })
        },
        |note: &Note| note.id.clone(),
        move |note| note_view(note, desk),
    )
}

/// What a drag of the band started from: the note's place, the top left of its screen among the
/// others, and the box round all the screens.
#[derive(Clone, Copy, Default)]
struct Drag {
    from: (f32, f32),
    origin: (f32, f32),
    bounds: (f32, f32, f32, f32),
}

/// A note's place and size after a drag of `edge` by `dx`, `dy` from `from` (x, y, width,
/// height), inside a screen of `area`. The edge opposite the dragged one stays; the note keeps
/// its minimum size.
fn resized(
    from: (f32, f32, f32, f32),
    edge: ResizeEdge,
    dx: f32,
    dy: f32,
    area: (f32, f32),
) -> (f32, f32, f32, f32) {
    use ResizeEdge::*;
    let (x, y, w, h) = from;
    let (left, right) = (
        matches!(edge, Left | TopLeft | BottomLeft),
        matches!(edge, Right | TopRight | BottomRight),
    );
    let (top, bottom) = (
        matches!(edge, Top | TopLeft | TopRight),
        matches!(edge, Bottom | BottomLeft | BottomRight),
    );
    // One axis: the start and length after moving the start or the end by `d`.
    let axis = |start: f32,
                length: f32,
                d: f32,
                moves_start: bool,
                moves_end: bool,
                room: f32,
                min: f32| {
        let end = start + length;
        if moves_start {
            let start = (start + d).max(0.0).min(end - min);
            (start, end - start)
        } else if moves_end {
            (start, (length + d).min(room - start).max(min))
        } else {
            (start, length)
        }
    };
    let (x, w) = axis(x, w, dx, left, right, area.0, MIN_WIDTH);
    let (y, h) = axis(y, h, dy, top, bottom, area.1, MIN_HEIGHT);
    (x, y, w, h)
}

/// The editor of a note, placed: its box takes all of the sheet between the band and the resize
/// strips, and the margin round the text is its padding. A press in that margin is then a press
/// in the editor (the caret, a selection), not on the sheet, which took the keyboard from it.
fn text_area(field: TextEditor) -> TextEditor {
    field
        .absolute()
        .left(EDGE)
        .top(BAND + 1.0)
        .right(EDGE)
        .bottom(EDGE)
        .pl(TEXT_MARGIN.0 - EDGE)
        .pt(TEXT_MARGIN.1 - BAND - 1.0)
        .pr(TEXT_MARGIN.0 - EDGE)
        .pb(TEXT_MARGIN.2 - EDGE)
}

/// The cursor over the handle of `edge`.
fn resize_cursor(edge: ResizeEdge) -> CursorIcon {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorIcon::NsResize,
        ResizeEdge::Left | ResizeEdge::Right => CursorIcon::EwResize,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorIcon::NwseResize,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorIcon::NeswResize,
    }
}

/// The handle of `edge`: a strip inside the edge, or a square in the corner. A drag on it
/// resizes the note (`resized`); the release keeps the place and the size.
fn resize_handle(
    edge: ResizeEdge,
    id: Rc<str>,
    place: Signal<(f32, f32)>,
    size: Signal<(f32, f32)>,
    area: Signal<(f32, f32)>,
    shown_at: impl Fn() -> (f32, f32) + 'static,
) -> Div {
    use ResizeEdge::*;
    let handle = div().absolute().cursor(resize_cursor(edge));
    let handle = match edge {
        Top => handle.top(0.0).left(CORNER).right(CORNER).h(EDGE),
        Bottom => handle.bottom(0.0).left(CORNER).right(CORNER).h(EDGE),
        Left => handle.left(0.0).top(CORNER).bottom(CORNER).w(EDGE),
        Right => handle.right(0.0).top(CORNER).bottom(CORNER).w(EDGE),
        TopLeft => handle.top(0.0).left(0.0).size(CORNER),
        TopRight => handle.top(0.0).right(0.0).size(CORNER),
        BottomLeft => handle.bottom(0.0).left(0.0).size(CORNER),
        BottomRight => handle.bottom(0.0).right(0.0).size(CORNER),
    };
    let from = Rc::new(Cell::new((0.0f32, 0.0f32, 0.0f32, 0.0f32)));
    handle.grab_threshold(0.0).on_grab(move |g| match g.phase {
        GrabPhase::Start => {
            let (x, y) = untrack(&shown_at);
            let (w, h) = size.get_untracked();
            from.set((x, y, w, h));
        }
        GrabPhase::Move => {
            let (aw, ah) = area.get_untracked();
            let (x, y, w, h) = resized(from.get(), edge, g.total.x, g.total.y, (aw, ah));
            batch(|| {
                place.set((x, y));
                size.set((w, h));
            });
        }
        GrabPhase::End => {
            let (x, y) = place.get_untracked();
            let (w, h) = size.get_untracked();
            change_note(&id, |n| {
                n.x = x.round();
                n.y = y.round();
                n.width = w.round();
                n.height = h.round();
            });
        }
        GrabPhase::Cancel => {
            let (x, y, w, h) = from.get();
            batch(|| {
                place.set((x, y));
                size.set((w, h));
            });
        }
    })
}

fn note_view(note: Note, desk: Desk) -> Div {
    let s = store();
    let id: Rc<str> = note.id.clone().into();
    let me = desk.screen.get_untracked();
    let area = desk.area;
    let place = signal((note.x, note.y));
    let size = signal((note.width, note.height));
    let dragging = signal(false);
    let colour = {
        let id = id.clone();
        memo(move || {
            s.notes.with(|n| {
                n.iter()
                    .find(|n| *n.id == *id)
                    .map_or(NoteColor::default(), |n| n.color)
            })
        })
    };
    let editor = editor_ref();
    let field_ref = node_ref();

    // The menu's layer reaches the editor through this, in this view's window.
    let serial = s.serials.get() + 1;
    s.serials.set(serial);
    if let Some(owner) = Owner::current() {
        s.editors.borrow_mut().insert(
            note.id.clone(),
            Handle {
                editor,
                owner,
                serial,
            },
        );
    }
    {
        let id = id.clone();
        on_cleanup(move || {
            let mut editors = store().editors.borrow_mut();
            if editors.get(&*id).is_some_and(|h| h.serial == serial) {
                editors.remove(&*id);
            }
        });
    }
    // The text typed before this view came (on another screen) and not written yet.
    let start = s
        .drafts
        .borrow()
        .get(&note.id)
        .cloned()
        .unwrap_or_else(|| note.text.clone());
    // A new note takes the keyboard once it shows.
    if untrack(|| s.last_added.get()) == note.id {
        set_timeout(Duration::ZERO, move || editor.focus());
    }

    // Where it shows: inside its screen, unless it is being dragged (it follows the pointer, past
    // the edge too). A note of an unplugged screen shows inside this one without moving.
    let shown_at = move || {
        let (x, y) = place.get();
        if dragging.get() {
            return (x, y);
        }
        let (w, h) = size.get();
        let (aw, ah) = area.get();
        if aw <= 0.0 || ah <= 0.0 {
            (x, y)
        } else {
            keep_inside(x, y, w, h, (aw, ah))
        }
    };

    let drag = Rc::new(Cell::new(Drag::default()));
    let band_id = id.clone();
    let band_me = me.clone();
    let band = div()
        .absolute()
        .left(1.0)
        .top(1.0)
        .right(1.0)
        .h(BAND)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px(6.0_f32)
        .select_none()
        .cursor(CursorIcon::Move)
        .fill(move || {
            let p = colour.get().palette();
            vertical_gradient(&[(0.0, p.band_top), (1.0, p.band_bottom)])
        })
        .on_grab(move |g| match g.phase {
            GrabPhase::Start => {
                let from = untrack(shown_at);
                let all = untrack(screens);
                let origin = all
                    .iter()
                    .find(|s| s.name == band_me)
                    .map_or((0.0, 0.0), |s| (s.x, s.y));
                let (aw, ah) = area.get_untracked();
                let bounds =
                    bounds(&all).unwrap_or((origin.0, origin.1, origin.0 + aw, origin.1 + ah));
                drag.set(Drag {
                    from,
                    origin,
                    bounds,
                });
                batch(|| {
                    place.set(from);
                    dragging.set(true);
                });
            }
            GrabPhase::Move => {
                let d = drag.get();
                let (w, h) = size.get_untracked();
                let (left, top, right, bottom) = d.bounds;
                let x = (d.origin.0 + d.from.0 + g.total.x).min(right - w).max(left);
                let y = (d.origin.1 + d.from.1 + g.total.y).min(bottom - h).max(top);
                place.set((x - d.origin.0, y - d.origin.1));
            }
            GrabPhase::End => {
                dragging.set(false);
                if g.total.x == 0.0 && g.total.y == 0.0 {
                    return;
                }
                let d = drag.get();
                let (x, y) = place.get_untracked();
                let (w, h) = size.get_untracked();
                let all = untrack(screens);
                let (screen, x, y) = landing(&all, d.origin.0 + x, d.origin.1 + y, w, h)
                    .unwrap_or_else(|| (band_me.clone(), x, y));
                if screen == band_me {
                    place.set((x, y));
                }
                change_note(&band_id, |n| {
                    n.screen = screen;
                    n.x = x.round();
                    n.y = y.round();
                });
            }
            GrabPhase::Cancel => {
                dragging.set(false);
                place.set(drag.get().from);
            }
        })
        .child(band_button("+", colour, false, {
            let id = id.clone();
            move || add_beside(&id)
        }))
        .child(band_button("\u{00D7}", colour, true, {
            let id = id.clone();
            move || ask_delete(&id)
        }));

    let field = text_editor()
        .text(start)
        .editor_ref(editor)
        .node_ref(field_ref)
        .overflow_y_scroll()
        .bg(Color::TRANSPARENT)
        .border(0.0_f32)
        .text_size(14.0_f32)
        .text_color(INK)
        .dyn_style(|s| {
            let face = format!("Segoe Print, Comic Neue, {}", font().0);
            s.font_family(FontFamily(face.into()))
        })
        .on_change({
            let id = id.clone();
            move |now: &str| typed(&id, now)
        })
        .on_focus_change({
            let id = id.clone();
            move |focused| {
                let s = store();
                if focused {
                    s.editing.set_if_changed(id.to_string());
                } else {
                    // A note without the keyboard is not being typed in: from now on a change of
                    // its file from outside wins.
                    if s.editing.get_untracked() == *id {
                        s.editing.set(String::new());
                    }
                    // Whatever takes the keyboard next, what was typed is written now.
                    flush();
                }
            }
        })
        .on_key_down({
            let id = id.clone();
            move |e| {
                let ctrl = e.modifiers.primary();
                match &e.key {
                    Key::Named(NamedKey::Escape) => {
                        let s = store();
                        if s.confirming.get_untracked() == *id {
                            s.confirming.set(String::new());
                        } else {
                            field_ref.blur();
                            stop_editing();
                        }
                    }
                    key if ctrl && key.is_char('n') => add_beside(&id),
                    key if ctrl && key.is_char('d') => ask_delete(&id),
                    _ => return,
                }
                e.prevent_default();
            }
        });

    // The grip's lines only show the corner; its handle resizes the note.
    let grip = div()
        .absolute()
        .right(0.0)
        .bottom(0.0)
        .w(14.0)
        .h(14.0)
        .flex()
        .items_end()
        .justify_end()
        .p(1.0_f32)
        .text_size(9.0_f32)
        // Only a picture: a press on it goes to the text under it.
        .pointer_events_none()
        .dyn_style(move |s| s.text_color(colour.get().palette().grip))
        .child(glyph::grip(9.0));
    // Over everything else of the note, the corners last: they win over the edges.
    let handles: Vec<Div> = [
        ResizeEdge::Top,
        ResizeEdge::Bottom,
        ResizeEdge::Left,
        ResizeEdge::Right,
        ResizeEdge::TopLeft,
        ResizeEdge::TopRight,
        ResizeEdge::BottomLeft,
        ResizeEdge::BottomRight,
    ]
    .into_iter()
    .map(|edge| resize_handle(edge, id.clone(), place, size, area, shown_at))
    .collect();

    let asking = {
        let id = id.clone();
        move || s.confirming.with(|c| *c == *id)
    };
    let question_id = id.clone();
    let press_id = id.clone();
    div()
        .absolute()
        .dyn_style(move |s| {
            let (x, y) = shown_at();
            let (w, h) = size.get();
            s.left(x).top(y).w(w).h(h)
        })
        // A press brings it to the front; the secondary button opens its menu.
        .on_pointer_down(move |e| {
            raise(&press_id);
            if e.button == Some(PointerButton::Secondary) {
                e.stop_propagation();
                let selected = editor.with(|e| e.has_selection()).unwrap_or(false);
                store().menu_selection.set(selected);
                desk.open_note_menu(e.position, press_id.to_string());
            }
        })
        // A soft shadow under the sheet.
        .child(
            div()
                .absolute()
                .left(3.0)
                .top(3.0)
                .right(-3.0)
                .bottom(-4.0)
                .bg(SHADOW)
                .dyn_style(|s| s.rounded(corner(2.0))),
        )
        .child(
            div()
                .absolute()
                .inset(0.0)
                .border(1.0_f32)
                .fill(move || {
                    let p = colour.get().palette();
                    vertical_gradient(&[(0.0, p.sheet_top), (1.0, p.sheet_bottom)])
                })
                .dyn_style(move |s| {
                    s.rounded(corner(1.0))
                        .border_color(colour.get().palette().border)
                }),
        )
        .child(band)
        .child(text_area(field))
        .child(grip)
        .child(show(asking, move || question(&question_id)))
        .children(handles)
}

/// Windows 7's question before a note with text goes, on the note itself.
fn question(id: &str) -> Div {
    let yes: Rc<str> = id.into();
    div()
        .absolute()
        .left(1.0)
        .top(BAND + 1.0)
        .right(1.0)
        .bottom(1.0)
        .bg(QUESTION_VEIL)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(10.0_f32)
        .p(10.0_f32)
        .child(
            div()
                .text_size(13.0_f32)
                .text_color(INK)
                .dyn_style(|s| s.font_family(font()))
                .child("Are you sure you want to delete this note?"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(8.0_f32)
                .child(cp_button("Yes", move || remove(&yes)))
                .child(cp_button("No", || store().confirming.set(String::new()))),
        )
}

/// The + or × of the band: the colour's ink at rest; under the pointer, red for the × (`close`)
/// and the text's ink for the +.
fn band_button(
    label: &'static str,
    colour: Memo<NoteColor>,
    close: bool,
    run: impl Fn() + 'static,
) -> Div {
    let ui = Interaction::new();
    div()
        .flex_none()
        .px(4.0_f32)
        .text_size(17.0_f32)
        .cursor(CursorIcon::Pointer)
        .interaction(ui)
        .dyn_style(move |s| {
            s.text_color(match (ui.hovered(), close) {
                (true, true) => CLOSE_HOT,
                (true, false) => INK,
                (false, _) => colour.get().palette().band_ink,
            })
        })
        .on_click(move |e| {
            e.stop_propagation();
            run();
        })
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, text: &str) -> Note {
        Note {
            id: id.to_owned(),
            screen: "DP-1".to_owned(),
            x: 1.0,
            y: 2.0,
            width: NEW_WIDTH,
            height: NEW_HEIGHT,
            color: NoteColor::Yellow,
            text: text.to_owned(),
        }
    }

    fn screen(name: &str, x: f32, y: f32, width: f32, height: f32) -> Screen {
        Screen {
            name: name.to_owned(),
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn notes_made_before_the_file_is_read_come_after_its_own() {
        let read = vec![note("a", "file"), note("b", "file")];
        let made = vec![note("c", "new"), note("a", "made")];
        let merged = merge(read, made);
        let ids: Vec<&str> = merged.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(merged[0].text, "file");
    }

    #[test]
    fn an_older_writing_is_dropped() {
        assert!(newer(2, 1));
        assert!(!newer(1, 2));
        assert!(!newer(2, 2));
    }

    fn file(name: &str, text: &str) -> (String, String) {
        (name.to_owned(), text.to_owned())
    }

    fn ids(notes: &[Note]) -> Vec<&str> {
        notes.iter().map(|n| n.id.as_str()).collect()
    }

    /// A clock with a fixed day, whose second is the time's: enough to tell names apart.
    fn local(unix: i64) -> LocalTime {
        LocalTime {
            year: 2026,
            month: 12,
            day: 1,
            hour: 17,
            minute: 45,
            second: (unix % 60) as u8,
            weekday: 2,
            unix,
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("shell-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_layout_line_reads_back_with_its_colour() {
        for c in NoteColor::ALL {
            let mut n = note("2026-12-01 17.45.12.txt", "");
            n.color = c;
            n.screen = "HDMI-A-1".to_owned();
            n.x = -12.0;
            let line = format_line(&n);
            assert_eq!(line.matches('\t').count(), 6);
            assert_eq!(parse_line(&line), Some(n));
        }
    }

    #[test]
    fn a_control_character_in_a_screen_name_cannot_split_a_line() {
        let mut n = note("a.txt", "");
        n.screen = "odd\tname\n".to_owned();
        let layout = format_layout(&[n]);
        assert_eq!(layout.lines().count(), 1);
        assert_eq!(parse_layout(&layout)[0].screen, "odd name ");
    }

    #[test]
    fn malformed_layout_lines_are_dropped_and_the_others_kept() {
        let text = "a.txt\tDP-1\t1\t2\t220\t200\tyellow\n\
                    too\tfew\n\
                    b.txt\tDP-1\tx\t2\t220\t200\tblue\n\
                    c.txt\tDP-1\t1\t2\t220\t200\tchartreuse\n\
                    .hidden.txt\tDP-1\t1\t2\t220\t200\tblue\n\
                    d.txt\tDP-1\t1\t2\t220\t200\tblue\textra\n\
                    e.txt\t\t5\t6\t10\t10\tpink\n\
                    \n";
        let notes = parse_layout(text);
        assert_eq!(ids(&notes), ["a.txt", "e.txt"]);
        assert_eq!(notes[1].screen, "");
        assert_eq!((notes[1].width, notes[1].height), (MIN_WIDTH, MIN_HEIGHT));
        assert_eq!(notes[1].color, NoteColor::Pink);
    }

    #[test]
    fn only_visible_text_files_are_notes() {
        assert!(is_note_name("2026-12-01 17.45.12.txt"));
        assert!(is_note_name("groceries.txt"));
        for name in [
            ".txt",
            ".hidden.txt",
            ".#lock.txt",
            "#autosave.txt#",
            "backup.txt~",
            "a.txt.swp",
            ".a.txt.partial",
            "picture.png",
            "tab\there.txt",
        ] {
            assert!(!is_note_name(name), "{name}");
        }
    }

    #[test]
    fn a_file_name_is_the_local_time_with_a_number_on_a_clash() {
        let t = local(1_796_000_012);
        assert_eq!(stamp_name(&t), "2026-12-01 17.45.32");
        let taken = ["x.txt".to_owned(), "x (2).txt".to_owned()];
        assert_eq!(unique_name("y", |n| taken.iter().any(|t| t == n)), "y.txt");
        assert_eq!(
            unique_name("x", |n| taken.iter().any(|t| t == n)),
            "x (3).txt"
        );
    }

    #[test]
    fn the_layout_meets_the_files() {
        let mut first = note("b.txt", "");
        first.color = NoteColor::Blue;
        let lines = vec![
            first.clone(),
            note("gone.txt", ""),
            note("a.txt", ""),
            note("b.txt", ""),
        ];
        let files = [
            file("a.txt", "A"),
            file("b.txt", "B"),
            file("new 1.txt", "N1"),
            file("new 2.txt", ""),
        ];
        let notes = meet(lines, &files, "DP-2");
        assert_eq!(ids(&notes), ["b.txt", "a.txt", "new 1.txt", "new 2.txt"]);
        assert_eq!(notes[0].color, NoteColor::Blue);
        assert_eq!(notes[0].text, "B");
        assert_eq!(notes[1].text, "A");
        assert_eq!(notes[2].screen, "DP-2");
        assert_eq!(notes[2].color, NoteColor::Yellow);
        assert_eq!((notes[2].x, notes[2].y), cascade(0));
        assert_eq!((notes[3].x, notes[3].y), cascade(1));
        assert_ne!(cascade(0), cascade(1));
    }

    #[test]
    fn a_reading_of_the_folder_folds_into_the_notes() {
        let notes = vec![
            note("outside.txt", "old"),
            note("typing.txt", "mine"),
            note("in flight.txt", "newer"),
            note("deleted.txt", "x"),
            note("same.txt", "s"),
        ];
        let mut known: HashMap<String, String> = notes
            .iter()
            .map(|n| (n.id.clone(), n.text.clone()))
            .collect();
        known.insert("in flight.txt".to_owned(), "newer".to_owned());
        let files = [
            file("outside.txt", "changed"),
            file("typing.txt", "theirs"),
            file("in flight.txt", "older"),
            file("same.txt", "s"),
            file("added.txt", "hello"),
            file("trashed.txt", "bye"),
        ];
        let trusted = |id: &str| id != "in flight.txt";
        let edited = |id: &str| id == "typing.txt";
        let trashing = HashSet::from(["trashed.txt".to_owned()]);
        let folded = fold_in(
            &notes, &files, &mut known, &trusted, &edited, &trashing, "DP-1",
        );
        assert_eq!(
            ids(&folded.notes),
            [
                "outside.txt",
                "typing.txt",
                "in flight.txt",
                "same.txt",
                "added.txt"
            ]
        );
        assert_eq!(folded.notes[0].text, "changed");
        // The editor wins, and its next writing replaces the file.
        assert_eq!(folded.notes[1].text, "mine");
        assert_eq!(known["typing.txt"], "theirs");
        // A reading from before the shell's own writing changes nothing.
        assert_eq!(folded.notes[2].text, "newer");
        assert_eq!(known["in flight.txt"], "newer");
        assert_eq!(folded.notes[4].text, "hello");
        assert_eq!(known["added.txt"], "hello");
        assert!(!known.contains_key("deleted.txt"));
        assert_eq!(
            folded.shown,
            vec![("outside.txt".to_owned(), "changed".to_owned())]
        );
        // The same reading again changes nothing.
        let again = fold_in(
            &folded.notes,
            &files,
            &mut known,
            &trusted,
            &edited,
            &trashing,
            "DP-1",
        );
        assert_eq!(again.notes, folded.notes);
        assert!(again.shown.is_empty());
    }

    #[test]
    fn only_a_focused_note_with_unsaved_text_keeps_it_over_an_outside_change() {
        // Focused, typed and not written yet: the editor wins.
        assert!(keeps_own_text(true, Some("typed"), Some("saved")));
        assert!(keeps_own_text(true, Some("typed"), None));
        // Without the keyboard, or with nothing new typed, the file wins.
        assert!(!keeps_own_text(false, Some("typed"), Some("saved")));
        assert!(!keeps_own_text(true, None, Some("saved")));
        assert!(!keeps_own_text(true, Some("saved"), Some("saved")));
        assert!(!keeps_own_text(false, None, None));
    }

    #[test]
    fn a_saved_draft_is_no_draft() {
        let known = HashMap::from([
            ("a.txt".to_owned(), "saved".to_owned()),
            ("b.txt".to_owned(), "saved".to_owned()),
        ]);
        let mut drafts = HashMap::from([
            ("a.txt".to_owned(), "saved".to_owned()),
            ("b.txt".to_owned(), "typed".to_owned()),
            ("c.txt".to_owned(), "new".to_owned()),
        ]);
        forget_saved_drafts(&mut drafts, &known);
        let mut left: Vec<&str> = drafts.keys().map(String::as_str).collect();
        left.sort();
        assert_eq!(left, ["b.txt", "c.txt"]);
    }

    #[test]
    fn a_blurred_note_takes_the_outside_text() {
        // The live bug: typed, saved, the keyboard gone, then the file changed outside.
        let saved = "First old note\nsecond line typed";
        let notes = vec![note("blue.txt", saved)];
        let mut known = HashMap::from([("blue.txt".to_owned(), saved.to_owned())]);
        let files = [file("blue.txt", "Changed outside again\n")];
        let folded = fold_in(
            &notes,
            &files,
            &mut known,
            &|_| true,
            &|_| keeps_own_text(false, None, Some(saved)),
            &HashSet::new(),
            "DP-1",
        );
        assert_eq!(folded.notes[0].text, "Changed outside again\n");
        assert_eq!(known["blue.txt"], "Changed outside again\n");
        assert_eq!(
            folded.shown,
            vec![("blue.txt".to_owned(), "Changed outside again\n".to_owned())]
        );
    }

    #[test]
    fn a_note_not_trusted_stays_without_its_file() {
        let notes = vec![note("just made.txt", "")];
        let mut known = HashMap::new();
        let folded = fold_in(
            &notes,
            &[],
            &mut known,
            &|_| false,
            &|_| false,
            &HashSet::new(),
            "DP-1",
        );
        assert_eq!(ids(&folded.notes), ["just made.txt"]);
    }

    #[test]
    fn the_former_notes_take_the_time_of_their_id() {
        let seconds: i64 = 1_796_000_012;
        let id = format!("{:x}", seconds as u128 * 1_000_000_000 + 345);
        assert_eq!(id_time(&id), Some(seconds));
        assert_eq!(id_time("a"), None);
        assert_eq!(id_time("restored-2"), None);
        let json = format!(
            r#"[{{"id":"{id}","screen":"DP-1","x":10,"y":20,"width":300,"height":250,"color":"green","text":"one"}},
                {{"id":"{id}","text":"same second"}},
                {{"id":"restored","text":"no time"}}]"#
        );
        let mut taken = HashSet::from(["2026-12-01 17.45.25.txt".to_owned()]);
        let notes = convert(parse(&json).unwrap(), 1_796_000_005, local, &mut taken);
        assert_eq!(
            ids(&notes),
            [
                "2026-12-01 17.45.32.txt",
                "2026-12-01 17.45.32 (2).txt",
                "2026-12-01 17.45.25 (2).txt",
            ]
        );
        assert_eq!(notes[0].color, NoteColor::Green);
        assert_eq!((notes[0].x, notes[0].width), (10.0, 300.0));
        assert_eq!(notes[0].text, "one");
        assert_eq!(taken.len(), 4);
    }

    #[test]
    fn the_former_file_is_converted_once() {
        let root = scratch("migrate");
        let (state, dir) = (root.join("state"), root.join("Notes"));
        std::fs::create_dir_all(&state).unwrap();
        let json = r#"[{"id":"x","screen":"DP-1","x":1,"y":2,"width":220,"height":200,"color":"pink","text":"a\tb\nc"},
                       {"id":"y","text":""}]"#;
        std::fs::write(state.join("notes.json"), json).unwrap();
        std::fs::write(state.join("notes.json.unreadable"), "kept").unwrap();
        migrate(&state, &dir, local);
        assert!(!state.join("notes.json").exists());
        assert!(state.join("notes.json.unreadable").exists());
        let files = list_folder(&dir).unwrap();
        let layout = std::fs::read_to_string(layout_path(&state)).unwrap();
        let notes = meet(parse_layout(&layout), &files, "DP-1");
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].text, "a\tb\nc");
        assert_eq!(notes[0].color, NoteColor::Pink);
        assert_eq!(notes[1].text, "");
        // A layout there: a notes.json is left alone.
        std::fs::write(state.join("notes.json"), json).unwrap();
        migrate(&state, &dir, local);
        assert!(state.join("notes.json").exists());
        assert_eq!(list_folder(&dir).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_not_made_yet_is_empty_and_hidden_files_are_left_out() {
        let root = scratch("list");
        assert_eq!(list_folder(&root.join("missing")), Some(Vec::new()));
        std::fs::write(root.join("b.txt"), "B").unwrap();
        std::fs::write(root.join("a.txt"), "A").unwrap();
        std::fs::write(root.join(".a.txt.partial"), "P").unwrap();
        std::fs::write(root.join("a.txt~"), "T").unwrap();
        std::fs::create_dir(root.join("folder.txt")).unwrap();
        assert_eq!(
            list_folder(&root),
            Some(vec![file("a.txt", "A"), file("b.txt", "B")])
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_writing_older_than_a_removal_does_not_make_the_file_again() {
        let root = scratch("remove");
        let name = format!("remove-{}.txt", std::process::id());
        write_note(&root, &name, "text", 10);
        assert_eq!(std::fs::read_to_string(root.join(&name)).unwrap(), "text");
        write_note(&root, &name, "older", 9);
        assert_eq!(std::fs::read_to_string(root.join(&name)).unwrap(), "text");
        // With text: left for the Recycle Bin.
        assert!(remove_note_file(&root, &name, 11));
        write_note(&root, &name, "", 12);
        // Empty: removed at once, and a writing asked before cannot bring it back.
        assert!(!remove_note_file(&root, &name, 13));
        assert!(!root.join(&name).exists());
        write_note(&root, &name, "late", 12);
        assert!(!root.join(&name).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_old_file_reads_with_defaults() {
        // As the shell wrote it before the colours, with a few broken entries.
        let old = r#"[{"id":"a","screen":"DP-1","x":10,"y":20,"width":220,"height":200,"text":"hi"},
                      {"id":"b","color":"chartreuse"},
                      {"screen":"HDMI-A-1","text":"no id"},
                      "not a note"]"#;
        let notes = parse(old).expect("a list");
        assert_eq!(notes.len(), 3);
        assert_eq!(notes[0].color, NoteColor::Yellow);
        assert_eq!((notes[0].x, notes[0].y), (10.0, 20.0));
        assert_eq!(notes[0].text, "hi");
        assert_eq!(notes[1].color, NoteColor::Yellow);
        assert_eq!((notes[1].width, notes[1].height), (NEW_WIDTH, NEW_HEIGHT));
        assert_eq!(notes[2].id, "restored-2");
        assert_eq!(notes[2].text, "no id");
    }

    #[test]
    fn a_file_that_is_not_a_list_is_not_read_as_empty() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("{\"id\":\"a\"}"), None);
        assert_eq!(parse("[{\"id\":"), None);
        assert_eq!(parse("[]"), Some(Vec::new()));
    }

    #[test]
    fn typed_text_goes_into_its_note_and_a_gone_note_takes_none() {
        let mut notes = vec![note("a", "old"), note("b", "kept")];
        let drafts = HashMap::from([
            ("a".to_owned(), "new".to_owned()),
            ("gone".to_owned(), "lost".to_owned()),
        ]);
        apply_drafts(&mut notes, drafts);
        assert_eq!(notes[0].text, "new");
        assert_eq!(notes[1].text, "kept");
        assert_eq!(notes.len(), 2);
    }

    #[test]
    fn a_pressed_note_goes_on_top() {
        let mut notes = vec![note("a", ""), note("b", ""), note("c", "")];
        assert!(to_front(&mut notes, "a"));
        let ids: Vec<&str> = notes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["b", "c", "a"]);
        assert!(!to_front(&mut notes, "a"));
        assert!(!to_front(&mut notes, "missing"));
    }

    #[test]
    fn a_note_of_a_screen_not_connected_shows_on_the_main_screen() {
        let connected = ["DP-1".to_owned(), "HDMI-A-1".to_owned()];
        assert_eq!(home("HDMI-A-1", &connected, "DP-1"), "HDMI-A-1");
        assert_eq!(home("DP-3", &connected, "DP-1"), "DP-1");
        assert_eq!(home("", &connected, "DP-1"), "DP-1");
    }

    #[test]
    fn a_dropped_note_goes_to_the_screen_that_holds_the_most_of_it() {
        // Two screens side by side, the right one higher and smaller.
        let all = [
            screen("DP-1", 0.0, 0.0, 1920.0, 1080.0),
            screen("HDMI-A-1", 1920.0, -200.0, 1280.0, 1024.0),
        ];
        // Mostly on the right one: its coordinates there.
        assert_eq!(
            landing(&all, 1850.0, 100.0, 220.0, 200.0),
            Some(("HDMI-A-1".to_owned(), 0.0, 300.0))
        );
        // Mostly on the left one: kept inside it.
        assert_eq!(
            landing(&all, 1800.0, 100.0, 220.0, 200.0),
            Some(("DP-1".to_owned(), 1700.0, 100.0))
        );
        // Under the right one, where no screen is: the nearest, kept inside it.
        assert_eq!(
            landing(&all, 2500.0, 900.0, 220.0, 200.0),
            Some(("HDMI-A-1".to_owned(), 580.0, 824.0))
        );
        assert_eq!(landing(&[], 0.0, 0.0, 10.0, 10.0), None);
    }

    #[test]
    fn the_box_round_the_screens() {
        let all = [
            screen("DP-1", 0.0, 0.0, 1920.0, 1080.0),
            screen("HDMI-A-1", 1920.0, -200.0, 1280.0, 1024.0),
        ];
        assert_eq!(bounds(&all), Some((0.0, -200.0, 3200.0, 1080.0)));
        assert_eq!(bounds(&[]), None);
    }

    /// Each point of the sheet's margin round the text, in a note of 260 × 200.
    #[test]
    fn a_press_in_the_margin_round_the_text_types_in_the_note() {
        use anti_webui::core::Ui;
        use anti_webui::core::event::{KeyEvent, WindowEvent};
        use anti_webui::core::geometry::{PointF, Scale, SizeI};
        for (x, y) in [(6.0, 60.0), (254.0, 60.0), (100.0, 24.0), (100.0, 193.0)] {
            let text = Rc::new(RefCell::new(String::from("ab")));
            let seen = text.clone();
            let mut ui = Ui::new(move || {
                div().relative().w(260.0).h(200.0).child(text_area(
                    text_editor()
                        .text("ab")
                        .text_size(14.0_f32)
                        .on_change(move |now: &str| *seen.borrow_mut() = now.to_owned()),
                ))
            });
            ui.handle_event(WindowEvent::Resized {
                size: SizeI::new(400, 300),
                scale: Scale::ONE,
            });
            ui.handle_event(WindowEvent::Focused(true));
            ui.update();
            for pressed in [true, false] {
                ui.handle_event(WindowEvent::PointerButton {
                    position: PointF::new(x, y),
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                    time: 0,
                });
            }
            ui.update();
            for pressed in [true, false] {
                ui.handle_event(WindowEvent::Key(KeyEvent {
                    key: Key::Character("Z".into()),
                    text: pressed.then(|| "Z".into()),
                    modifiers: Modifiers::default(),
                    pressed,
                    repeat: false,
                }));
            }
            ui.update();
            assert!(
                text.borrow().contains('Z'),
                "press at {x}, {y}: {}",
                text.borrow()
            );
        }
    }

    #[test]
    fn a_drag_of_the_left_edge_keeps_the_right_edge() {
        let from = (100.0, 50.0, 220.0, 200.0);
        let area = (1920.0, 1080.0);
        assert_eq!(
            resized(from, ResizeEdge::Left, -30.0, 99.0, area),
            (70.0, 50.0, 250.0, 200.0)
        );
        // Past the minimum, the left edge stops; the right one never moves.
        assert_eq!(
            resized(from, ResizeEdge::Left, 500.0, 0.0, area),
            (320.0 - MIN_WIDTH, 50.0, MIN_WIDTH, 200.0)
        );
    }

    #[test]
    fn a_corner_resizes_both_axes_inside_the_screen() {
        let from = (100.0, 50.0, 220.0, 200.0);
        let area = (400.0, 300.0);
        assert_eq!(
            resized(from, ResizeEdge::BottomRight, 500.0, -500.0, area),
            (100.0, 50.0, 300.0, MIN_HEIGHT)
        );
        assert_eq!(
            resized(from, ResizeEdge::TopLeft, -500.0, -500.0, area),
            (0.0, 0.0, 320.0, 250.0)
        );
        assert_eq!(
            resized(from, ResizeEdge::TopRight, 10.0, 20.0, area),
            (100.0, 70.0, 230.0, 180.0)
        );
    }

    #[test]
    fn a_note_bigger_than_its_screen_keeps_its_top_left_inside() {
        assert_eq!(
            keep_inside(50.0, 50.0, 300.0, 300.0, (200.0, 200.0)),
            (0.0, 0.0)
        );
        assert_eq!(
            keep_inside(-5.0, 900.0, 100.0, 100.0, (800.0, 600.0)),
            (0.0, 500.0)
        );
    }
}
