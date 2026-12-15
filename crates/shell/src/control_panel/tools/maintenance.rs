use super::*;
use crate::settings::{self, Settings};
use std::time::{SystemTime, UNIX_EPOCH};

// Rust panics restart the shell without a core dump.
fn shell_crashes() -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = fs::File::open(crate::paths::state_dir().join("shell-crashes.log")) else {
        return String::new();
    };
    let mut tail = Vec::new();
    let start = file
        .metadata()
        .map_or(0, |m| m.len().saturating_sub(256 * 1024));
    if file.seek(SeekFrom::Start(start)).is_err()
        || file.take(256 * 1024).read_to_end(&mut tail).is_err()
    {
        return String::new();
    }
    let mut entries = String::new();
    for block in String::from_utf8_lossy(&tail).rsplit("--- ").take(10) {
        let Some((stamp, _)) = block.split_once(" (unix time)") else {
            continue;
        };
        let Ok(seconds) = stamp.parse::<u64>() else {
            continue;
        };
        let date = command("date", &["-d", &format!("@{seconds}"), "+%F %T"])
            .unwrap_or_else(|_| stamp.into());
        let message = block.lines().nth(2).unwrap_or("Shell stopped");
        let source = block
            .lines()
            .filter_map(|line| line.split_once("paravent_shell::"))
            .map(|(_, name)| name)
            .find(|name| !name.starts_with("keep_crashes"))
            .unwrap_or("shell");
        entries.push_str(&format!("{date} · {source}\n{message}\n"));
    }
    entries
}

fn report(topic: &str) -> io::Result<String> {
    match topic {
        "Startup" => command("systemd-analyze", &["--user", "blame", "--no-pager"])
            .map(|s| format!("User service activation times. Services can run in parallel.\n{s}")),
        "Reliability" => command(
            "journalctl",
            &[
                "--user",
                "--no-pager",
                "-p",
                "err",
                "-n",
                "30",
                "--since",
                "7 days ago",
                "-o",
                "short-iso",
            ],
        ),
        "Crashes" => Ok(format!(
            "{}{}",
            shell_crashes(),
            command(
                "coredumpctl",
                &[
                    "--no-pager",
                    "--reverse",
                    "--since",
                    "30 days ago",
                    "list",
                    &format!("COREDUMP_UID={}", unsafe { libc::geteuid() }),
                ],
            )
            .unwrap_or_else(|e| e.to_string())
        )),
        "Storage" => command(
            "df",
            &[
                "-h",
                "-x",
                "tmpfs",
                "-x",
                "devtmpfs",
                "--output=target,used,avail,pcent",
            ],
        ),
        "Updates" => {
            let version = command("nixos-version", &[]).unwrap_or_else(|_| "Unavailable".into());
            let profile = command("nix", &["profile", "list", "--json"])?;
            let data: serde_json::Value = serde_json::from_str(&profile)?;
            let packages = data["elements"]
                .as_object()
                .ok_or_else(|| io::Error::other("Cannot read the user profile."))?
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let result = Command::new("timeout")
                .args(["45", "nix", "profile", "upgrade", "--all", "--dry-run"])
                .output()?;
            let output = format!(
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            let summary = output
                .lines()
                .filter(|line| {
                    line.starts_with("upgrading ")
                        || line.starts_with("warning:")
                        || line.starts_with("error:")
                })
                .collect::<Vec<_>>()
                .join("\n");
            let message = if !result.status.success() {
                format!("Update check failed. {output}")
            } else if summary.is_empty() {
                "No user profile upgrades reported.".into()
            } else {
                summary
            };
            Ok(format!(
                "Installed system: {version}\nUser profile: {packages}\n{message}"
            ))
        }
        _ => unreachable!(),
    }
}
fn directory() -> PathBuf {
    settings::config_home().join("shojiwm/backups")
}
fn backup(current: &Settings) -> io::Result<PathBuf> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let path = directory().join(format!(
        "settings-{}-{:09}.json",
        now.as_secs(),
        now.subsec_nanos()
    ));
    create(&path, &serde_json::to_vec_pretty(&current.to_json())?)?;
    Ok(path)
}
fn read_backup(path: &Path) -> io::Result<Settings> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return Err(io::Error::other("Invalid backup file."));
    }
    let data: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    let saved = Settings::from_json(&data);
    if saved.to_json() != data {
        return Err(io::Error::other(
            "Incomplete or incompatible settings backup.",
        ));
    }
    Ok(saved)
}

