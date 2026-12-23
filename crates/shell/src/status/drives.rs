//! USB disks use the kernel disk sequence as well as a reusable /dev name.
use super::*;
use crate::ui::{cp_button, desktop_icon, section_title, themed_scroll};
use serde_json::Value;
use std::process::Command;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Action {
    disk: String,
    sequence: u64,
    path: String,
    verb: &'static str,
}

#[derive(Clone, Debug)]
struct Row {
    label: String,
    info: String,
    tone: StatusTone,
    action: Option<Action>,
}

fn capacity(bytes: u64) -> String {
    if bytes < 1024 * 1024 * 1024 {
        format!("{} MiB", bytes / 1048576)
    } else {
        format!("{:.1} GiB", bytes as f64 / 1073741824.0)
    }
}

fn children(v: &Value) -> &[Value] {
    v["children"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn mounted(v: &Value) -> Option<&str> {
    v["mountpoints"].as_array()?.iter().find_map(Value::as_str)
}

fn busy(v: &Value) -> bool {
    mounted(v).is_some()
        || !matches!(v["type"].as_str(), Some("disk" | "part"))
        || children(v).iter().any(busy)
}

fn rows(tree: &Value) -> Vec<Row> {
    let mut list = vec![];
    for disk in tree["blockdevices"].as_array().into_iter().flatten() {
        if disk["tran"] != "usb" || disk["type"] != "disk" {
            continue;
        }
        let (Some(name), Some(sequence)) = (disk["path"].as_str(), disk["disk-seq"].as_u64())
        else {
            continue;
        };
        let action = |verb, path: &str| Action {
            disk: name.into(),
            sequence,
            path: path.into(),
            verb,
        };
        let can_eject = !busy(disk);
        list.push(Row {
            label: disk["model"].as_str().unwrap_or(name).into(),
            info: format!(
                "{} · {}",
                name,
                capacity(disk["size"].as_u64().unwrap_or(0))
            ),
            tone: if can_eject {
                StatusTone::Info
            } else {
                StatusTone::Neutral
            },
            action: can_eject.then(|| action("power-off", name)),
        });
        for part in std::iter::once(disk).chain(children(disk)) {
            let Some(fs) = part["fstype"].as_str() else {
                continue;
            };
            let Some(path) = part["path"].as_str() else {
                continue;
            };
            let location = mounted(part);
            let info = match location {
                Some(folder) => format!(
                    "{folder} · {} free",
                    part["fsavail"]
                        .as_u64()
                        .map(capacity)
                        .unwrap_or_else(|| "unknown".into())
                ),
                None => format!("{} · {fs}", capacity(part["size"].as_u64().unwrap_or(0))),
            };
            let allowed = children(part).is_empty()
                && !matches!(
                    fs,
                    "swap" | "crypto_LUKS" | "LVM2_member" | "linux_raid_member"
                )
                && location.is_none_or(|p| {
                    p.starts_with("/run/media/")
                        || p.starts_with("/media/")
                        || p.starts_with("/mnt/")
                });
            list.push(Row {
                label: part["label"].as_str().unwrap_or(path).into(),
                info,
                tone: if location.is_some() {
                    StatusTone::Good
                } else {
                    StatusTone::Neutral
                },
                action: allowed.then(|| {
                    action(
                        if location.is_some() {
                            "unmount"
                        } else {
                            "mount"
                        },
                        path,
                    )
                }),
            });
        }
    }
    list
}

fn scan() -> Result<Vec<Row>, String> {
    let out = Command::new("lsblk")
        .args([
            "--tree",
            "-Jb",
            "-o",
            "NAME,PATH,TRAN,TYPE,FSTYPE,FSAVAIL,MOUNTPOINTS,LABEL,MODEL,DISK-SEQ,SIZE",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    serde_json::from_slice(&out.stdout)
        .map(|v| rows(&v))
        .map_err(|e| e.to_string())
}

fn perform(action: &Action) -> Result<String, String> {
    if !scan()?.iter().any(|r| r.action.as_ref() == Some(action)) {
        return Err("The disk changed. Check the drive before trying again.".into());
    }
    let out = Command::new("udisksctl")
        .args([
            action.verb,
            "--block-device",
            &action.path,
            "--no-user-interaction",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().into());
    }
    if action.verb == "power-off" {
        Ok("You can now remove the drive.".into())
    } else {
        Ok(String::from_utf8_lossy(&out.stdout).trim().into())
    }
}

thread_local! {
    static PRESENT: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
}

pub(super) fn install() {
    let present = signal(false);
    PRESENT.with(|s| s.set(Some(present)));
    let enabled = memo(|| crate::settings::settings().with(|s| s.usb_panel));
    effect(move || {
        present.set(false);
        if !enabled.get() {
            super::close(Panel::Drives);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let previous = Cell::new(None);
        let updates = ui_channel(move |found: bool| {
            if !done.load(Ordering::Acquire) {
                if previous
                    .replace(Some(found))
                    .is_some_and(|old| old != found)
                {
                    use crate::sound::{Cue, cue};
                    cue(if found { Cue::Connect } else { Cue::Disconnect });
                }
                present.set_if_changed(found);
            }
        });
        let worker = stop.clone();
        on_cleanup(move || stop.store(true, Ordering::Release));
        std::thread::spawn(move || {
            let Ok(mut watch) = crate::watch::Watch::folders(&["/dev/disk/by-id"]) else {
                return;
            };
            loop {
                updates.send(scan().is_ok_and(|list| !list.is_empty()));
                loop {
                    if worker.load(Ordering::Acquire) {
                        return;
                    }
                    match watch.wait(Some(Duration::from_secs(2))) {
                        Ok(true) => break,
                        Ok(false) => continue,
                        Err(_) => return,
                    }
                }
            }
        });
    });
}

fn settings() {
    super::close(Panel::Drives);
    crate::control_panel::open_page("notifications");
}

pub(super) fn icon(output: &str) -> Div {
    let name = output.to_owned();
    let active = memo(move || is_open(&name, Panel::Drives));
    let present = memo(|| PRESENT.with(|p| p.get().is_some_and(|p| p.get())));
    let opener = output.to_owned();
    let cell = bar_cell(icon_width, 2.0, move || active.get())
        .dyn_style(move |s| {
            if active.get() || present.get() {
                s
            } else {
                s.hidden()
            }
        })
        .child(dyn_view(move || {
            let size = if crate::theme::bar_is_i3() {
                crate::theme::bar_theme().tray_icon_size
            } else {
                16.0
            };
            div()
                .relative()
                .flex_none()
                .child(desktop_icon("computer", size))
                .child(
                    div()
                        .absolute()
                        .right(0.0)
                        .bottom(0.0)
                        .size(6.0)
                        .rounded(3.0_f32)
                        .border(1.0_f32)
                        .border_color(rgba(0x152219aa))
                        .fill(|| indicator_fill(StatusTone::Good.ink()))
                        .dyn_style(move |s| if present.get() { s } else { s.hidden() })
                        .pointer_events_none(),
                )
        }))
        .on_click(move |_| toggle(&opener, Panel::Drives))
        .on_aux_click(|e| {
            if e.button == Some(PointerButton::Secondary) {
                settings();
            }
        })
        .child(panel_popup(output, Panel::Drives, Align::Center, panel));
    super::cell_tooltip(cell, || "USB drives".to_owned())
}

fn panel() -> Div {
    let data = signal(Vec::<Row>::new());
    let message = signal((String::new(), StatusTone::Neutral));
    let busy = signal(false);
    let owner = Owner::current();
    let run = move |action: Option<Action>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        message.set(("Checking drives…".into(), StatusTone::Info));
        crate::background::off_thread_in(
            owner,
            move || {
                let result = action.as_ref().map(perform).transpose();
                (result, scan())
            },
            move |(result, list)| {
                let status = match result {
                    Ok(s) => (s.unwrap_or_default(), StatusTone::Good),
                    Err(e) => (e, StatusTone::Bad),
                };
                match list {
                    Ok(list) => {
                        data.set(list);
                        message.set(status);
                    }
                    Err(e) => {
                        data.set(vec![]);
                        message.set((e, StatusTone::Bad));
                    }
                }
                busy.set(false);
            },
        );
    };
    run(None);
    tray_frame()
        .w(356.0)
        .child(
            div()
                .flex()
                .flex_col()
                .p(12.0_f32)
                .gap(10.0_f32)
                .child(section_title("USB drives"))
                .child(body_text(
                    move || message.with(|(label, _)| label.clone()),
                    move || message.with(|(_, tone)| tone.panel_ink()),
                ))
                .child(dyn_view(move || {
                    let mut list = div().flex().flex_col().gap(10.0_f32);
                    if busy.get() {
                        return list;
                    }
                    for item in data.get() {
                        let tone = item.tone;
                        let mut row = div().flex().flex_row().items_center().gap(8.0_f32).child(
                            div()
                                .flex_1()
                                .min_w(0.0)
                                .flex()
                                .flex_col()
                                .child(body_text(item.label, || scheme().text))
                                .child(body_text(item.info, move || tone.panel_ink())),
                        );
                        if let Some(action) = item.action {
                            let label = match action.verb {
                                "power-off" => "Eject",
                                "mount" => "Mount",
                                _ => "Unmount",
                            };
                            row = row.child(cp_button(label, move || run(Some(action.clone()))));
                        }
                        list = list.child(row);
                    }
                    div().child(themed_scroll(list).max_h(300.0))
                }))
                .child(panel_link("Refresh", false, move || run(None))),
        )
        .child(footer(
            32.0,
            true,
            panel_link("Notification area settings", false, settings),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unmounted_usb_disks_can_be_ejected() {
        let mut tree = serde_json::json!({"blockdevices":[{"type":"disk","tran":"usb","disk-seq":17,"path":"/dev/sdx",
            "children":[{"type":"part","path":"/dev/sdx1","fstype":"ext4","mountpoints":["/"]}]}]});
        assert!(rows(&tree).iter().all(|row| row.action.is_none()));
        tree["blockdevices"][0]["children"][0]["mountpoints"] = serde_json::json!([]);
        let action = rows(&tree)[0].action.clone().unwrap();
        assert_eq!(action.verb, "power-off");
        tree["blockdevices"][0]["disk-seq"] = 18.into();
        assert_ne!(rows(&tree)[0].action.as_ref(), Some(&action));
        tree["blockdevices"][0]["tran"] = "sata".into();
        assert!(rows(&tree).is_empty());
    }
}
