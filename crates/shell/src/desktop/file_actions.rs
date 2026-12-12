//! What the desktop's menus do to files besides opening them: Cut, Copy and Paste on the
//! clipboard of the whole desktop, shortcuts as symbolic links, and Send to. The disk is touched
//! on workers only. See `src/md/features/file-menu.md`.

use super::files::{self, Item};
use anti_webui::prelude::*;
use anti_webui::shell::file_url;
use anti_webui::shell::prelude::*;
use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

/// GTK's and Qt's file managers: `copy` or `cut`, then a URL a line.
const COPIED_FILES: &str = "x-special/gnome-copied-files";
/// Every other program: a URL a line.
const URI_LIST: &str = "text/uri-list";

/// How a name taken is changed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Clash {
    /// A copy: "name - Copy.ext", "name - Copy (2).ext".
    Copy,
    /// A move: "name (2).ext".
    Number,
    /// A shortcut, taken or not: "name - Shortcut.ext", "name - Shortcut (2).ext".
    Shortcut,
}

/// The paths of the files among `items`: the system icons are no files.
fn paths_of(items: &[Item]) -> Vec<PathBuf> {
    items
        .iter()
        .filter(|i| !i.kind.is_system())
        .map(|i| PathBuf::from(&i.path))
        .collect()
}

/// What Cut or Copy puts on the clipboard for `paths`, in each type.
fn clipboard_data(paths: &[PathBuf], cut: bool) -> Vec<(String, Vec<u8>)> {
    let urls: Vec<String> = paths.iter().map(|p| file_url(p)).collect();
    let copied = format!("{}\n{}", if cut { "cut" } else { "copy" }, urls.join("\n"));
    let list: String = urls.iter().map(|u| format!("{u}\r\n")).collect();
    let text = paths
        .iter()
        .map(|p| p.to_string_lossy())
        .collect::<Vec<_>>()
        .join("\n");
    let mut data = vec![
        (COPIED_FILES.to_owned(), copied.into_bytes()),
        (URI_LIST.to_owned(), list.into_bytes()),
    ];
    for mime in ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"] {
        data.push((mime.to_owned(), text.clone().into_bytes()));
    }
    data
}

/// Puts the files of `items` on the clipboard, cut or copied.
pub fn copy(items: &[Item], cut: bool) {
    let paths = paths_of(items);
    if !paths.is_empty() {
        clipboard().set_data(clipboard_data(&paths, cut));
    }
}

/// Whether the clipboard holds files to paste.
pub fn can_paste() -> bool {
    untrack(|| clipboard().mime_types())
        .iter()
        .any(|m| m == COPIED_FILES || m == URI_LIST)
}

/// A local path from a `file://` URL, its percent escapes decoded.
fn path_of_url(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(PathBuf::from(OsString::from_vec(out)))
}

/// The files that a clipboard's content in `mime` names, and whether they were cut.
fn parse_copied(mime: &str, text: &str) -> (bool, Vec<PathBuf>) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let cut = mime == COPIED_FILES && lines.next() == Some("cut");
    let paths = lines
        .filter(|l| !l.starts_with('#'))
        .filter_map(path_of_url)
        .collect();
    (cut, paths)
}

/// The name, the extension with its dot (none for a folder), split as a rename picks it.
fn split_name(name: &str, dir: bool) -> (&str, &str) {
    match name.rfind('.').filter(|&i| i > 0 && !dir) {
        Some(i) => (&name[..i], &name[i..]),
        None => (name, ""),
    }
}

/// The `n`th name to try for `name` (0 first).
fn candidate(name: &str, dir: bool, clash: Clash, n: u32) -> String {
    let (stem, ext) = split_name(name, dir);
    match (clash, n) {
        (Clash::Copy | Clash::Number, 0) => name.to_owned(),
        (Clash::Copy, 1) => format!("{stem} - Copy{ext}"),
        (Clash::Copy, n) => format!("{stem} - Copy ({n}){ext}"),
        (Clash::Number, n) => format!("{stem} ({}){ext}", n + 1),
        (Clash::Shortcut, 0) => format!("{stem} - Shortcut{ext}"),
        (Clash::Shortcut, n) => format!("{stem} - Shortcut ({}){ext}", n + 1),
    }
}

/// The first free path in `folder` for `name`. On a worker only.
fn free_path(folder: &Path, name: &str, dir: bool, clash: Clash) -> PathBuf {
    (0..)
        .map(|n| folder.join(candidate(name, dir, clash, n)))
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .unwrap_or_else(|| folder.join(name))
}

