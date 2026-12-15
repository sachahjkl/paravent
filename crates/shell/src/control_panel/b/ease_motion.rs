use super::super::common::{
    control_row, cp_field, field_border, flow_row, form_label, page_column,
};
use super::{PROFILE_LABEL, ProfileEditor};
use crate::settings::animations;
use crate::settings::motion::{Event, Preset, Profile, Transition};
use crate::theme::{corner, scheme};
use crate::ui::{cp_button, cp_combo, cp_link};
use anti_webui::prelude::*;
use std::time::{Duration, Instant};

const GRAPH_W: f32 = 144.0;
const GRAPH_H: f32 = 144.0;
const PLOT_X: f32 = 12.0;
const PLOT_Y: f32 = 92.0;
const TIME_UNIT: f32 = 120.0;
const VALUE_UNIT: f32 = 40.0;
const HANDLE: f32 = 12.0;

#[derive(Clone, Copy)]
struct Editor {
    profile: ProfileEditor,
    event: Signal<usize>,
}

impl Editor {
    fn event(self) -> Event {
        Event::ALL[self.event.get()]
    }

    fn transition(self) -> Transition {
        self.profile.profile().transition(self.event())
    }

    fn update(self, update: impl FnOnce(&mut Transition)) {
        let event = self.event();
        self.profile
            .update(|profile| profile.set_transition(event, update));
    }
}

pub(super) fn controls(profile: ProfileEditor) -> Div {
    let editor = Editor {
        profile,
        event: signal(0),
    };
    let revision = signal(0_u64);
    let outside = signal(0.0);
    let playing = signal(false);
    let preview_settings = memo(move || {
        let profile = editor.profile.profile();
        let event = editor.event();
        (
            editor.profile.tiling(),
            event,
            profile.transition(event),
            profile.effective_speed(animations()),
        )
    });
    effect(move || {
        let _ = preview_settings.get();
        revision.set(revision.get_untracked() + 1);
        playing.set(false);
        outside.set(0.0);
    });
    let play = move || {
        let profile = editor.profile.profile();
        let event = editor.event();
        let transition = profile.transition(event);
        let duration = transition.duration_at(profile.effective_speed(animations()));
        revision.update(|n| *n += 1);
        if duration == 0 {
            playing.set(false);
            outside.set(0.0);
            return;
        }
        let exits = event.exits();
        let from = if playing.get_untracked() {
            outside.get_untracked()
        } else if exits {
            0.0
        } else {
            1.0
        };
        playing.set(true);
        outside.set(from);
        Preview {
            transition,
            duration: Duration::from_millis(duration),
            start: Instant::now(),
            outside,
            from,
            to: if exits { 1.0 } else { 0.0 },
            revision,
            playback: revision.get_untracked(),
            playing,
        }
        .next();
    };
    page_column(10.0)
        .child(
            control_row(8.0)
                .child(form_label("Event", PROFILE_LABEL))
                .child(
                    cp_combo(
                        Event::ALL.map(|event| event.label().into()).to_vec(),
                        editor.event,
                    )
                    .w(156.0),
                ),
        )
        .child(flow_row().child(cp_button("Preview", play)).child(cp_link(
            "Reset profile",
            false,
            move || {
                let default = profile.default_preset();
                profile.update(|profile| *profile = Profile::new(default));
            },
        )))
        .child(sample(editor, outside))
        .child(show(
            move || profile.profile().preset == Preset::Custom,
            move || custom(editor),
        ))
}

