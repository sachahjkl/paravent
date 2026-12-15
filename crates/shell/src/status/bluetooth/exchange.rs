use super::obex::Event;
use super::*;
use crate::settings::{change, settings as preferences};
use crate::ui::cp_check;
use std::path::Path;

fn enabled() -> bool {
    preferences().with(|s| s.bluetooth_files)
}
fn available() -> bool {
    enabled() && !crate::dialogs::desktop_covered() && !crate::lock::is_locked()
}

pub(super) fn controls() -> Div {
    let check = cp_check(
        "Send and receive Bluetooth files",
        Binding::new(enabled, |on| change(|s| s.bluetooth_files = on)),
    );
    div()
        .flex()
        .flex_col()
        .gap(6.0_f32)
        .child(
            row()
                .child(img(|| asset("bluetooth.svg")).size(24.0))
                .child(check),
        )
        .child(show(enabled, || {
            div()
                .flex()
                .flex_col()
                .gap(4.0_f32)
                .child(crate::control_panel::note(
                    "Right-click a desktop file and choose Send to → Bluetooth.",
                ))
                .child(small_text(
                    || state().receiver.get(),
                    || scheme().text_muted,
                ))
        }))
}

fn options(title: &str) -> WindowOptions {
    WindowOptions::new()
        .title(title.to_string())
        .size(475, 255)
        .min_size(430, 230)
        .top_level()
        .background(untrack(|| scheme().page))
}

fn dialog(title: &'static str, name: String, detail: String, buttons: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .p(18.0_f32)
        .gap(10.0_f32)
        .h_full()
        .child(
            row()
                .child(img(|| asset("bluetooth.svg")).size(32.0))
                .child(section_title(title)),
        )
        .child(divider())
        .child(body_text(name, || scheme().text).font_weight(FontWeight::BOLD))
        .child(body_text(detail, || scheme().text))
        .child(div().flex_1())
        .child(buttons)
}

pub(super) fn install() {
    let config = memo(|| {
        (
            enabled() && !crate::dialogs::desktop_covered(),
            crate::apps::user_dir("DOWNLOAD", "Downloads"),
        )
    });
    effect(move || {
        let (active, folder) = config.get();
        if !active {
            return;
        }
        let status = state().receiver;
        status.set("Starting Bluetooth file service…".into());
        let window = Rc::new(RefCell::new(None::<WindowHandle>));
        let current = window.clone();
        let (stop, rx) = async_channel::bounded(1);
        let stopped = Rc::new(Cell::new(false));
        let closed = stopped.clone();
        let events = ui_channel(move |event: Result<Event, String>| {
            if stopped.get() || !untrack(available) {
                return;
            }
            if let Some(handle) = current.borrow_mut().take() {
                handle.close();
            }
            match event {
                Ok(Event::Ready) => status.set("Ready to receive files.".into()),
                Ok(Event::Close) => {}
                Err(error) => {
                    eprintln!("Bluetooth receiver: {error}");
                    status.set(
                        "File receiver unavailable. Turn file transfers off and on to retry."
                            .into(),
                    );
                }
                Ok(Event::Ask {
                    name,
                    peer,
                    size,
                    answer,
                }) => {
                    let bytes =
                        size.map_or_else(|| "Unknown size".into(), |n| format!("{n} bytes"));
                    let handle = open_window(options("Bluetooth file"), move || {
                        let reject = answer.clone();
                        on_cleanup(move || {
                            let _ = reject.try_send(false);
                        });
                        let accept = answer.clone();
                        dialog(
                            "Receive file?",
                            name.clone(),
                            format!(
                                "From {peer} · {bytes}\nSave in a new Bluetooth folder in Downloads."
                            ),
                            row()
                                .justify_end()
                                .child(cp_button("Reject", close_window))
                                .child(cp_button("Accept", move || {
                                    let _ = accept.try_send(untrack(available));
                                    close_window();
                                })),
                        )
                    });
                    *current.borrow_mut() = Some(handle);
                }
            }
        });
        on_cleanup(move || {
            closed.set(true);
            stop.close();
            if let Some(handle) = window.borrow_mut().take() {
                handle.close();
            }
        });
        std::thread::spawn(move || {
            let report = events.clone();
            if let Err(e) =
                futures_lite::future::block_on(obex::receive(folder.into(), rx, move |event| {
                    events.send(Ok(event));
                }))
            {
                report.send(Err(e.to_string()));
            }
        });
    });
}

pub(crate) fn send_file_menu(file: &str) -> Option<MenuLine> {
    if !untrack(available) {
        return None;
    }
    let mut items = Vec::new();
    if let Some(a) = adapter().filter(|a| a.powered) {
        for path in bluetooth().device_paths(a.path()) {
            let Some(d) = bluetooth().device(&path).filter(|d| d.paired) else {
                continue;
            };
            let file = file.to_owned();
            let source = a.address.clone();
            let label = format!("{} · {}", d.name, d.address);
            items.push(MenuLine::item(label.clone(), move || {
                confirm(
                    file.clone(),
                    source.clone(),
                    d.address.clone(),
                    label.clone(),
                )
            }));
        }
    }
    if items.is_empty() {
        items.push(MenuLine::item("Pair a device…", settings));
    }
    Some(MenuLine::submenu("Bluetooth", items).icon(asset("bluetooth.svg").to_string_lossy()))
}

fn confirm(file: String, source: String, peer: String, label: String) {
    if !untrack(available) {
        return;
    }
    open_window(options("Bluetooth file"), move || {
        let name = Path::new(&file)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let state = signal(String::new());
        let path = file.clone();
        let local = source.clone();
        let remote = peer.clone();
        let send = move || {
            if !untrack(available) || !state.get_untracked().is_empty() {
                return;
            }
            let (source, peer, file) = (local.clone(), remote.clone(), path.clone());
            state.set("Sending…".into());
            let job = crate::desktop::transfers::begin("Bluetooth", Path::new(&file));
            crate::desktop::files::work(
                move || futures_lite::future::block_on(obex::send(&source, &peer, &file)),
                move |result| {
                    job.finish_count(usize::from(result.is_ok()), 1);
                    if state.is_alive() {
                        state.set(result.map_or_else(
                            |e| format!("Cannot send: {e}"),
                            |()| "File sent.".into(),
                        ));
                    }
                },
            );
        };
        dialog(
            "Send file?",
            name,
            label.clone(),
            div()
                .flex()
                .flex_col()
                .gap(6.0_f32)
                .child(small_text(move || state.get(), || scheme().text))
                .child(
                    row()
                        .justify_end()
                        .child(cp_button("Close", close_window))
                        .child(cp_button("Send", send).dyn_style(visible(move || {
                            available() && state.with(String::is_empty)
                        }))),
                ),
        )
    });
}