/// Copies a file, a link or a folder and what is in it.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
    } else if meta.is_dir() {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        std::fs::set_permissions(to, meta.permissions())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// Moves a file or a folder: a rename, or a copy then a delete to another disk.
fn move_path(from: &Path, to: &Path) -> io::Result<()> {
    match std::fs::rename(from, to) {
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
            copy_tree(from, to)?;
            if std::fs::symlink_metadata(from)?.is_dir() {
                std::fs::remove_dir_all(from)
            } else {
                std::fs::remove_file(from)
            }
        }
        other => other,
    }
}

/// Copies or moves `paths` into `folder`; the new paths come back. A cut file already there
/// stays; a folder is never copied into itself. On a worker only.
fn paste_into(paths: &[PathBuf], folder: &Path, cut: bool) -> Vec<PathBuf> {
    let mut made = Vec::new();
    for from in paths {
        let Some(name) = from.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        if (cut && from.parent() == Some(folder)) || folder.starts_with(from) {
            continue;
        }
        let dir = std::fs::symlink_metadata(from).is_ok_and(|m| m.is_dir());
        let clash = if cut { Clash::Number } else { Clash::Copy };
        let to = free_path(folder, &name, dir, clash);
        let done = if cut {
            move_path(from, &to)
        } else {
            copy_tree(from, &to)
        };
        if done.is_ok() {
            made.push(to);
        }
    }
    made
}

/// Makes a shortcut (a symbolic link) in `folder` to each of `paths`. On a worker only.
fn link_into(paths: &[PathBuf], folder: &Path) -> Vec<PathBuf> {
    paths
        .iter()
        .filter_map(|from| {
            let name = from.file_name()?.to_string_lossy().into_owned();
            let dir = from.is_dir();
            let to = free_path(folder, &name, dir, Clash::Shortcut);
            std::os::unix::fs::symlink(from, &to).ok().map(|()| to)
        })
        .collect()
}

/// Pastes the files on the clipboard into `folder`: copies, moves of what was cut (the clipboard
/// is then emptied), or shortcuts to them. `done` gets the new paths.
pub fn paste(folder: PathBuf, shortcut: bool, done: impl FnOnce(Vec<PathBuf>) + 'static) {
    let offered = untrack(|| clipboard().mime_types());
    let Some(mime) = [COPIED_FILES, URI_LIST]
        .into_iter()
        .find(|m| offered.iter().any(|o| o == m))
    else {
        return;
    };
    files::in_model(|| clipboard().read(mime)).then(move |bytes| {
        let Some(bytes) = bytes else { return };
        let (cut, paths) = parse_copied(mime, &String::from_utf8_lossy(&bytes));
        if paths.is_empty() {
            return;
        }
        let moving = cut && !shortcut;
        let count = paths.len();
        let job = super::transfers::begin(
            if shortcut {
                "Shortcut"
            } else if moving {
                "Move"
            } else {
                "Copy"
            },
            &folder,
        );
        files::work(
            move || {
                if shortcut {
                    link_into(&paths, &folder)
                } else {
                    paste_into(&paths, &folder, moving)
                }
            },
            move |made| {
                job.finish_count(made.len(), count);
                if moving && made.len() == count {
                    clipboard().clear();
                }
                if !made.is_empty() {
                    crate::sound::cue(crate::sound::Cue::Complete);
                }
                done(made);
            },
        );
    });
}

/// Create shortcut: a link to each of `items`, beside it.
pub fn create_shortcuts(items: &[Item]) {
    let paths = paths_of(items);
    let Some(folder) = paths.first().and_then(|p| p.parent()).map(Path::to_owned) else {
        return;
    };
    files::work(move || link_into(&paths, &folder), |_| {});
}

/// Send to Documents: a copy of each of `items` in the Documents folder.
pub fn send_to_documents(items: &[Item]) {
    let paths = paths_of(items);
    let documents = PathBuf::from(crate::apps::user_dir("DOCUMENTS", "Documents"));
    let job = super::transfers::begin("Copy", &documents);
    let count = paths.len();
    files::work(
        move || {
            let _ = std::fs::create_dir_all(&documents);
            paste_into(&paths, &documents, false)
        },
        move |made| job.finish_count(made.len(), count),
    );
}

