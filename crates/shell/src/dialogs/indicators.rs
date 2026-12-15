use super::*;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Reading {
    label: String,
    percent: Option<i64>,
}

type Display = Signal<Option<Reading>>;

pub(super) fn install(saver: Memo<bool>) -> Display {
    let current = signal(None);
    let enabled = memo(move || {
        settings().with(|s| s.indicators)
            && matches!(lock_state(), LockState::Unlocked | LockState::Refused)
            && !saver.get()
            && !crate::status::presenting()
    });
    effect(move || {
        if !enabled.get() {
            current.set(None);
            return;
        }
        let timer = RefCell::new(None::<Timeout>);
        let notify = ui_channel(move |item: Reading| {
            current.set(Some(item));
            let next = set_timeout(Duration::from_millis(1600), move || current.set(None));
            if let Some(old) = timer.borrow_mut().replace(next) {
                old.cancel();
            }
        });
        let (stop, wait) = mpsc::channel::<()>();
        on_cleanup(move || drop(stop));
        let hardware = notify.clone();
        std::thread::spawn(move || watch_hardware(wait, move |r| hardware.send(r)));
        for input in [false, true] {
            let previous = RefCell::new(None);
            let audio_change = notify.clone();
            effect(move || {
                let device = if input {
                    audio().default_source()
                } else {
                    audio().default_sink()
                };
                let Some(device) = device else {
                    previous.take();
                    return;
                };
                let percent = (device.volume * 100.0).round() as i64;
                let state = (device.id, device.muted, percent);
                let Some(old) = previous.replace(Some(state)) else {
                    return;
                };
                if old == state {
                    return;
                }
                let mut label = if input {
                    "Microphone".to_owned()
                } else if old.0 != state.0 {
                    device.description
                } else {
                    "Volume".to_owned()
                };
                if device.muted {
                    label.push_str(" · Muted");
                }
                audio_change.send(Reading {
                    label,
                    percent: (!device.muted).then_some(percent),
                });
            });
        }
    });
    current
}

fn read(path: &Path) -> Option<i64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn hardware_paths() -> Vec<(PathBuf, Option<i64>)> {
    let mut list = Vec::new();
    for device in std::fs::read_dir("/sys/class/backlight")
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = device.path();
        if let Some(max) = read(&path.join("max_brightness")).filter(|m| *m > 0) {
            list.push((path.join("brightness"), Some(max)));
        }
    }
    if let Some(led) = std::fs::read_dir("/sys/class/leds")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with("::capslock"))
        .map(|e| e.path().join("brightness"))
        .find(|path| read(path).is_some())
    {
        list.push((led, None));
    }
    list
}

fn watch_hardware(stop: mpsc::Receiver<()>, send: impl Fn(Reading)) {
    // Rediscover keyboards after hotplug without treating arrival as a key press.
    loop {
        let mut devices = hardware_paths()
            .into_iter()
            .map(|(p, max)| {
                let last = read(&p);
                (p, max, last)
            })
            .collect::<Vec<_>>();
        for _ in 0..40 {
            if !matches!(
                stop.recv_timeout(Duration::from_millis(250)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                return;
            }
            for (path, max, last) in &mut devices {
                let Some(value) = read(path) else { continue };
                if last.replace(value).is_none_or(|old| old == value) {
                    continue;
                }
                let label = match max {
                    Some(_) => "Brightness",
                    None if value == 0 => "Caps Lock off",
                    None => "Caps Lock on",
                };
                send(Reading {
                    label: label.into(),
                    percent: max.map(|m| (value * 100 + m / 2) / m),
                });
            }
        }
    }
}

pub(super) fn view(current: Display) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_end()
        .pb(90.0_f32)
        .child(dyn_view(move || {
            let Some(r) = current.get() else { return div() };
            let label = match r.percent {
                Some(p) => format!("{}   {p}%", r.label),
                None => r.label,
            };
            let mut card = div()
                .flex()
                .flex_col()
                .gap(10.0_f32)
                .p(16.0_f32)
                .min_w(240.0)
                .max_w(480.0)
                .rounded(9.0_f32)
                .bg(rgba(0x102c44ed))
                .text_color(Color::WHITE)
                .font_family(crate::ui::font())
                .text_size(16.0_f32)
                .child(label);
            if let Some(p) = r.percent {
                card = card.child(
                    div().w(208.0).h(5.0).bg(rgba(0xffffff40)).child(
                        div()
                            .h(5.0)
                            .w(208.0 * p.clamp(0, 100) as f32 / 100.0)
                            .bg(rgb(0x87d9ff)),
                    ),
                );
            }
            card
        }))
}
