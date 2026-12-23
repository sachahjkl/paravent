use super::note_text;
use super::pages_a::{field, flow, group};
use crate::paths::asset;
use crate::settings::appearance::{self, Look, Part};
use crate::settings::{TilingColors, settings};
use crate::sun::choose_mode;
use crate::theme::{parse_hex, scheme};
use crate::theme_values::MODUS_ACCENT_DEFAULT;
use crate::ui::{
    cp_button, cp_combo, cp_link, glyph, label_text, section_title, vertical_gradient,
};
use anti_webui::prelude::*;

const LOOKS: [Look; 3] = [Look::Aero, Look::Modus, Look::I3];
const PARTS: [(Part, &str); 6] = [
    (Part::Frames, "Window frames"),
    (Part::Bar, "Taskbar"),
    (Part::Start, "Start menu"),
    (Part::Launcher, "Launcher"),
    (Part::Controls, "Shell controls"),
    (Part::Applications, "Applications"),
];

const ACCENTS: [(&str, &str, Color); 11] = [
    ("", "Default blue", MODUS_ACCENT_DEFAULT),
    ("#565ad6", "Indigo", rgb(0x565ad6)),
    ("#9354ce", "Violet", rgb(0x9354ce)),
    ("#ce4288", "Rose", rgb(0xce4288)),
    ("#d54849", "Crimson", rgb(0xd54849)),
    ("#e86e30", "Tangerine", rgb(0xe86e30)),
    ("#edaa25", "Amber", rgb(0xedaa25)),
    ("#68a639", "Leaf", rgb(0x68a639)),
    ("#1a9c77", "Jade", rgb(0x1a9c77)),
    ("#148eaf", "Lagoon", rgb(0x148eaf)),
    ("#667e98", "Slate", rgb(0x667e98)),
];

fn scheme_icon(path: &str) -> Svg {
    svg()
        .view_box(0.0, 0.0, 16.0, 16.0)
        .flex_none()
        .w(16.0)
        .h(16.0)
        .dyn_style(|s| s.text_color(scheme().text))
        .child(
            svg::path(path)
                .fill_none()
                .stroke(SvgPaint::CurrentColor)
                .stroke_width(1.5_f32)
                .line_cap(LineCap::Round)
                .line_join(LineJoin::Round),
        )
}

