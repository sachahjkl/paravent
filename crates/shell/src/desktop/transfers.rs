use crate::control_panel::note;
use crate::ui::{cp_button, themed_scroll};
use anti_webui::prelude::*;
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError, Sender},
};
use std::time::Duration;

#[derive(Clone)]
struct Entry {
    id: u64,
    label: String,
    status: String,
    finished: bool,
    cancel: Option<Sender<()>>,
}

fn history() -> &'static SharedSignal<Vec<Entry>> {
    static HISTORY: OnceLock<SharedSignal<Vec<Entry>>> = OnceLock::new();
    HISTORY.get_or_init(|| shared_signal(Vec::new()))
}

pub(crate) fn clear() {
    history().update(|list| list.retain(|e| !e.finished));
}

pub(crate) struct Job(u64);

pub(crate) fn begin(kind: &str, target: &Path) -> Job {
    if !crate::settings::settings().with_untracked(|s| s.transfers) {
        return Job(0);
    }
    let name = target
        .file_name()
        .unwrap_or(target.as_os_str())
        .to_string_lossy();
    start(format!("{kind} · {name}"), None)
}

fn start(label: String, cancel: Option<Sender<()>>) -> Job {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    history().update(|list| {
        list.insert(
            0,
            Entry {
                id,
                label,
                status: "In progress…".into(),
                finished: false,
                cancel,
            },
        )
    });
    Job(id)
}

impl Job {
    fn update(&self, status: String, finished: bool) {
        if self.0 == 0 {
            return;
        }
        history().update(|list| {
            if let Some(item) = list.iter_mut().find(|e| e.id == self.0) {
                item.status = status;
                item.finished = finished;
                if finished {
                    item.cancel = None;
                }
            }
            let mut kept = 0;
            list.retain(|item| {
                if !item.finished {
                    return true;
                }
                kept += 1;
                kept <= 32
            });
        });
    }

    pub(crate) fn finish_count(self, done: usize, total: usize) {
        self.update(
            if done == total {
                "Completed".into()
            } else {
                format!("{done} of {total} completed. Check the destination.")
            },
            true,
        );
    }
}

fn filename(address: &str) -> Option<&str> {
    let rest = address.strip_prefix("https://")?.split(['?', '#']).next()?;
    let (host, path) = rest.split_once('/')?;
    if host.is_empty() || host.contains('@') || address.chars().any(char::is_whitespace) {
        return None;
    }
    let name = path.rsplit('/').next()?;
    (!name.is_empty() && !name.starts_with('.') && name.len() <= 255).then_some(name)
}

pub(crate) fn download(address: &str) -> bool {
    let Some(name) = filename(address) else {
        start("Download".into(), None)
            .update("Enter an HTTPS URL ending in a file name.".into(), true);
        return false;
    };
    let folder = crate::apps::user_dir("DOWNLOAD", "Downloads");
    let target = Path::new(&folder).join(name);
    let (cancel, stop) = mpsc::channel();
    let job = start(format!("Download · {name}"), Some(cancel));
    let address = address.to_owned();
    std::thread::spawn(move || {
        let result = save(&address, &target, &stop, &job);
        job.update(
            match result {
                Ok(()) => "Completed".into(),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    "The destination already exists.".into()
                }
                Err(e) => e.to_string(),
            },
            true,
        );
    });
    true
}

fn save(address: &str, target: &Path, stop: &Receiver<()>, job: &Job) -> io::Result<()> {
    let dir = target
        .parent()
        .ok_or_else(|| io::Error::other("No download folder."))?;
    std::fs::create_dir_all(dir)?;
    if std::fs::symlink_metadata(target).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let part = dir.join(format!(".paravent-{}-{}.part", std::process::id(), job.0));
    let file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&part)?;
    let result = (|| {
        let mut child = Command::new("curl")
            .args([
                "-q",
                "--globoff",
                "--silent",
                "--fail",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--connect-timeout",
                "15",
                "--speed-limit",
                "1",
                "--speed-time",
                "60",
                "--",
                address,
            ])
            .stdin(Stdio::null())
            .stdout(file)
            .spawn()?;
        loop {
            if let Some(status) = child.try_wait()? {
                if !status.success() {
                    return Err(io::Error::other(format!("Download failed ({status}).")));
                }
                return std::fs::hard_link(&part, target);
            }
            if !matches!(
                stop.recv_timeout(Duration::from_millis(300)),
                Err(RecvTimeoutError::Timeout)
            ) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::other("Cancelled"));
            }
            if let Ok(meta) = part.metadata() {
                job.update(format!("{} KiB received", meta.len() / 1024), false);
            }
        }
    })();
    let _ = std::fs::remove_file(part);
    result
}

pub(crate) fn list() -> Div {
    div().child(dyn_view(|| {
        let mut rows = div().flex().flex_col().gap(8.0_f32);
        let entries = history().get();
        if entries.is_empty() {
            return div().child(note("No transfers yet."));
        }
        for entry in entries {
            let mut row = div().flex().flex_row().items_center().gap(8.0_f32).child(
                note(format!("{}\n{}", entry.label, entry.status))
                    .flex_1()
                    .min_w(0.0),
            );
            if let Some(stop) = entry.cancel {
                row = row.child(cp_button("Cancel", move || {
                    let _ = stop.send(());
                }));
            }
            rows = rows.child(row);
        }
        div().child(themed_scroll(rows).max_h(205.0))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_files_and_dangling_links_block_downloads() {
        let dir = std::env::temp_dir().join(format!("shell-download-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("original");
        let link = dir.join("link");
        std::fs::write(&file, b"keep").unwrap();
        std::os::unix::fs::symlink(dir.join("missing"), &link).unwrap();
        let (_cancel, stop) = mpsc::channel();
        for path in [&file, &link] {
            assert_eq!(
                save("", path, &stop, &Job(0)).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
        }
        assert_eq!(std::fs::read(&file).unwrap(), b"keep");
        assert!(link.is_symlink());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn download_names_stay_in_the_chosen_folder() {
        assert_eq!(
            filename("https://example.org/a/file.zip?x=/other"),
            Some("file.zip")
        );
        for url in [
            "file:///tmp/x",
            "https://example.org/../",
            "https://example.org/..",
            "https://example.org/.hidden",
            "https://example.org/?x=/other",
        ] {
            assert_eq!(filename(url), None);
        }
    }
}
