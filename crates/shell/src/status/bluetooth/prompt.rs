//! One independent window for both local and incoming BlueZ requests.

use super::*;
use anti_webui::shell::{BluetoothPrompt, BluetoothRequest};

struct PromptWindow {
    handle: WindowHandle,
    current: Rc<RefCell<BluetoothRequest>>,
}

fn same_passkey(old: &BluetoothRequest, new: &BluetoothRequest) -> bool {
    old.device == new.device
        && matches!(
            (&old.prompt, &new.prompt),
            (BluetoothPrompt::DisplayPasskey(a, _), BluetoothPrompt::DisplayPasskey(b, _)) if a == b
        )
}

thread_local! {
    static WINDOW: RefCell<Option<PromptWindow>> = const { RefCell::new(None) };
}

pub(super) fn close() {
    let old = WINDOW.with(|slot| slot.borrow_mut().take());
    if let Some(window) = old {
        window.handle.close();
    }
}

pub(super) fn install() {
    bluetooth().install_agent();
    effect(|| {
        let Some(request) = bluetooth().request() else {
            return close();
        };
        if crate::lock::is_locked() {
            close();
            request.reject();
            return;
        }
        // BlueZ assigns each digit its own call. Keep the window and cancel the latest call.
        if WINDOW.with(|slot| {
            let slot = slot.borrow();
            let Some(window) = slot.as_ref() else {
                return false;
            };
            if !window.handle.is_open() || !same_passkey(&window.current.borrow(), &request) {
                return false;
            }
            *window.current.borrow_mut() = request.clone();
            true
        }) {
            return;
        }
        close();
        let current = Rc::new(RefCell::new(request.clone()));
        let latest = current.clone();
        let options = WindowOptions::new()
            .title("Bluetooth request")
            .size(460, 276)
            .min_size(420, 270)
            .top_level()
            .background(untrack(|| scheme().page));
        let handle = open_window(options, move || {
            let previous = latest.clone();
            on_cleanup(move || previous.borrow().reject());
            view(request.clone(), latest.clone())
        });
        WINDOW.with(|slot| *slot.borrow_mut() = Some(PromptWindow { handle, current }));
    });
}

fn message(prompt: &BluetoothPrompt) -> (&'static str, String) {
    use BluetoothPrompt::*;
    match prompt {
        Pin => (
            "Enter the device PIN.",
            "Use 1 to 16 printable ASCII characters without spaces.".into(),
        ),
        Passkey => (
            "Enter the passkey shown on the device.",
            "Use 1 to 6 digits.".into(),
        ),
        Confirm(code) => ("Do both devices show this passkey?", format!("{code:06}")),
        Authorize => (
            "Allow this device to pair?",
            "Only allow a device you recognize.".into(),
        ),
        Service(uuid) => ("Allow this device to use the service?", uuid.clone()),
        DisplayPin(code) => ("Enter this PIN on the other device:", code.clone()),
        DisplayPasskey(code, entered) => (
            "Enter this passkey on the other device:",
            format!("{code:06}   ·   {entered} digits entered"),
        ),
    }
}

fn view(request: BluetoothRequest, latest: Rc<RefCell<BluetoothRequest>>) -> Div {
    let path = request.device.clone();
    let (question, detail) = message(&request.prompt);
    let input = signal(String::new());
    let error = signal(false);
    let display = request.prompt.display_only();
    let code = display || matches!(request.prompt, BluetoothPrompt::Confirm(_));
    let entry = matches!(
        request.prompt,
        BluetoothPrompt::Pin | BluetoothPrompt::Passkey
    );
    let initial = request.clone();
    let detail = move || {
        if matches!(initial.prompt, BluetoothPrompt::DisplayPasskey(..)) {
            return bluetooth()
                .request()
                .filter(|r| same_passkey(&initial, r))
                .map(|r| message(&r.prompt).1)
                .unwrap_or_default();
        }
        detail.clone()
    };
    let mut body = div()
        .flex()
        .flex_col()
        .p(18.0_f32)
        .gap(10.0_f32)
        .h_full()
        .child(
            row()
                .child(img(|| asset("bluetooth.svg")).size(32.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(0.0)
                        .child(one_line(
                            body_text(
                                move || {
                                    bluetooth()
                                        .device(&path)
                                        .map_or_else(|| "Bluetooth device".into(), |d| d.name)
                                },
                                || scheme().text,
                            )
                            .font_weight(FontWeight::BOLD),
                        ))
                        .child(small_text(
                            {
                                let path = request.device.clone();
                                move || {
                                    bluetooth()
                                        .device(&path)
                                        .map_or_else(|| path.clone(), |d| d.address)
                                }
                            },
                            || scheme().text_muted,
                        )),
                ),
        )
        .child(divider())
        .child(body_text(question, || scheme().text))
        .child(body_text(detail, || scheme().text).dyn_style(move |s| {
            if code {
                s.text_size(21.0_f32).font_weight(FontWeight::BOLD)
            } else {
                s
            }
        }));
    if entry {
        body = body.child(field(input, "Code", true)).child(show(
            move || error.get(),
            || small_text("Check the code format.", || ERROR_RED),
        ));
    }
    let mut buttons = row().justify_end().child(cp_button(
        if display { "Cancel pairing" } else { "Reject" },
        move || latest.borrow().reject(),
    ));
    if !display {
        buttons = buttons.child(cp_button(
            if code { "Codes match" } else { "Allow" },
            move || {
                let answer = input.get_untracked();
                if crate::lock::is_locked() {
                    request.reject();
                } else if request.prompt.valid_answer(&answer) {
                    request.answer(answer);
                } else {
                    error.set(true);
                }
            },
        ));
    }
    body.child(div().flex_1()).child(buttons)
}
