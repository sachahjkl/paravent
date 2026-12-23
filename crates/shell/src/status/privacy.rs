//! PipeWire publishes incremental graph updates. Keep only nodes and links.
use super::*;
use crate::ui::{cp_button, desktop_icon, section_title, themed_scroll};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::BufReader;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Capture {
    name: String,
    device: &'static str,
    links: Vec<(u64, u64)>,
}

#[derive(Default)]
struct Graph(BTreeMap<u64, Value>);

impl Graph {
    fn update(&mut self, items: Vec<Value>) {
        for mut item in items {
            let Some(id) = item["id"].as_u64() else {
                continue;
            };
            if item["info"].is_null() {
                self.0.remove(&id);
                continue;
            }
            if !matches!(
                item["type"].as_str(),
                Some("PipeWire:Interface:Node" | "PipeWire:Interface:Link")
            ) {
                continue;
            }
            let stored = self.0.entry(id).or_default();
            if let Some(fields) = item["info"].as_object_mut() {
                for (field, value) in fields {
                    if matches!(
                        field.as_str(),
                        "props" | "state" | "input-node-id" | "output-node-id"
                    ) {
                        stored[field] = value.take();
                    }
                }
            }
        }
    }

    fn captures(&self) -> Vec<Capture> {
        let mut streams = BTreeMap::new();
        for (&id, link) in &self.0 {
            if link["state"] != "active" {
                continue;
            }
            let (Some(from), Some(to), Some(serial)) = (
                link["output-node-id"].as_u64(),
                link["input-node-id"].as_u64(),
                link["props"]["object.serial"].as_u64(),
            ) else {
                continue;
            };
            let (Some(source), Some(client)) = (self.0.get(&from), self.0.get(&to)) else {
                continue;
            };
            let props = &client["props"];
            let origin = &source["props"];
            let device = match (
                origin["media.class"].as_str(),
                props["media.class"].as_str(),
            ) {
                (Some("Audio/Source" | "Audio/Source/Virtual"), Some("Stream/Input/Audio")) => {
                    "Microphone"
                }
                (Some("Video/Source"), Some("Stream/Input/Video"))
                    if origin["media.role"] != "Screen"
                        && origin["media.role"] != "Window"
                        && origin["media.role"] != "Monitor" =>
                {
                    "Camera"
                }
                _ => continue,
            };
            let stream = streams.entry((to, from)).or_insert_with(|| Capture {
                name: [
                    "application.name",
                    "application.process.binary",
                    "node.description",
                    "node.name",
                ]
                .iter()
                .find_map(|k| props[*k].as_str().filter(|s| !s.is_empty()))
                .unwrap_or("Unknown program")
                .to_owned(),
                device,
                links: Vec::new(),
            });
            stream.links.push((id, serial));
        }
        streams.into_values().collect()
    }
}

fn disconnect(capture: Capture) -> Result<(), String> {
    let out = Command::new("pw-dump")
        .arg("-N")
        .output()
        .map_err(|e| e.to_string())?;
    let mut graph = Graph::default();
    graph.update(serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?);
    if !graph.captures().contains(&capture) {
        return Err("The stream changed. Select it again.".into());
    }
    for (id, _) in capture.links {
        let out = Command::new("pw-link")
            .arg("-d")
            .arg(id.to_string())
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err("PipeWire could not disconnect this stream.".into());
        }
    }
    Ok(())
}

thread_local! {
    static STREAMS:Cell<Option<Signal<Vec<Capture>>>>=const {Cell::new(None)};
}

fn streams() -> Signal<Vec<Capture>> {
    STREAMS.with(|s| s.get().expect("privacy monitor"))
}

