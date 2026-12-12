pub(super) mod maintenance;
use super::{heading, note, note_text, pages_a::field, sub_heading};
use crate::ui::{cp_button, desktop_icon};
use anti_webui::prelude::*;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tool {
    Tasks,
    Fonts,
    Certificates,
}
#[derive(Clone, PartialEq)]
enum Action {
    End(i32, String),
    Remove(PathBuf),
    Inspect(String),
    None,
}
#[derive(Clone, PartialEq)]
struct Item {
    name: String,
    detail: String,
    action: Action,
}
fn column() -> Div {
    div().flex().flex_col().gap(9.0).self_stretch()
}
fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(8.0)
        .flex_wrap()
        .self_stretch()
}
fn command(name: &str, args: &[&str]) -> io::Result<String> {
    let output = Command::new("timeout")
        .arg("15")
        .arg(name)
        .args(args)
        .env("LC_ALL", "C")
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .next()
                .unwrap_or("No data available.")
                .to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}
fn stamp(pid: i32) -> Option<String> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    Some(stat.rsplit_once(')')?.1.split_whitespace().nth(19)?.into())
}
fn terminate(pid: i32, start: &str) -> io::Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // Pin the process before checking its identity. The kernel can recycle a PID at any time.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0u32) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let handle = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    if stamp(pid).as_deref() != Some(start) {
        return Err(io::Error::other("The process has exited."));
    }
    if unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            handle.as_raw_fd(),
            libc::SIGTERM,
            std::ptr::null::<libc::siginfo_t>(),
            0u32,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