fn custom(editor: Editor) -> Div {
    let duration = number(
        editor,
        "Duration (ms)",
        (0.0, 1000.0),
        |t| t.duration,
        |t, v| t.duration = v.round(),
    );
    let opacity = number(
        editor,
        "Opacity",
        (0.0, 1.0),
        |t| t.opacity,
        |t, v| t.opacity = v,
    );
    let scale = number(editor, "Scale", (0.1, 2.0), |t| t.scale, |t, v| t.scale = v);
    let x = number(
        editor,
        "Offset X",
        (-1.0, 1.0),
        |t| t.translate_x,
        |t, v| t.translate_x = v,
    );
    let y = number(
        editor,
        "Offset Y",
        (-1.0, 1.0),
        |t| t.translate_y,
        |t, v| t.translate_y = v,
    );
    let origin_x = number(
        editor,
        "Origin X",
        (0.0, 1.0),
        |t| t.origin_x,
        |t, v| t.origin_x = v,
    );
    let origin_y = number(
        editor,
        "Origin Y",
        (0.0, 1.0),
        |t| t.origin_y,
        |t, v| t.origin_y = v,
    );
    let point = |index, name, range| {
        number(
            editor,
            name,
            range,
            move |t| t.curve[index],
            move |t, v| t.curve[index] = v,
        )
    };
    page_column(12.0)
        .child(crate::control_panel::sub_heading("Custom transition"))
        .child(crate::control_panel::note(
            "Offsets and origins are fractions of the window size. Press Enter to apply a value.",
        ))
        .child(flow_row().child(duration).child(opacity).child(scale))
        .child(flow_row().child(x).child(y).child(origin_x).child(origin_y))
        .child(
            flow_row().items_start().child(curve_graph(editor)).child(
                page_column(8.0)
                    .w(160.0)
                    .child(form_label("Bézier handles", 100.0))
                    .child(
                        control_row(8.0)
                            .child(point(0, "X₁", (0.0, 1.0)))
                            .child(point(1, "Y₁", (-1.0, 2.0))),
                    )
                    .child(
                        control_row(8.0)
                            .child(point(2, "X₂", (0.0, 1.0)))
                            .child(point(3, "Y₂", (-1.0, 2.0))),
                    )
                    .child(cp_link("Reset event", false, move || {
                        let event = editor.event();
                        let preset = editor.profile.default_preset();
                        editor
                            .profile
                            .update(|profile| profile.reset_event(event, preset));
                    })),
            ),
        )
}

fn number(
    editor: Editor,
    label: &'static str,
    (min, max): (f32, f32),
    get: impl Fn(Transition) -> f32 + Copy + 'static,
    set: impl Fn(&mut Transition, f32) + 'static,
) -> Div {
    let shown = signal(String::new());
    let current = memo(move || {
        (
            editor.event(),
            editor.profile.tiling(),
            get(editor.transition()),
        )
    });
    let format = move |value| {
        if max > 2.0 {
            format!("{value:.0}")
        } else {
            format!("{value:.2}")
        }
    };
    effect(move || shown.set(format(current.get().2)));
    let input = text_input().value(shown).on_submit(move |text| {
        if let Ok(value) = text.trim().parse::<f32>()
            && value.is_finite()
        {
            let value = if max > 2.0 {
                value.round()
            } else {
                (value * 100.0).round() / 100.0
            };
            editor.update(|transition| set(transition, value.clamp(min, max)));
        }
        shown.set(format(get(editor.transition())));
    });
    div()
        .flex()
        .flex_col()
        .items_start()
        .flex_none()
        .min_w(72.0)
        .child(form_label(label, 0.0))
        .child(cp_field(input, 52.0, field_border))
}

fn graph_point(x: f32, y: f32) -> (f32, f32) {
    (PLOT_X + TIME_UNIT * x, PLOT_Y - VALUE_UNIT * y)
}

fn curve_graph(editor: Editor) -> Div {
    let path = move |guides| {
        let [x1, y1, x2, y2] = editor.transition().curve;
        let (x1, y1) = graph_point(x1, y1);
        let (x2, y2) = graph_point(x2, y2);
        let (x0, y0) = graph_point(0.0, 0.0);
        let (x3, y3) = graph_point(1.0, 1.0);
        if guides {
            format!("M{x0} {y0} L{x1} {y1} M{x3} {y3} L{x2} {y2}")
        } else {
            format!("M{x0} {y0} C{x1} {y1} {x2} {y2} {x3} {y3}")
        }
    };
    let (left, bottom) = graph_point(0.0, 0.0);
    let (right, top) = graph_point(1.0, 1.0);
    div()
        .relative()
        .flex_none()
        .w(GRAPH_W)
        .h(GRAPH_H)
        .dyn_style(|s| s.bg(scheme().field))
        .child(
            svg()
                .size_full()
                .view_box(0.0, 0.0, GRAPH_W, GRAPH_H)
                .child(
                    svg::group()
                        .fill_none()
                        .child(
                            svg::path(format!("M{left} {top} H{right} V{bottom} H{left} Z"))
                                .stroke(scheme().field_border)
                                .stroke_width(1.0_f32),
                        )
                        .child(
                            svg::path(move || path(true))
                                .stroke(scheme().text_muted)
                                .stroke_width(1.0_f32),
                        )
                        .child(
                            svg::path(move || path(false))
                                .stroke(scheme().field_focus)
                                .stroke_width(2.0_f32),
                        ),
                ),
        )
        .child(handle(editor, 0))
        .child(handle(editor, 2))
}