pub(super) fn install() {
    let active = signal(Vec::<Capture>::new());
    STREAMS.with(|s| s.set(Some(active)));
    let enabled = memo(|| crate::settings::settings().with(|s| s.privacy_panel));
    effect(move || {
        if !enabled.get() {
            active.set(Vec::new());
            close(Panel::Privacy);
            return;
        }
        let updates = ui_channel(move |list| active.set_if_changed(list));
        let (stop, wait) = mpsc::channel::<()>();
        on_cleanup(move || drop(stop));
        std::thread::spawn(move || {
            loop {
                let mut command = Command::new("pw-dump");
                let parent = std::process::id();
                // A quiet server can leave pw-dump waiting forever after the shell exits.
                // SAFETY: the child only calls libc and reads errno before exec.
                unsafe {
                    command.pre_exec(move || {
                        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                            return Err(std::io::Error::last_os_error());
                        }
                        if libc::getppid() as u32 != parent {
                            return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                        }
                        Ok(())
                    });
                }
                let Ok(mut child) = command
                    .args(["-N", "-m"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                else {
                    return;
                };
                let reader = BufReader::new(child.stdout.take().unwrap());
                let tx = updates.clone();
                let worker = std::thread::spawn(move || {
                    let mut graph = Graph::default();
                    let mut last = Vec::new();
                    for batch in
                        serde_json::Deserializer::from_reader(reader).into_iter::<Vec<Value>>()
                    {
                        let Ok(batch) = batch else { break };
                        graph.update(batch);
                        let list = graph.captures();
                        if list != last {
                            last = list.clone();
                            tx.send(list);
                        }
                    }
                });
                while !worker.is_finished() {
                    if !matches!(
                        wait.recv_timeout(Duration::from_secs(2)),
                        Err(RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
                let _ = worker.join();
                updates.send(Vec::new());
                if !matches!(
                    wait.recv_timeout(Duration::from_secs(3)),
                    Err(RecvTimeoutError::Timeout)
                ) {
                    return;
                }
            }
        });
    });
}

fn settings() {
    close(Panel::Privacy);
    crate::control_panel::open_page("notifications");
}

pub(super) fn icon(output: &str) -> Div {
    let name = output.to_owned();
    let active = memo(move || is_open(&name, Panel::Privacy));
    let capture_icon = memo(|| {
        streams().with(|items| {
            if items.is_empty() {
                None
            } else if items.iter().all(|c| c.device == "Camera") {
                Some("webcam")
            } else {
                Some("microphone")
            }
        })
    });
    let opener = output.to_owned();
    let cell = bar_cell(icon_width, 2.0, move || active.get())
        .dyn_style(move |s| {
            if active.get() || capture_icon.get().is_some() {
                s
            } else {
                s.hidden()
            }
        })
        .child(dyn_view(move || {
            let capture = capture_icon.get();
            let size = if crate::theme::bar_is_i3() {
                crate::theme::bar_theme().tray_icon_size
            } else {
                16.0
            };
            let icon = div()
                .relative()
                .flex_none()
                .child(desktop_icon(capture.unwrap_or("microphone"), size));
            if capture.is_some() {
                icon.child(
                    div()
                        .absolute()
                        .right(0.0)
                        .bottom(0.0)
                        .size(6.0)
                        .rounded(3.0_f32)
                        .border(1.0_f32)
                        .border_color(rgba(0x1d1525aa))
                        .fill(|| indicator_fill(StatusTone::Accent.ink()))
                        .pointer_events_none(),
                )
            } else {
                icon
            }
        }))
        .on_click(move |_| toggle(&opener, Panel::Privacy))
        .on_aux_click(|e| {
            if e.button == Some(PointerButton::Secondary) {
                settings();
            }
        })
        .child(panel_popup(output, Panel::Privacy, Align::Center, panel));
    super::cell_tooltip(cell, || {
        streams().with(|items| {
            items
                .iter()
                .map(|c| format!("{}: {}", c.device, c.name))
                .collect::<Vec<_>>()
                .join("\n")
        })
    })
}

fn panel() -> Div {
    let message = signal(String::new());
    let owner = Owner::current();
    tray_frame()
        .w(310.0)
        .child(
            div()
                .flex()
                .flex_col()
                .p(12.0_f32)
                .gap(8.0_f32)
                .child(section_title("Microphone and camera"))
                .child(dyn_view(move || {
                    let mut list = div().flex().flex_col().gap(8.0_f32);
                    for c in streams().get() {
                        list = list
                            .child(body_text(format!("{}: {}", c.device, c.name), || {
                                StatusTone::Accent.panel_ink()
                            }))
                            .child(cp_button("Disconnect", move || {
                                let capture = c.clone();
                                message.set(String::new());
                                crate::background::off_thread_in(
                                    owner,
                                    move || disconnect(capture),
                                    move |result| {
                                        if let Err(e) = result {
                                            message.set(e);
                                        }
                                    },
                                );
                            }));
                    }
                    div().child(themed_scroll(list).max_h(280.0))
                }))
                .child(body_text(
                    move || {
                        if !message.with(String::is_empty) {
                            message.get()
                        } else if streams().with(Vec::is_empty) {
                            "No active capture streams.".into()
                        } else {
                            "Programs can reconnect after you disconnect a stream.".into()
                        }
                    },
                    move || {
                        if message.with(String::is_empty) {
                            StatusTone::Neutral.panel_ink()
                        } else {
                            StatusTone::Bad.panel_ink()
                        }
                    },
                )),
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
    use serde_json::json;

    #[test]
    fn stereo_capture_follows_link_changes_and_excludes_speaker_monitors() {
        let mut graph = Graph::default();
        let node = |id: u64, class: &str| {
            json!({"id":id,"type":"PipeWire:Interface:Node",
            "info":{"props":{"media.class":class,"application.name":"Recorder"}}})
        };
        let link = |id: u64, from: u64| {
            json!({"id":id,"type":"PipeWire:Interface:Link",
            "info":{"state":"active","input-node-id":3,"output-node-id":from,"props":{"object.serial":id+10}}})
        };
        graph.update(vec![
            node(1, "Audio/Source"),
            node(2, "Audio/Sink"),
            node(3, "Stream/Input/Audio"),
            link(4, 1),
            link(5, 1),
            link(6, 2),
        ]);
        assert_eq!(
            graph.captures(),
            vec![Capture {
                name: "Recorder".into(),
                device: "Microphone",
                links: vec![(4, 14), (5, 15)]
            }]
        );
        graph.update(vec![
            json!({"id":4,"info":null}),
            json!({"id":5,"type":"PipeWire:Interface:Link","info":{"state":"paused"}}),
        ]);
        assert!(graph.captures().is_empty());
        graph.update(vec![
            json!({"id":5,"type":"PipeWire:Interface:Link","info":{"state":"active"}}),
        ]);
        assert_eq!(graph.captures()[0].links, vec![(5, 15)]);
    }
}
