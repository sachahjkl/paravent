use super::{note, note_text, sub_heading};
use crate::settings::appearance::{self, Look, Part};
use crate::theme::{corner, scheme};
use crate::ui::{cp_button, cp_combo, label_text, vertical_gradient};
use anti_webui::prelude::*;

const LOOKS: [Look; 3] = [Look::Aero, Look::Kernel, Look::I3];
const PARTS: [(Part, &str); 6] = [
    (Part::Frames, "Window frames"),
    (Part::Bar, "Taskbar"),
    (Part::Start, "Start menu"),
    (Part::Launcher, "Launcher"),
    (Part::Controls, "Shell controls"),
    (Part::Applications, "Applications"),
];

pub(super) fn looks() -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(8.0_f32)
        .self_stretch()
        .child(note("Selecting a preset resets the styles below."))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(6.0_f32)
                .self_stretch()
                .access(|a| a.role(Role::Group).label("Appearance preset"))
                .children(LOOKS.into_iter().map(preset_card)),
        )
        .child(sub_heading("Styles by element"))
        .child(note(
            "Automatic follows the preset. In Tiling, automatic frames and taskbar use i3.",
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(6.0_f32)
                .self_stretch()
                .children(
                    PARTS
                        .into_iter()
                        .map(|(part, label)| part_choice(part, label)),
                ),
        )
        .child(cp_button("Reset to automatic", appearance::reset_choices))
}

fn part_choice(part: Part, label: &'static str) -> Div {
    let labels = std::iter::once("Automatic".to_owned())
        .chain(LOOKS.into_iter().map(|look| look.label().to_owned()))
        .collect();
    let selected = Binding::new(
        move || {
            let choice = appearance::choice(part);
            LOOKS
                .into_iter()
                .position(|look| choice == Some(look))
                .map_or(0, |index| index + 1)
        },
        move |index: usize| {
            let look = index
                .checked_sub(1)
                .and_then(|index| LOOKS.get(index).copied());
            appearance::set_choice(part, look);
        },
    );
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(8.0_f32)
        .w(324.0)
        .child(label_text(label).w(116.0))
        .child(cp_combo(labels, selected).w(108.0).access(move |a| {
            let value = match appearance::choice(part) {
                Some(look) => look.label().to_owned(),
                None => format!("Automatic: {}", appearance::resolved(part).label()),
            };
            a.label(label).value_text(value)
        }))
        .child(
            note_text(move || {
                if appearance::choice(part).is_none() {
                    format!("Uses {}", appearance::resolved(part).label())
                } else {
                    String::new()
                }
            })
            .whitespace_nowrap(),
        )
}

fn preset_card(look: Look) -> Div {
    let preset = Binding::new(appearance::preset, appearance::set_preset);
    radio_with(preset, look, move |state| {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(4.0_f32)
            .w(108.0)
            .py(6.0_f32)
            .border(2.0_f32)
            .dyn_style(move |s| {
                let c = scheme();
                let (background, border) = if state.selected() {
                    (c.selection, c.selection_border)
                } else if state.hovered() {
                    (c.hover, c.field_border)
                } else {
                    (c.field, c.field_border)
                };
                let border = if state.focus_visible() {
                    c.field_focus
                } else {
                    border
                };
                s.rounded(corner(4.0)).bg(background).border_color(border)
            })
            .child(preview(look))
            .child(label_text(look.label()).select_none())
    })
}

fn preview(look: Look) -> Div {
    let desktop = div()
        .relative()
        .w(94.0)
        .h(58.0)
        .overflow_clip()
        .pointer_events_none();
    match look {
        Look::Aero => desktop
            .rounded(3.0_f32)
            .fill(|| vertical_gradient(&[(0.0, rgb(0x418ec4)), (1.0, rgb(0x18446e))]))
            .child(
                preview_window(47.0, 29.0, 0x9ac4df, 0xf0f6fb, 3.0)
                    .left(12.0)
                    .top(7.0),
            )
            .child(
                preview_window(46.0, 28.0, 0xc3e4f7, 0xffffff, 3.0)
                    .left(34.0)
                    .top(16.0),
            )
            .child(
                preview_bar(9.0, 0x20456a)
                    .child(div().size(7.0).rounded(3.5_f32).bg(rgb(0x78bcea)))
                    .child(div().w(14.0).h(5.0).rounded(1.0_f32).bg(rgb(0x608bb2))),
            ),
        Look::Kernel => desktop
            .bg(rgb(0x0d1521))
            .child(
                preview_window(54.0, 32.0, 0x59748d, 0x172433, 0.0)
                    .left(20.0)
                    .top(9.0),
            )
            .child(
                preview_bar(10.0, 0x233145)
                    .child(div().size(6.0).border(1.0_f32).border_color(rgb(0x8eabc5)))
                    .child(div().size(6.0).bg(rgb(0x53728b)))
                    .child(div().size(6.0).bg(rgb(0x41607a))),
            ),
        Look::I3 => desktop
            .bg(rgb(0x151719))
            .child(
                preview_window(42.0, 43.0, 0x4c7899, 0x242a31, 0.0)
                    .left(3.0)
                    .top(3.0),
            )
            .child(
                preview_window(43.0, 20.0, 0x444444, 0x242a31, 0.0)
                    .left(48.0)
                    .top(3.0),
            )
            .child(
                preview_window(43.0, 20.0, 0x444444, 0x242a31, 0.0)
                    .left(48.0)
                    .top(26.0),
            )
            .child(
                preview_bar(9.0, 0x222222)
                    .child(div().w(9.0).h(7.0).bg(rgb(0x285577)))
                    .child(div().w(9.0).h(7.0).bg(rgb(0x444444)))
                    .child(div().flex_1())
                    .child(div().w(13.0).h(2.0).bg(rgb(0x9ea5ab)))
                    .child(div().w(8.0).h(2.0).bg(rgb(0xc9d1da))),
            ),
    }
}

fn preview_window(width: f32, height: f32, frame: u32, client: u32, radius: f32) -> Div {
    div()
        .absolute()
        .w(width)
        .h(height)
        .rounded(radius)
        .bg(rgb(frame))
        .child(
            div()
                .absolute()
                .top(2.0)
                .left(3.0)
                .w(12.0)
                .h(2.0)
                .bg(rgb(0xffffff))
                .opacity(0.65_f32),
        )
        .child(
            div()
                .absolute()
                .top(6.0)
                .bottom(1.0)
                .left(1.0)
                .right(1.0)
                .bg(rgb(client)),
        )
}

fn preview_bar(height: f32, color: u32) -> Div {
    div()
        .absolute()
        .bottom(0.0)
        .left(0.0)
        .right(0.0)
        .h(height)
        .bg(rgb(color))
        .flex()
        .flex_row()
        .items_center()
        .px(3.0_f32)
        .gap(2.0_f32)
}