fn folder(tool: Tool) -> io::Result<PathBuf> {
    let root = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| crate::settings::home().map(|h| h.join(".local/share")))
        .ok_or_else(|| io::Error::other("No data folder."))?;
    Ok(root.join(if tool == Tool::Fonts {
        "fonts/shojiwm"
    } else {
        "shojiwm/certificates"
    }))
}
fn certificate(pem: &str, details: bool) -> io::Result<String> {
    // OpenSSL reads only the first certificate. Never send the rest of a
    // bundle or unrelated PEM blocks to its input pipe.
    let begin = "-----BEGIN CERTIFICATE-----";
    let end = "-----END CERTIFICATE-----";
    let invalid = || io::Error::other("Select a file with one PEM certificate.");
    let (_, rest) = pem.split_once(begin).ok_or_else(invalid)?;
    let (body, trailing) = rest.split_once(end).ok_or_else(invalid)?;
    if body.contains(begin) || trailing.contains(begin) || body.len() > 128 * 1024 {
        return Err(invalid());
    }
    let pem = format!("{begin}{body}{end}\n");
    let mut child = Command::new("openssl")
        .arg("x509")
        .args(if details {
            &[
                "-noout",
                "-subject",
                "-issuer",
                "-dates",
                "-sha256",
                "-fingerprint",
            ][..]
        } else {
            &[]
        })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let write = child.stdin.take().unwrap().write_all(pem.as_bytes());
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(invalid());
    }
    write?;
    let output = String::from_utf8_lossy(&out.stdout);
    if details {
        return Ok(output
            .trim()
            .lines()
            .map(|line| {
                if let Some((label, value)) = line.split_once("Fingerprint=") {
                    format!(
                        "{label}Fingerprint:\n{}",
                        value
                            .split(':')
                            .collect::<Vec<_>>()
                            .chunks(12)
                            .map(|row| row.join(":"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n"));
    }
    Ok(output.trim().into())
}
fn create(path: &Path, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    if let Err(e) = file.write_all(data).and_then(|_| file.sync_all()) {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}
fn install(tool: Tool, input: &str) -> io::Result<String> {
    let path = Path::new(input.trim()).canonicalize()?;
    let meta = path.metadata()?;
    if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
        return Err(io::Error::other("Select a file up to 32 MiB."));
    }
    let dir = folder(tool)?;
    let target = dir.join(path.file_name().unwrap());
    if tool == Tool::Fonts {
        if !matches!(
            path.extension()
                .and_then(|v| v.to_str())
                .unwrap_or_default()
                .to_lowercase()
                .as_str(),
            "ttf" | "otf" | "ttc"
        ) {
            return Err(io::Error::other("Select a TrueType or OpenType font."));
        }
        let data = fs::read(&path)?;
        create(&target, &data)?;
        if !command(
            "fc-scan",
            &["--format=%{family}", &target.to_string_lossy()],
        )
        .is_ok_and(|v| !v.is_empty())
        {
            fs::remove_file(target)?;
            return Err(io::Error::other("Invalid font."));
        }
        command("fc-cache", &[&dir.to_string_lossy()])?;
        Ok("Font installed. Restart applications to load it.".into())
    } else {
        let pem = certificate(&fs::read_to_string(path)?, false)?;
        create(&target.with_extension("pem"), pem.as_bytes())?;
        Ok("Public certificate saved.".into())
    }
}
fn list(tool: Tool) -> io::Result<Vec<Item>> {
    let mut items = Vec::new();
    match tool {
        Tool::Tasks => {
            for line in command(
                "ps",
                &[
                    "-u",
                    &unsafe { libc::geteuid() }.to_string(),
                    "-o",
                    "pid=,pcpu=,rss=,comm=",
                    "--sort=-rss",
                ],
            )?
            .lines()
            {
                let mut fields = line.split_whitespace();
                let Some(pid) = fields.next().and_then(|v| v.parse::<i32>().ok()) else {
                    continue;
                };
                let cpu = fields.next().unwrap_or("-");
                let mem = fields
                    .next()
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or_default()
                    / 1024;
                let name = fields.collect::<Vec<_>>().join(" ");
                if matches!(name.as_str(), "ps" | "timeout") {
                    continue;
                }
                let action = if pid as u32 == std::process::id()
                    || pid == unsafe { libc::getppid() }
                    || name.trim_start_matches('.').starts_with("shoji_wm")
                {
                    Action::None
                } else {
                    stamp(pid).map_or(Action::None, |s| Action::End(pid, s))
                };
                items.push(Item {
                    name,
                    detail: format!(
                        "PID {pid}   ·   {mem} MiB   ·   CPU {cpu}% (lifetime average)"
                    ),
                    action,
                });
            }
        }
        Tool::Fonts => {
            let dir = folder(tool)?;
            for line in command(
                "fc-list",
                &["--format=%{family[0]}\t%{style[0]}\t%{file}\n"],
            )?
            .lines()
            {
                let mut fields = line.splitn(3, '\t');
                let (Some(name), Some(style), Some(path)) =
                    (fields.next(), fields.next(), fields.next())
                else {
                    continue;
                };
                let file = PathBuf::from(path);
                let action = if file.parent() == Some(&dir) {
                    Action::Remove(file)
                } else {
                    Action::None
                };
                items.push(Item {
                    name: name.into(),
                    detail: style.into(),
                    action,
                });
            }
            items.sort_by_cached_key(|i| {
                (
                    !matches!(i.action, Action::Remove(_)),
                    i.name.to_lowercase(),
                    i.detail.clone(),
                )
            });
            items.dedup();
        }
        Tool::Certificates => {
            if let Ok(files) = fs::read_dir(folder(tool)?) {
                for file in files.flatten() {
                    let path = file.path();
                    if path.extension().is_some_and(|e| e == "pem") && file.file_type()?.is_file() {
                        let detail = fs::read_to_string(&path)
                            .and_then(|s| certificate(&s, true))
                            .unwrap_or_else(|e| e.to_string());
                        items.push(Item {
                            name: file.file_name().to_string_lossy().into(),
                            detail,
                            action: Action::Remove(path),
                        });
                    }
                }
            }
            let bundle = fs::read_to_string("/etc/ssl/certs/ca-certificates.crt")?;
            for part in bundle.split("-----END CERTIFICATE-----") {
                if let Some((name, body)) = part.split_once("-----BEGIN CERTIFICATE-----") {
                    items.push(Item {
                        name: name
                            .trim()
                            .lines()
                            .last()
                            .unwrap_or("System certificate")
                            .into(),
                        detail: "System trust".into(),
                        action: Action::Inspect(format!(
                            "-----BEGIN CERTIFICATE-----{body}-----END CERTIFICATE-----\n"
                        )),
                    });
                }
            }
        }
    }
    Ok(items)
}
const SIZE: usize = 8;
#[derive(Clone, Copy)]
struct Browser {
    tool: Tool,
    query: Signal<String>,
    status: Signal<String>,
    rows: Signal<Vec<Item>>,
    offset: Signal<usize>,
    more: Signal<bool>,
    busy: Signal<bool>,
}
impl Browser {
    fn load(self, offset: usize, operation: impl FnOnce() -> io::Result<String> + Send + 'static) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.status.set("Reading…".into());
        let query = self.query.get_untracked().to_lowercase();
        let tool = self.tool;
        task(move || {
            let message = operation().unwrap_or_else(|e| e.to_string());
            let mut items = list(tool)?;
            items.retain(|i| {
                i.name.to_lowercase().contains(&query) || i.detail.to_lowercase().contains(&query)
            });
            let count = items.len();
            let start = offset.min(count.saturating_sub(1) / SIZE * SIZE);
            Ok::<_, io::Error>((
                message,
                count,
                start,
                items.into_iter().skip(start).take(SIZE).collect::<Vec<_>>(),
            ))
        })
        .then(move |result| {
            if !self.busy.is_alive() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok((message, count, start, items)) => {
                    self.status.set(format!(
                        "{message}  {}–{} of {count}",
                        (start + 1).min(count),
                        start + items.len()
                    ));
                    self.more.set(start + SIZE < count);
                    self.offset.set(start);
                    self.rows.set(items);
                }
                Err(e) => {
                    self.rows.set(Vec::new());
                    self.status.set(e.to_string());
                }
            }
        });
    }
    fn refresh(self, offset: usize) {
        self.load(offset, || Ok(String::new()))
    }
    fn item(self, item: Item) -> Div {
        let mut line = row().child(sub_heading(item.name.clone()));
        let mut card = column();
        if self.tool == Tool::Fonts {
            card = card.child(
                div()
                    .font_family(item.name.as_str())
                    .text_size(20.0)
                    .dyn_style(|s| s.text_color(crate::theme::scheme().text))
                    .child(text("Aa Bb Cc   École   0123456789")),
            );
        }
        match item.action {
            Action::None => (),
            Action::Inspect(pem) => {
                let detail = signal(String::new());
                line = line.child(cp_button("Inspect", move || {
                    let data = pem.clone();
                    task(move || certificate(&data, true)).then(move |r| {
                        if detail.is_alive() {
                            detail.set(r.unwrap_or_else(|e| e.to_string()))
                        }
                    });
                }));
                card = card.child(show(
                    move || !detail.with(String::is_empty),
                    move || note_text(move || detail.get()),
                ));
            }
            action => {
                let confirm = signal(false);
                let label = if self.tool == Tool::Tasks {
                    "End task"
                } else {
                    "Remove"
                };
                line = line
                    .child(cp_button(label, move || confirm.set(true)))
                    .child(show(
                        move || confirm.get(),
                        move || {
                            let action = action.clone();
                            row()
                                .child(cp_button("Confirm", move || {
                                    let action = action.clone();
                                    confirm.set(false);
                                    self.load(self.offset.get_untracked(), move || match action {
                                        Action::End(pid, start) => {
                                            terminate(pid, &start)?;
                                            Ok("Termination requested.".into())
                                        }
                                        Action::Remove(path) => {
                                            fs::remove_file(&path)?;
                                            if self.tool == Tool::Fonts {
                                                command(
                                                    "fc-cache",
                                                    &[&path.parent().unwrap().to_string_lossy()],
                                                )?;
                                            }
                                            Ok("Removed.".into())
                                        }
                                        _ => unreachable!(),
                                    });
                                }))
                                .child(cp_button("Cancel", move || confirm.set(false)))
                        },
                    ));
            }
        }
        column().child(line).child(note(item.detail)).child(card)
    }
}
pub(super) fn page(tool: Tool) -> Div {
    let b = Browser {
        tool,
        query: signal(String::new()),
        status: signal(String::new()),
        rows: signal(Vec::new()),
        offset: signal(0),
        more: signal(false),
        busy: signal(false),
    };
    let (title, icon, hint) = match tool {
        Tool::Tasks => (
            "Task Manager",
            "computer",
            "Your processes, by resident memory. Refresh to update the readings.",
        ),
        Tool::Fonts => (
            "Fonts",
            "documents",
            "Enter the full path of a TTF, TTC or OTF file.",
        ),
        Tool::Certificates => (
            "Certificates",
            "file",
            "Enter the full path of a PEM file. Import saves a personal copy without changing system trust.",
        ),
    };
    let mut view = column()
        .child(row().child(desktop_icon(icon, 32.0)).child(heading(title)))
        .child(note(hint));
    if tool != Tool::Tasks {
        let path = signal(String::new());
        let (frame, input) = field(path, 310.0);
        view = view.child(row().child(frame.child(input)).child(cp_button(
            if tool == Tool::Fonts {
                "Install"
            } else {
                "Import"
            },
            move || {
                let path = path.get_untracked();
                b.query.set(String::new());
                b.load(0, move || install(tool, &path));
            },
        )));
    }
    let (frame, input) = field(b.query, 190.0);
    b.refresh(0);
    view.child(
        row()
            .child(frame.child(input.on_submit(move |_| b.refresh(0))))
            .child(cp_button("Search", move || b.refresh(0)))
            .child(cp_button("Refresh", move || {
                b.refresh(b.offset.get_untracked())
            }))
            .child(show(
                move || b.offset.get() > 0,
                move || {
                    cp_button("Previous", move || {
                        b.refresh(b.offset.get_untracked().saturating_sub(SIZE))
                    })
                },
            ))
            .child(show(
                move || b.more.get(),
                move || cp_button("Next", move || b.refresh(b.offset.get_untracked() + SIZE)),
            )),
    )
    .child(note_text(move || b.status.get()))
    .child(dyn_view(move || {
        b.rows
            .get()
            .into_iter()
            .fold(column(), |view, i| view.child(b.item(i)))
    }))
}