/// Send to Compressed (zipped) folder: one `.zip` of `items` beside them, named after `anchor`
/// (the icon the menu was opened on).
pub fn compress(items: &[Item], anchor: &Item) {
    let paths = paths_of(items);
    let Some(folder) = paths.first().and_then(|p| p.parent()).map(Path::to_owned) else {
        return;
    };
    let (stem, _) = split_name(&anchor.name, anchor.is_dir());
    let name = format!("{stem}.zip");
    let job = super::transfers::begin("Archive", &folder.join(&name));
    files::work(
        move || {
            let to = free_path(&folder, &name, false, Clash::Number);
            // Each name from the folder, as "./name", so that one that starts with "-" is no
            // option; links are kept as links (-y).
            let names = paths
                .iter()
                .filter_map(|p| p.file_name())
                .map(|n| Path::new(".").join(n));
            std::process::Command::new("zip")
                .args(["-q", "-r", "-y"])
                .arg(&to)
                .args(names)
                .current_dir(&folder)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        },
        move |ok| job.finish_count(usize::from(ok), 1),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_and_shortcuts_are_named_as_the_explorer_names_them() {
        assert_eq!(candidate("x.txt", false, Clash::Copy, 1), "x - Copy.txt");
        assert_eq!(
            candidate("x.txt", false, Clash::Copy, 2),
            "x - Copy (2).txt"
        );
        assert_eq!(candidate("a.b", true, Clash::Copy, 1), "a.b - Copy");
        assert_eq!(candidate("x.txt", false, Clash::Number, 1), "x (2).txt");
        assert_eq!(candidate(".rc", false, Clash::Copy, 1), ".rc - Copy");
        assert_eq!(
            candidate("x.txt", false, Clash::Shortcut, 0),
            "x - Shortcut.txt"
        );
        assert_eq!(
            candidate("x.txt", false, Clash::Shortcut, 1),
            "x - Shortcut (2).txt"
        );
    }

    #[test]
    fn the_clipboard_names_files_by_url_both_ways() {
        let paths = [PathBuf::from("/d/a b.txt"), PathBuf::from("/d/é")];
        let data = clipboard_data(&paths, true);
        let text = |mime: &str| {
            String::from_utf8(data.iter().find(|(m, _)| m == mime).unwrap().1.clone()).unwrap()
        };
        assert_eq!(
            text(COPIED_FILES),
            "cut\nfile:///d/a%20b.txt\nfile:///d/%C3%A9"
        );
        assert_eq!(
            parse_copied(COPIED_FILES, &text(COPIED_FILES)),
            (true, paths.to_vec())
        );
        assert_eq!(
            parse_copied(URI_LIST, &text(URI_LIST)),
            (false, paths.to_vec())
        );
        assert_eq!(
            parse_copied(
                URI_LIST,
                "# comment\r\nfile://localhost/x\r\nhttp://y/z\r\n"
            ),
            (false, vec![PathBuf::from("/x")])
        );
    }

    #[test]
    fn a_paste_into_the_same_folder_makes_a_copy() {
        let root = std::env::temp_dir().join(format!("shell-paste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (desk, other) = (root.join("desk"), root.join("other"));
        std::fs::create_dir_all(desk.join("dir")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(desk.join("x.txt"), "hi").unwrap();
        std::fs::write(desk.join("dir/in.txt"), "in").unwrap();
        std::fs::write(other.join("x.txt"), "other").unwrap();

        let made = paste_into(&[desk.join("x.txt"), desk.join("dir")], &desk, false);
        assert_eq!(made, [desk.join("x - Copy.txt"), desk.join("dir - Copy")]);
        assert_eq!(
            std::fs::read_to_string(desk.join("dir - Copy/in.txt")).unwrap(),
            "in"
        );
        let made = paste_into(&[desk.join("x.txt")], &desk, false);
        assert_eq!(made, [desk.join("x - Copy (2).txt")]);
        // A folder is not copied into itself.
        assert!(paste_into(std::slice::from_ref(&root), &desk, false).is_empty());
        // A cut from another folder moves; a name taken gets a number.
        let made = paste_into(&[other.join("x.txt")], &desk, true);
        assert_eq!(made, [desk.join("x (2).txt")]);
        assert!(!other.join("x.txt").exists());
        // A cut already there stays.
        assert!(paste_into(&[desk.join("x.txt")], &desk, true).is_empty());

        let made = link_into(&[desk.join("x.txt")], &desk);
        assert_eq!(made, [desk.join("x - Shortcut.txt")]);
        assert_eq!(std::fs::read_link(&made[0]).unwrap(), desk.join("x.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