fn handle(editor: Editor, index: usize) -> Div {
    let start = signal([0.0; 2]);
    div()
        .absolute()
        .w(HANDLE)
        .h(HANDLE)
        .border(1.0_f32)
        .dyn_style(move |s| {
            let curve = editor.transition().curve;
            let (x, y) = graph_point(curve[index], curve[index + 1]);
            s.left(x - HANDLE / 2.0)
                .top(y - HANDLE / 2.0)
                .rounded(HANDLE / 2.0)
                .bg(scheme().field_focus)
                .border_color(scheme().text)
        })
        .grab_threshold(0.0)
        .on_grab(move |e| match e.phase {
            GrabPhase::Start => {
                let curve = editor.transition().curve;
                start.set([curve[index], curve[index + 1]]);
            }
            GrabPhase::Move => {
                let [x, y] = start.get_untracked();
                editor.update(|transition| {
                    transition.curve[index] = ((x + e.total.x / TIME_UNIT) * 100.0)
                        .round()
                        .clamp(0.0, 100.0)
                        / 100.0;
                    transition.curve[index + 1] = ((y - e.total.y / VALUE_UNIT) * 100.0)
                        .round()
                        .clamp(-100.0, 200.0)
                        / 100.0;
                });
            }
            GrabPhase::Cancel => {
                let [x, y] = start.get_untracked();
                editor.update(|transition| {
                    transition.curve[index] = x;
                    transition.curve[index + 1] = y;
                });
            }
            GrabPhase::End => {}
        })
}

struct Preview {
    transition: Transition,
    duration: Duration,
    start: Instant,
    outside: Signal<f32>,
    from: f32,
    to: f32,
    revision: Signal<u64>,
    playback: u64,
    playing: Signal<bool>,
}

impl Preview {
    fn next(self) {
        request_frame(move |now| {
            if !self.revision.is_alive() || self.revision.get_untracked() != self.playback {
                return;
            }
            let time = now.saturating_duration_since(self.start).as_secs_f32()
                / self.duration.as_secs_f32();
            let progress = self.transition.progress(time);
            self.outside
                .set(self.from + (self.to - self.from) * progress);
            if time < 1.0 {
                self.next();
            } else {
                self.playing.set(false);
            }
        });
    }
}

fn sample(editor: Editor, outside: Signal<f32>) -> Div {
    const WIDTH: f32 = 126.0;
    const HEIGHT: f32 = 62.0;
    let width = signal(0.0_f32);
    div()
        .relative()
        .w_full()
        .h(104.0)
        .overflow_clip()
        .on_resized(move |w, _| width.set(w))
        .dyn_style(|s| s.bg(scheme().field).rounded(corner(4.0)))
        .child(
            div()
                .absolute()
                .border(1.0_f32)
                .overflow_clip()
                .dyn_style(move |s| {
                    let transition = editor.transition();
                    let outside = outside.get();
                    let delta = (transition.scale - 1.0) * outside;
                    s.left(
                        (width.get() - WIDTH) / 2.0 + WIDTH * outside * transition.translate_x
                            - WIDTH * delta * transition.origin_x,
                    )
                    .top(
                        20.0 + HEIGHT * outside * transition.translate_y
                            - HEIGHT * delta * transition.origin_y,
                    )
                    .w(WIDTH * (1.0 + delta).max(0.05))
                    .h(HEIGHT * (1.0 + delta).max(0.05))
                    .opacity((1.0 + (transition.opacity - 1.0) * outside).clamp(0.0, 1.0))
                    .border_color(scheme().field_focus)
                    .bg(scheme().field)
                    .rounded(corner(4.0))
                })
                .child(
                    div()
                        .w_full()
                        .h(16.0)
                        .dyn_style(|s| s.bg(scheme().field_focus)),
                )
                .child(
                    div()
                        .w(80.0)
                        .h(3.0)
                        .m(8.0)
                        .dyn_style(|s| s.bg(scheme().field_border)),
                )
                .child(
                    div()
                        .w(56.0)
                        .h(3.0)
                        .m(8.0)
                        .dyn_style(|s| s.bg(scheme().field_border)),
                ),
        )
}
