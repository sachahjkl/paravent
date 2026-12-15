use crate::settings::{change, settings};
use crate::ui::{cp_button, cp_combo, desktop_icon};
use anti_webui::prelude::*;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

const SCHEMES: [&str; 3] = ["off", "chimes", "drops"];
const RATE: usize = 48000;

#[derive(Clone, Copy)]
pub(crate) enum Cue {
    Notification,
    Connect,
    Disconnect,
    Complete,
}

pub(crate) fn scheme_controls() -> Div {
    let scheme = Binding::new(
        || {
            settings().with(|s| {
                SCHEMES
                    .iter()
                    .position(|name| *name == s.sound_scheme)
                    .unwrap_or(0)
            })
        },
        |index: usize| change(|s| s.sound_scheme = SCHEMES[index].into()),
    );
    let event = signal(0_usize);
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(10.0_f32)
        .child(desktop_icon("speaker", 30.0))
        .child(cp_combo(vec!["Off".into(), "Chimes".into(), "Drops".into()], scheme).w(130.0))
        .child(show(
            || settings().with(|s| s.sound_scheme != "off"),
            move || {
                div()
                    .flex()
                    .flex_row()
                    .gap(8.0_f32)
                    .child(
                        cp_combo(
                            vec![
                                "Notification".into(),
                                "USB connected".into(),
                                "USB disconnected".into(),
                                "Paste complete".into(),
                            ],
                            Binding::new(move || event.get(), move |i| event.set(i)),
                        )
                        .w(180.0),
                    )
                    .child(cp_button("Preview", move || {
                        play(
                            [
                                Cue::Notification,
                                Cue::Connect,
                                Cue::Disconnect,
                                Cue::Complete,
                            ][event.get_untracked()],
                        )
                    }))
            },
        ))
}

pub(crate) fn cue(event: Cue) {
    if untrack(|| {
        crate::status::do_not_disturb()
            || crate::status::presenting()
            || crate::dialogs::desktop_covered()
    }) {
        return;
    }
    play(event);
}

fn play(event: Cue) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    let scheme = settings().with_untracked(|s| s.sound_scheme.clone());
    if !matches!(scheme.as_str(), "chimes" | "drops") || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        if let Ok(mut child) = Command::new("pw-play")
            .args([
                "--raw",
                "--format=s16",
                "--rate=48000",
                "--channels=1",
                "--media-role=Event",
                "-",
            ])
            .stdin(Stdio::piped())
            .spawn()
        {
            if let Some(mut pipe) = child.stdin.take() {
                let _ = pipe.write_all(&render(event, scheme == "drops"));
            }
            let _ = child.wait();
        }
        BUSY.store(false, Ordering::Release);
    });
}

fn render(event: Cue, drops: bool) -> Vec<u8> {
    let notes: &[f32] = match event {
        Cue::Notification => &[784.0],
        Cue::Connect => &[523.25, 783.99],
        Cue::Disconnect => &[783.99, 523.25],
        Cue::Complete => &[523.25, 659.26, 1046.5],
    };
    let mut samples = vec![0.0; RATE / 2 + (notes.len() - 1) * RATE / 10];
    for (i, hz) in notes.iter().enumerate() {
        for (n, sample) in samples[i * RATE / 10..]
            .iter_mut()
            .take(RATE / 2)
            .enumerate()
        {
            let t = n as f32 / RATE as f32;
            let phase = std::f32::consts::TAU * hz * t;
            let tone = if drops {
                (phase * (0.62 + 0.74 * t)).sin() * (-23.0 * t).exp()
            } else {
                (phase.sin() + 0.18 * (2.01 * phase).sin()) * (-11.0 * t).exp()
            };
            *sample += tone * (t * 250.0).min(1.0) * ((0.5 - t) * 100.0).min(1.0);
        }
    }
    samples
        .into_iter()
        .flat_map(|x| ((x * 4100.0) as i16).to_ne_bytes())
        .collect()
}
