mod chooser;
pub(super) mod maintenance;
pub(super) mod processes;
use crate::theme::{item_radius, scheme};
use crate::ui::{cp_link, font};
use std::rc::Rc;
const BLUE: Color = rgb(0x398bd4);
const GREEN: Color = rgb(0x2da77b);
fn panel() -> Div {
    column().border(1.0_f32).p(12.0_f32).dyn_style(|s| {
        s.rounded(item_radius())
            .border_color(scheme().menu_divider)
            .bg(scheme().field)
    })
}
fn line() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(8.0_f32)
        .self_stretch()
}
fn title(label: impl IntoTextSource, size: f32) -> Div {
    div()
        .font_weight(FontWeight::BOLD)
        .text_size(size)
        .dyn_style(|s| s.text_color(scheme().text).font_family(font()))
        .child(text(label))
}
fn chip(
    label: impl IntoTextSource,
    active: impl Fn() -> bool + 'static,
    click: impl Fn() + 'static,
) -> Div {
    let ui = Interaction::new();
    div()
        .flex()
        .items_center()
        .justify_center()
        .px(7.0_f32)
        .h(27.0)
        .border(1.0_f32)
        .select_none()
        .focusable()
        .interaction(ui)
        .access(|a| a.role(Role::Button))
        .on_click(move |_| click())
        .dyn_style(move |s| {
            let c = scheme();
            let on = active();
            s.rounded(item_radius())
                .font_family(font())
                .text_size(13.0_f32)
                .text_color(if on { c.link2 } else { c.text })
                .bg(if on {
                    c.selection
                } else if ui.hovered() {
                    c.hover
                } else {
                    rgba(0)
                })
                .border_color(if on || ui.focus_visible() {
                    c.selection_border
                } else {
                    rgba(0)
                })
        })
        .child(text(label))
}
fn bar(fraction: f32, tint: Color) -> Div {
    let f = fraction.clamp(0.0, 1.0);
    div()
        .flex()
        .flex_row()
        .w_full()
        .h(5.0)
        .rounded(2.0_f32)
        .overflow_clip()
        .dyn_style(|s| s.bg(scheme().menu_divider))
        .child(div().w(0.0).h(5.0).flex_grow(f).bg(tint))
        .child(div().w(0.0).flex_grow(1.0 - f))
}
fn usage(label: String, fraction: f32, tint: Color) -> Div {
    column()
        .gap(3.0_f32)
        .justify_center()
        .child(title(label, 12.0))
        .child(bar(fraction, tint))
}
fn metric(name: &'static str, value: f32, tint: Color) -> Div {
    panel()
        .flex_1()
        .child(
            line()
                .child(note(name))
                .child(div().flex_1())
                .child(title(format!("{value:.1}%"), 20.0)),
        )
        .child(bar(value / 100.0, tint))
}
use super::{heading, note, note_text, pages_a::field};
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
    Fonts,
    Certificates,
}
#[derive(Clone, PartialEq)]
enum Action {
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
    div().flex().flex_col().gap(9.0_f32).self_stretch()
}
fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(8.0_f32)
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
        "fonts/paravent"
    } else {
        "paravent/certificates"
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
fn list(tool: Tool, personal: bool) -> io::Result<Vec<Item>> {
    let mut items = Vec::new();
    match tool {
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
                if personal && file.parent() != Some(&dir) {
                    continue;
                }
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
            items.dedup_by(|a, b| {
                if a.name != b.name || a.action != b.action {
                    return false;
                }
                if !b.detail.split(" · ").any(|s| s == a.detail) {
                    b.detail.push_str(" · ");
                    b.detail.push_str(&a.detail);
                }
                true
            });
        }
        Tool::Certificates => {
            if personal && let Ok(files) = fs::read_dir(folder(tool)?) {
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
            if personal {
                return Ok(items);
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
    sample: Signal<String>,
    personal: Signal<bool>,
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
        self.rows.set(Vec::new());
        self.more.set(false);
        self.status.set("Reading…".into());
        let query = self.query.get_untracked().to_lowercase();
        let tool = self.tool;
        let personal = self.personal.get_untracked();
        task(move || {
            let message = operation().unwrap_or_else(|e| e.to_string());
            let mut items = list(tool, personal)?;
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
        let expanded = signal(false);
        let mut top = line();
        if self.tool == Tool::Certificates {
            top = top.child(desktop_icon(
                if matches!(item.action, Action::Inspect(_)) {
                    "computer"
                } else {
                    "file"
                },
                22.0,
            ));
        }
        top = top.child(
            title(item.name.clone(), 14.0)
                .flex_1()
                .min_w(0.0)
                .overflow_clip(),
        );
        let mut body = column().gap(6.0_f32);
        if self.tool == Tool::Fonts {
            let family = item.name.clone();
            body = body
                .child(
                    div()
                        .font_family(family.as_str())
                        .text_size(26.0_f32)
                        .overflow_clip()
                        .dyn_style(|s| s.text_color(scheme().text))
                        .child(
                            text(move || {
                                let s = self.sample.get();
                                if s.is_empty() {
                                    "The quick brown fox  0123456789".into()
                                } else {
                                    s
                                }
                            })
                            .whitespace_nowrap(),
                        ),
                )
                .child(note(item.detail.clone()));
        }
        if let Action::Remove(path) = item.action.clone() {
            let confirm = signal(false);
            top = top.child(cp_link("Remove", false, move || confirm.set(true)));
            body = body.child(show(
                move || confirm.get(),
                move || {
                    let path = path.clone();
                    row()
                        .child(note(format!(
                            "Remove {}?",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        )))
                        .child(cp_button("Remove", move || {
                            let path = path.clone();
                            self.load(self.offset.get_untracked(), move || {
                                fs::remove_file(&path)?;
                                if self.tool == Tool::Fonts {
                                    command(
                                        "fc-cache",
                                        &[&path.parent().unwrap().to_string_lossy()],
                                    )?;
                                }
                                Ok("Removed.".into())
                            });
                        }))
                        .child(cp_button("Cancel", move || confirm.set(false)))
                },
            ));
        }
        if self.tool == Tool::Certificates {
            let details = signal(String::new());
            top = top.child(chip(
                move || {
                    if expanded.get() {
                        "Close ↑"
                    } else {
                        "Details ↓"
                    }
                },
                move || expanded.get(),
                move || {
                    expanded.update(|v| *v = !*v);
                    if !expanded.get_untracked() || !details.with_untracked(String::is_empty) {
                        return;
                    }
                    if let Action::Inspect(pem) = &item.action {
                        details.set("Reading…".into());
                        let pem = pem.clone();
                        crate::background::off_thread(
                            move || certificate(&pem, true),
                            move |r| {
                                if details.is_alive() {
                                    details.set(r.unwrap_or_else(|e| e.to_string()))
                                }
                            },
                        );
                    } else {
                        details.set(item.detail.clone())
                    }
                },
            ));
            body = body.child(show(
                move || expanded.get(),
                move || {
                    dyn_view(move || {
                        let data = details.get();
                        let mut fields = column().gap(5.0_f32);
                        for detail in data.lines() {
                            let (key, value) = if let Some(v) = detail.strip_prefix("subject=") {
                                ("Issued to", v)
                            } else if let Some(v) = detail.strip_prefix("issuer=") {
                                ("Issued by", v)
                            } else if let Some(v) = detail.strip_prefix("notBefore=") {
                                ("Valid from", v)
                            } else if let Some(v) = detail.strip_prefix("notAfter=") {
                                ("Valid until", v)
                            } else if detail.contains("Fingerprint:") {
                                ("SHA-256", "")
                            } else {
                                ("", detail)
                            };
                            fields = fields.child(
                                line()
                                    .child(note(key).w(94.0))
                                    .child(title(value.to_string(), 13.0).flex_1().min_w(0.0)),
                            );
                        }
                        fields
                    })
                },
            ));
        }
        panel().py(8.0_f32).gap(3.0_f32).child(top).child(body)
    }
}
pub(super) fn page(tool: Tool) -> Div {
    let b = Browser {
        tool,
        query: signal(String::new()),
        sample: signal(String::new()),
        personal: signal(false),
        status: signal(String::new()),
        rows: signal(Vec::new()),
        offset: signal(0),
        more: signal(false),
        busy: signal(false),
    };
    let fonts = tool == Tool::Fonts;
    let (label, icon, action) = if fonts {
        ("Fonts", "documents", "Install font…")
    } else {
        ("Certificates", "file", "Import certificate…")
    };
    let (frame, input) = field(b.query, 175.0);
    let picker = signal(false);
    let mut view = column()
        .child(
            row()
                .child(desktop_icon(icon, 32.0))
                .child(heading(label))
                .child(div().flex_1())
                .child(crate::ui::cp_default_button(action, move || {
                    picker.set(true)
                })),
        )
        .child(show(move || picker.get(), move || chooser::view(b, picker)))
        .child(
            row()
                .child(chip(
                    if fonts {
                        "All families"
                    } else {
                        "System trust"
                    },
                    move || !b.personal.get(),
                    move || {
                        if !b.busy.get_untracked() {
                            b.personal.set(false);
                            b.refresh(0)
                        }
                    },
                ))
                .child(chip(
                    if fonts { "Installed by me" } else { "Personal" },
                    move || b.personal.get(),
                    move || {
                        if !b.busy.get_untracked() {
                            b.personal.set(true);
                            b.refresh(0)
                        }
                    },
                ))
                .child(div().flex_1())
                .child(frame.child(input.on_submit(move |_| b.refresh(0))))
                .child(cp_button("Search", move || b.refresh(0))),
        );
    if fonts {
        let (frame, input) = field(b.sample, 320.0);
        view = view.child(
            row()
                .child(note("Preview text"))
                .child(frame.child(input))
                .child(cp_link("Reset", false, move || b.sample.set(String::new()))),
        );
    } else {
        view=view.child(note_text(move ||if b.personal.get(){"Personal copies do not change system trust."}else{"System trust is read-only. Select Details to check validity and the SHA-256 fingerprint."}));
    }
    b.refresh(0);
    view.child(
        row()
            .child(note_text(move || b.status.get()))
            .child(div().flex_1())
            .child(show(
                move || b.offset.get() > 0,
                move || {
                    cp_link("← Previous", false, move || {
                        b.refresh(b.offset.get_untracked().saturating_sub(SIZE))
                    })
                },
            ))
            .child(show(
                move || b.more.get(),
                move || {
                    cp_link("Next →", false, move || {
                        b.refresh(b.offset.get_untracked() + SIZE)
                    })
                },
            )),
    )
    .child(dyn_view(move || {
        let rows = b.rows.get();
        if rows.is_empty() && !b.busy.get() {
            return panel().child(note("No matches in this collection."));
        }
        rows.into_iter()
            .fold(column().gap(5.0_f32), |view, i| view.child(b.item(i)))
    }))
}