pub(super) fn scheme_switch() -> Div {
    let binding = Binding::new(
        || settings().with(|s| s.color_scheme_mode.clone()),
        |mode: String| choose_mode(&mode),
    );
    div()
        .flex()
        .flex_row()
        .flex_none()
        .p(2.0_f32)
        .access(|a| a.role(Role::Group).label("System color scheme"))
        .dyn_style(|s| s.bg(scheme().field))
        .children(
            [
                (
                    "light",
                    "Light",
                    "M11 8 A3 3 0 1 1 5 8 A3 3 0 1 1 11 8 Z \
                     M8 1.5 V3 M8 13 V14.5 M1.5 8 H3 M13 8 H14.5 \
                     M3.4 3.4 L4.5 4.5 M11.5 11.5 L12.6 12.6 \
                     M3.4 12.6 L4.5 11.5 M11.5 4.5 L12.6 3.4",
                ),
                (
                    "dark",
                    "Dark",
                    "M13.8 10.1 A6 6 0 1 1 6 2.2 A5.6 5.6 0 0 0 13.8 10.1 Z",
                ),
                (
                    "sun",
                    "Follow the sun",
                    "M1.5 12.5 H14.5 M4.5 12.5 A3.5 3.5 0 0 1 11.5 12.5 \
                     M8 3.5 V5.5 M2.3 7 L3.7 8.4 M12.3 8.4 L13.7 7",
                ),
            ]
            .into_iter()
            .map(|(mode, label, icon)| {
                radio_with(binding, mode.to_owned(), move |state| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_none()
                        .h(26.0)
                        .px(8.0_f32)
                        .gap(5.0_f32)
                        .border(1.0_f32)
                        .select_none()
                        .cursor(CursorIcon::Pointer)
                        .dyn_style(move |s| {
                            let c = scheme();
                            let background = if state.selected() {
                                c.selection
                            } else if state.hovered() {
                                c.hover
                            } else {
                                Color::TRANSPARENT
                            };
                            s.bg(background).border_color(if state.focus_visible() {
                                c.field_focus
                            } else {
                                Color::TRANSPARENT
                            })
                        })
                        .child(scheme_icon(icon))
                        .child(label_text(label).whitespace_nowrap().dyn_style(move |s| {
                            s.font_weight(if state.selected() {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                        }))
                })
            }),
        )
}

pub(super) fn presets() -> Div {
    group("Desktop preset")
        .gap(10.0_f32)
        .child(flow(14.0).children(LOOKS.into_iter().map(|look| {
            let selected = Binding::new(appearance::preset, appearance::set_preset);
            radio_with(selected, look, move |state| {
                div()
                    .flex_1()
                    .flex_basis(94.0)
                    .min_w(94.0)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(4.0_f32)
                    .select_none()
                    .cursor(CursorIcon::Pointer)
                    .access(move |a| a.label(look.label()).description("Resets component styles"))
                    .child(preview(look).dyn_style(move |s| {
                        let c = scheme();
                        let outline = if state.focus_visible() {
                            c.field_focus
                        } else if state.hovered() {
                            c.selection_border
                        } else {
                            Color::TRANSPARENT
                        };
                        s.outline(1.0_f32).outline_color(outline)
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .h(24.0)
                            .gap(6.0_f32)
                            .child(
                                div()
                                    .size(14.0)
                                    .flex_none()
                                    .rounded(7.0_f32)
                                    .border(1.0_f32)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .dyn_style(move |s| {
                                        let c = scheme();
                                        s.border_color(if state.selected() {
                                            c.field_focus
                                        } else {
                                            c.text_muted
                                        })
                                    })
                                    .child(div().size(8.0).rounded(4.0_f32).dyn_style(move |s| {
                                        if state.selected() {
                                            s.bg(scheme().field_focus)
                                        } else {
                                            s.hidden()
                                        }
                                    })),
                            )
                            .child(label_text(look.label())),
                    )
            })
        })))
}

fn section_header(title: &'static str, action: Div) -> Div {
    flow(8.0)
        .justify_between()
        .child(section_title(title))
        .child(action)
}

pub(super) fn component_styles() -> Div {
    div()
        .self_stretch()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .access(|a| a.role(Role::Group).label("Component styles"))
        .child(section_header(
            "Component styles",
            cp_link("Reset to automatic", false, appearance::reset_choices)
                .dyn_style(|s| s.text_color(scheme().text_muted)),
        ))
        .child(
            flow(8.0).column_gap(24.0_f32).children(
                PARTS
                    .into_iter()
                    .map(|(part, label)| part_choice(part, label)),
            ),
        )
        .child(note_text(|| {
            format!(
                "Automatic follows {}. In Tiling, it uses i3 for window frames and the taskbar.",
                appearance::preset().label()
            )
        }))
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
        .flex_1()
        .flex_basis(pct(45.0))
        .min_w(215.0)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(8.0_f32)
        .child(label_text(label).flex_none())
        .child(
            cp_combo(labels, selected)
                .w(121.0)
                .h(30.0)
                .flex_none()
                .dyn_style(|s| s.rounded(0.0_f32))
                .access(move |a| {
                    let value = match appearance::choice(part) {
                        Some(look) => look.label().to_owned(),
                        None => format!("Automatic: {}", appearance::resolved(part).label()),
                    };
                    a.label(label).value_text(value)
                }),
        )
}

pub(super) fn modus_accent() -> Div {
    let current = memo(|| settings().with(|s| s.modus_accent.clone()));
    let custom_value = memo(move || {
        current.with(|value| {
            if ACCENTS.iter().any(|(accent, _, _)| accent == value) {
                None
            } else {
                Some(value.clone())
            }
        })
    });
    let custom_color =
        memo(move || custom_value.with(|value| value.as_deref().and_then(parse_hex)));
    let initial = untrack(|| custom_value.get());
    let expanded = signal(initial.is_some());
    let draft = signal(initial.unwrap_or_default());
    let invalid = signal(false);
    effect(move || {
        let custom = custom_value.get();
        expanded.set_if_changed(custom.is_some());
        draft.set_if_changed(custom.unwrap_or_default());
        invalid.set_if_changed(false);
    });
    let selected = Binding::new(
        move || current.get(),
        move |value: String| {
            expanded.set(false);
            appearance::set_modus_accent(&value);
        },
    );
    let apply = move || {
        let value = draft.with_untracked(|value| TilingColors::parse_color(value.trim()));
        if let Some(color) = value {
            appearance::set_modus_accent(&color);
            draft.set_if_changed(color);
            invalid.set(false);
        } else {
            invalid.set(true);
        }
    };
    let custom = Interaction::new();
    div()
        .self_stretch()
        .flex()
        .flex_col()
        .gap(8.0_f32)
        .access(|a| a.role(Role::Group).label("Accent color"))
        .child(section_header(
            "Accent color",
            cp_link("Restore default", false, move || {
                selected.set(String::new())
            })
            .dyn_style(|s| s.text_color(scheme().text_muted)),
        ))
        .child(
            flow(10.0)
                .children(ACCENTS.into_iter().map(|(value, label, color)| {
                    radio_with(selected, value.to_owned(), move |state| {
                        accent_tile()
                            .fill(move || accent_fill(color))
                            .access(move |a| a.label(label))
                            .dyn_style(move |s| {
                                s.outline_color(accent_outline(
                                    state.focus_visible(),
                                    state.hovered(),
                                    state.selected(),
                                ))
                            })
                            .child(accent_tick(move || state.selected().then_some(color)))
                    })
                }))
                .child(
                    accent_tile()
                        .focusable()
                        .interaction(custom)
                        .access(move |a| {
                            a.role(Role::Button)
                                .label("Custom accent color")
                                .expanded(expanded.get())
                        })
                        .on_click(move |_| {
                            let open = !expanded.get_untracked();
                            if open {
                                draft.set(untrack(|| custom_value.get()).unwrap_or_default());
                                invalid.set(false);
                            }
                            expanded.set(open);
                        })
                        .fill(move || custom_color.get().map_or_else(spectrum, accent_fill))
                        .dyn_style(move |s| {
                            s.outline_color(accent_outline(
                                custom.focus_visible(),
                                custom.hovered(),
                                custom_color.get().is_some(),
                            ))
                        })
                        .child(dyn_view(move || match custom_color.get() {
                            Some(color) => accent_tick(move || Some(color)),
                            None => dropper(),
                        })),
                ),
        )
        .child(show(
            move || expanded.get(),
            move || {
                let (frame, input) = field(draft, 108.0);
                div()
                    .flex()
                    .flex_col()
                    .gap(4.0_f32)
                    .child(
                        flow(8.0)
                            .child(
                                frame.dyn_style(|s| s.rounded(0.0_f32)).child(
                                    input
                                        .placeholder("#rrggbb")
                                        .access(|a| a.label("Custom accent color (#rrggbb)"))
                                        .on_submit(move |_| apply()),
                                ),
                            )
                            .child(cp_button("Apply", apply).dyn_style(|s| s.rounded(0.0_f32))),
                    )
                    .child(show(
                        move || invalid.get(),
                        || super::note("Enter a color as #rrggbb."),
                    ))
            },
        ))
}

fn accent_fill(color: Color) -> ShaderPaint {
    vertical_gradient(&[
        (0.0, color.mix(Color::WHITE, 0.32)),
        (0.42, color),
        (0.62, color),
        (1.0, color.mix(Color::BLACK, 0.24)),
    ])
}

fn spectrum() -> ShaderPaint {
    #[derive(ShaderParams, Clone, Copy)]
    struct Spectrum {
        saturation: f32,
    }

    static SPECTRUM: Shader<Spectrum> = Shader::new(
        "accent_spectrum",
        r#"
fn paint(f: Frag) -> vec4<f32> {
    let p = f.px / max(vec2<f32>(aw_box.size), vec2<f32>(1.0)) - 0.5;
    let hue = atan2(p.y, p.x) / 6.2831853;
    let wheel = abs(fract(vec3<f32>(hue) + vec3<f32>(0.0, 0.666667, 0.333333)) * 6.0 - 3.0);
    let color = clamp(wheel - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
    let amount = smoothstep(0.0, 0.52, length(p)) * params.saturation;
    return vec4<f32>(mix(vec3<f32>(1.0), color, amount) * (0.95 - p.y * 0.14), 1.0);
}
"#,
    );
    SPECTRUM.params(Spectrum { saturation: 0.87 })
}

fn dropper() -> Svg {
    svg()
        .view_box(0.0, 0.0, 20.0, 20.0)
        .size(18.0)
        .child(
            svg::path("M3 17L4 13L11 6L14 9L7 16Z M9 5L15 11 M12 6L15 3Q17 1 19 4L15 8")
                .fill_none()
                .stroke(SvgPaint::CurrentColor)
                .stroke_width(1.8_f32)
                .line_join(LineJoin::Round)
                .line_cap(LineCap::Round),
        )
        .text_color(rgb(0x111e32))
}

fn accent_tile() -> Div {
    div()
        .flex_none()
        .w(34.0)
        .h(32.0)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .border(1.0_f32)
        .border_color(rgba(0xffffff50))
        .outline(1.0_f32)
        .outline_offset(2.0_f32)
        .cursor(CursorIcon::Pointer)
}

fn accent_outline(focused: bool, hovered: bool, selected: bool) -> Color {
    let c = scheme();
    if focused {
        c.field_focus
    } else if hovered || selected {
        c.text
    } else {
        Color::TRANSPARENT
    }
}

fn accent_tick(selected: impl Fn() -> Option<Color> + 'static) -> Svg {
    glyph::tick(16.0).dyn_style(move |s| {
        let Some(color) = selected() else {
            return s.hidden();
        };
        let brightness = 0.21 * color.r + 0.72 * color.g + 0.07 * color.b;
        s.text_color(if brightness > 0.6 {
            Color::BLACK
        } else {
            Color::WHITE
        })
    })
}

fn preview(look: Look) -> Div {
    let desktop = div()
        .relative()
        .self_stretch()
        .h(87.0)
        .overflow_clip()
        .pointer_events_none();
    match look {
        Look::Aero => desktop
            .bg(rgb(0x183951))
            .bg_image(asset("wallpaper-dark.svg"))
            .bg_size(BackgroundSize::Cover)
            .child(
                preview_window(55.0, 51.0, 0xabc4d3, 0xdce9f1, 4.0)
                    .left(pct(10.0))
                    .top(8.0),
            )
            .child(
                preview_window(61.0, 55.0, 0xb5d8ed, 0xf0f6fb, 4.0)
                    .left(pct(29.0))
                    .top(21.0),
            )
            .child(preview_bar(0x11283a)),
        Look::Modus => desktop
            .bg(rgb(0x0d1521))
            .bg_image(asset("modus/wallpaper.svg"))
            .bg_size(BackgroundSize::Cover)
            .child(
                preview_window(55.0, 51.0, 0x6a7987, 0x303a44, 0.0)
                    .left(pct(10.0))
                    .top(8.0),
            )
            .child(
                preview_window(61.0, 55.0, 0x3373a5, 0x1b2835, 0.0)
                    .left(pct(29.0))
                    .top(21.0),
            )
            .child(preview_bar(0x101f2d)),
        Look::I3 => desktop
            .bg(rgb(0x151719))
            .child(
                preview_window(49.0, 71.0, 0x6a7884, 0x1f252c, 0.0)
                    .left(pct(2.0))
                    .top(4.0),
            )
            .child(
                preview_window(43.0, 71.0, 0x3373a5, 0x192631, 0.0)
                    .left(pct(53.0))
                    .top(4.0),
            )
            .child(preview_bar(0x161b20)),
    }
}

fn preview_window(width: f32, height: f32, frame: u32, client: u32, radius: f32) -> Div {
    div()
        .absolute()
        .w(pct(width))
        .h(height)
        .rounded(radius)
        .bg(rgb(frame))
        .overflow_clip()
        .child(div().absolute().inset(0.0).h(10.0).fill(move || {
            let shine = if radius > 0.0 {
                rgba(0xffffff66)
            } else {
                Color::TRANSPARENT
            };
            vertical_gradient(&[(0.0, shine), (1.0, Color::TRANSPARENT)])
        }))
        .child(
            div()
                .absolute()
                .top(4.0)
                .right(6.0)
                .flex()
                .flex_row()
                .gap(2.0_f32)
                .children((0..3).map(|_| div().size(2.0).bg(rgba(0xffffffbb)))),
        )
        .child(
            div()
                .absolute()
                .top(10.0)
                .bottom(2.0)
                .left(2.0)
                .right(2.0)
                .bg(rgb(client))
                .child(
                    div()
                        .absolute()
                        .left(0.0)
                        .top(0.0)
                        .bottom(0.0)
                        .w(pct(20.0))
                        .bg(rgba(0x7895b44d)),
                )
                .child(
                    div()
                        .absolute()
                        .left(pct(28.0))
                        .top(7.0)
                        .w(pct(54.0))
                        .flex()
                        .flex_col()
                        .gap(4.0_f32)
                        .children([94.0, 81.0, 88.0].into_iter().map(move |width| {
                            div().w(pct(width)).h(2.0).bg(if radius > 0.0 {
                                rgb(0x7897ad)
                            } else {
                                rgb(0x849bab)
                            })
                        })),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(5.0)
                        .right(5.0)
                        .w(pct(22.0))
                        .h(5.0)
                        .bg(rgb(0x3373a5)),
                ),
        )
}

fn preview_bar(color: u32) -> Div {
    div()
        .absolute()
        .bottom(0.0)
        .left(0.0)
        .right(0.0)
        .h(8.0)
        .bg(rgb(color))
        .flex()
        .flex_row()
        .items_center()
        .px(4.0_f32)
        .gap(3.0_f32)
        .children(
            [5.0, 6.0, 5.0, 4.0, 2.0]
                .into_iter()
                .map(|width| div().w(width).h(4.0).bg(rgb(0x9abed4))),
        )
}