#[test]
fn backup_round_trip_rejects_partial_settings_and_existing_files() {
    let path = std::env::temp_dir().join(format!(
        "paravent-backup-{}-{}.json",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let current = Settings::from_json(
        &serde_json::json!({"gadgets":{"network":{"enabled":true,"right":170.0}},"virtualDesktops":true}),
    );
    create(
        &path,
        &serde_json::to_vec_pretty(&current.to_json()).unwrap(),
    )
    .unwrap();
    assert!(create(&path, b"{}").is_err());
    assert_eq!(read_backup(&path).unwrap(), current);
    fs::write(&path, b"{}").unwrap();
    assert!(read_backup(&path).is_err());
    fs::remove_file(path).unwrap();
}

fn backups() -> io::Result<Vec<(String, PathBuf)>> {
    let mut files = vec![];
    if !directory().try_exists()? {
        return Ok(Vec::new());
    }
    for entry in fs::read_dir(directory())?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("settings-")
            || !name.ends_with(".json")
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        let time = entry
            .metadata()?
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_secs();
        files.push((time, entry.path()));
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    Ok(files
        .into_iter()
        .take(12)
        .map(|(time, path)| {
            let label = command("date", &["-d", &format!("@{time}"), "+%F %T"])
                .unwrap_or_else(|_| time.to_string());
            (label, path)
        })
        .collect())
}
fn duration(label: &str) -> Option<f32> {
    if let Some(ms) = label.strip_suffix("ms") {
        return ms.parse().ok();
    }
    if let Some(minutes) = label.strip_suffix("min") {
        return Some(minutes.parse::<f32>().ok()? * 60000.0);
    }
    Some(label.strip_suffix('s')?.parse::<f32>().ok()? * 1000.0)
}
fn report_view(topic: &str, rows: Vec<String>) -> Div {
    if rows.is_empty() {
        return panel().child(note("No entries."));
    }
    if rows.len() == 1
        && (rows[0] == "Reading…"
            || rows[0].starts_with("Failed")
            || rows[0].starts_with("No ")
            || rows[0].starts_with("--"))
    {
        return panel().child(
            row()
                .child(desktop_icon("calendar", 28.0))
                .child(note(rows[0].clone())),
        );
    }
    let mut list = column().gap(6.0_f32);
    if topic == "Startup" {
        let services = rows
            .iter()
            .filter_map(|s| {
                let (time, name) = s.trim().split_once(' ')?;
                Some((duration(time)?, time, name.trim()))
            })
            .collect::<Vec<_>>();
        let peak = services.first().map_or(1.0, |s| s.0.max(1.0));
        list = list.child(
            row()
                .child(note("User services · longest activation first"))
                .child(div().flex_1())
                .child(cp_link("Startup programs", false, || {
                    crate::control_panel::open_page("startup")
                })),
        );
        let mut chart = panel().gap(12.0_f32);
        for (ms, time, name) in services {
            chart = chart.child(
                column()
                    .gap(4.0_f32)
                    .child(
                        line()
                            .child(
                                title(name.trim_end_matches(".service").to_string(), 13.0).flex_1(),
                            )
                            .child(note(time)),
                    )
                    .child(bar(
                        ms / peak,
                        if ms >= 1000.0 { rgb(0xd99538) } else { BLUE },
                    )),
            );
        }
        return list.child(chart);
    }
    if topic == "Storage" {
        for entry in rows.iter().skip(1) {
            let mut fields = entry.split_whitespace().rev();
            let Some(percent) = fields
                .next()
                .and_then(|v| v.trim_end_matches('%').parse::<f32>().ok())
            else {
                continue;
            };
            let free = fields.next().unwrap_or("-");
            let used = fields.next().unwrap_or("-");
            let mount = fields.rev().collect::<Vec<_>>().join(" ");
            let info = format!("{used} used  ·  {free} free");
            list = list.child(
                panel()
                    .child(
                        line()
                            .child(desktop_icon("computer", 28.0))
                            .child(title(mount.clone(), 15.0).flex_1())
                            .child(title(format!("{percent:.0}%"), 17.0)),
                    )
                    .child(bar(
                        percent / 100.0,
                        if percent >= 90.0 {
                            rgb(0xda644a)
                        } else {
                            GREEN
                        },
                    ))
                    .child(row().child(note(info)).child(div().flex_1()).child(cp_link(
                        "Open folder",
                        false,
                        move || {
                            let path = mount.clone();
                            crate::background::off_thread(
                                move || Command::new("xdg-open").arg(path).status(),
                                |_| {},
                            );
                        },
                    ))),
            );
        }
        return list;
    }
    if topic == "Updates" {
        for entry in rows {
            let (name, value) = entry
                .split_once(": ")
                .unwrap_or(("User profile", entry.as_str()));
            let label = if name.starts_with("upgrading ") {
                "Update available"
            } else {
                name
            };
            list = list.child(
                panel()
                    .child(
                        line()
                            .child(desktop_icon(
                                if label == "Installed system" {
                                    "computer"
                                } else {
                                    "downloads"
                                },
                                26.0,
                            ))
                            .child(title(label.to_string(), 15.0)),
                    )
                    .child(note(value.replace("&", "\n&"))),
            );
        }
        return list;
    }
    let mut events = rows.into_iter().peekable();
    while let Some(entry) = events.next() {
        if entry.is_empty() {
            continue;
        }
        let (at, source) = entry
            .split_once(" · ")
            .or_else(|| entry.split_once(' '))
            .unwrap_or(("", entry.as_str()));
        let body = if entry.contains(" · ") {
            events.next().unwrap_or_default()
        } else {
            String::new()
        };
        let mut card = panel()
            .flex_1()
            .gap(4.0_f32)
            .child(note(at))
            .child(title(source.to_string(), 13.0));
        if !body.is_empty() {
            card = card.child(note(body))
        }
        list = list.child(
            line()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .self_stretch()
                        .child(div().w(2.0).h(15.0).bg(BLUE))
                        .child(div().w(10.0).h(10.0).rounded(5.0_f32).bg(rgb(0xd87b44)))
                        .child(div().w(2.0).flex_1().bg(BLUE)),
                )
                .child(card),
        );
    }
    list
}
pub(in crate::control_panel) fn page() -> Div {
    let status = signal(String::new());
    let saved = signal(Vec::<(String, PathBuf)>::new());
    let busy = signal(false);
    let refresh = move || {
        task(backups).then(move |result| {
            if saved.is_alive() {
                match result {
                    Ok(items) => saved.set(items),
                    Err(e) => status.set(e.to_string()),
                }
            }
        })
    };
    refresh();
    let save = move |source: Option<PathBuf>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let current = settings::settings().get_untracked();
        task(move || {
            let restored = source.as_deref().map(read_backup).transpose()?;
            let path = backup(&current)?;
            Ok::<_, io::Error>((current, restored, path))
        })
        .then(move |result| {
            if !status.is_alive() {
                return;
            }
            busy.set(false);
            match result {
                Ok((before, Some(restored), _)) => {
                    if settings::settings().with_untracked(|s| s == &before) {
                        settings::change(|s| *s = restored);
                        status.set("Settings restored. Previous settings backed up.".into());
                    } else {
                        status.set("Settings changed during backup. Try again.".into());
                    }
                }
                Ok((_, None, path)) => status.set(format!("Saved {}", path.display())),
                Err(e) => status.set(e.to_string()),
            }
            refresh();
        });
    };
    let result = signal(Vec::<String>::new());
    let topic = signal("Startup");
    let ticket = signal(0u64);
    let load = move |name: &'static str| {
        topic.set(name);
        let id = ticket.get_untracked() + 1;
        ticket.set(id);
        result.set(vec!["Reading…".into()]);
        task(move || {
            let data = report(name).unwrap_or_else(|e| format!("Failed to read {name}: {e}"));
            data.lines()
                .take(40)
                .map(|s| s.chars().take(350).collect::<String>())
                .collect::<Vec<_>>()
        })
        .then(move |rows| {
            if ticket.is_alive() && ticket.get_untracked() == id {
                result.set(rows)
            }
        });
    };
    load("Startup");
    let mut tabs = row();
    for label in [
        "Startup",
        "Reliability",
        "Crashes",
        "Storage",
        "Updates",
        "Recovery",
    ] {
        tabs = tabs.child(chip(
            label,
            move || topic.get() == label,
            move || {
                if label == "Recovery" {
                    topic.set(label);
                    refresh()
                } else {
                    load(label)
                }
            },
        ));
    }
    let recovery = move || {
        let backup=panel().child(row().child(desktop_icon("folder",32.0)).child(title("Desktop settings",16.0)).child(div().flex_1()).child(crate::ui::cp_default_button("Back up now", move || save(None))))
        .child(note("Save preferences and layouts. Restoring a backup saves the current settings first."));
        column()
            .child(backup)
            .child(note_text(move || status.get()))
            .child(dyn_view(move || {
                saved
                    .get()
                    .into_iter()
                    .fold(column(), |list, (date, path)| {
                        let confirm = signal(false);
                        let summary = row()
                            .child(desktop_icon("calendar", 24.0))
                            .child(title(date, 14.0))
                            .child(div().flex_1())
                            .child(cp_button("Restore", move || confirm.set(true)));
                        list.child(panel().child(summary).child(show(
                            move || confirm.get(),
                            move || {
                                let path = path.clone();
                                row()
                                    .child(cp_button("Replace settings", move || {
                                        confirm.set(false);
                                        save(Some(path.clone()))
                                    }))
                                    .child(cp_button("Cancel", move || confirm.set(false)))
                            },
                        )))
                    })
            }))
    };
    column()
        .child(
            row()
                .child(desktop_icon("computer", 32.0))
                .child(heading("Maintenance and Recovery")),
        )
        .child(tabs)
        .child(show(move || topic.get() == "Recovery", recovery))
        .child(show(
            move || topic.get() != "Recovery",
            move || dyn_view(move || report_view(topic.get(), result.get())),
        ))
}
