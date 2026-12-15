//! The first pages of the Control Panel: light, dark and glass (with the theme), the desktop
//! background (with the slide show), the lock screen, the account picture, the taskbar and the
//! Start menu, and the icons of the notification area.

use super::picture_chooser::{built_in_wallpaper, picture_chooser, user_picture_source};
use super::{heading, note, sub_heading};
use crate::paths::asset;
use crate::settings::{
    Settings, TILING_GAP_DEFAULT, TILING_GAP_MAX, TilingColors, change, set_tiling, settings,
};
use crate::sun::{SunDay, choose_mode};
use crate::taskbar::{set_tray_visible, tray_items, tray_visible};
use crate::theme::{corner, field_radius, is_kernel, parse_hex, scheme, theme};
use crate::ui::{
    cp_button, cp_check, cp_combo, cp_link, cp_radio, font, label_text, shell_icon,
    vertical_gradient,
};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::{LocalTime, TrayItem};
use std::rc::Rc;

// ----- helpers ---------------------------------------------------------------------------------

fn option(
    icon: &'static str,
    label: &'static str,
    binding: Binding<bool>,
    help: &'static str,
) -> Div {
    div()
        .flex()
        .flex_row()
        .gap(12.0_f32)
        .child(crate::ui::desktop_icon(icon, 32.0))
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .flex()
                .flex_col()
                .gap(4.0_f32)
                .child(cp_check(label, binding))
                .child(note(help)),
        )
}

fn column_editor() -> Div {
    let count = memo(|| settings().with(|s| s.snap_columns as usize));
    div().child(dyn_view(move || {
        let n = count.get();
        if n == 0 {
            return div();
        }
        let weights = memo(|| settings().with(|s| s.column_weights));
        let fraction =
            move |i: usize| weights.with(|w| w[i] as f32 / w[..n].iter().sum::<u8>() as f32);
        let mut preview = row(2.0);
        let mut controls = page(5.0);
        for i in 0..n {
            preview = preview.child(div().h(42.0).dyn_style(move |s| {
                s.w(420.0 * fraction(i))
                    .bg(scheme().selection)
                    .border(1.0_f32)
                    .border_color(scheme().selection_border)
            }));
            controls = controls.child(
                row(10.0)
                    .child(note(format!("Zone {}", i + 1)).w(60.0))
                    .child(slider(
                        230.0,
                        move || (weights.get()[i] - 1) as f32 / 9.0,
                        move |f| {
                            change(|s| {
                                s.column_weights[i] = 1 + (9.0 * f.clamp(0.0, 1.0)).round() as u8
                            })
                        },
                    ))
                    .child(super::note_text(move || {
                        format!("{:.1}%", 100.0 * fraction(i))
                    })),
            );
        }
        page(8.0).child(preview).child(controls).child(
            row(10.0).child(cp_button("Equal widths", || {
                change(|s| s.column_weights = [5; 5])
            })),
        )
    }))
}

fn input_choice(key: &'static str, label: &str, options: &[&str]) -> Div {
    let len = options.len();
    let selected = Binding::new(
        move || {
            settings().with(|s| {
                s.input
                    .get(key)
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .filter(|n| *n < len)
                    .unwrap_or(0)
            })
        },
        move |index: usize| {
            change(|s| {
                if index == 0 {
                    s.input.remove(key);
                } else {
                    s.input.insert(key.into(), index.into());
                }
            })
        },
    );
    row(10.0)
        .child(note(label.to_owned()).w(212.0))
        .child(cp_combo(labels(options), selected).w(210.0))
}

fn repeat_control(
    key: &'static str,
    label: &str,
    unit: &'static str,
    default: u64,
    max: u64,
) -> Div {
    let value = memo(move || {
        settings().with(|s| {
            s.input
                .get(key)
                .and_then(|v| v.as_u64())
                .filter(|v| *v <= max)
                .unwrap_or(default)
        })
    });
    let current = move || untrack(|| value.get());
    let draft = signal(current().to_string());
    effect(move || draft.set_if_changed(value.get().to_string()));
    let set = move |v: u64| {
        draft.set_if_changed(v.to_string());
        if v != current() {
            change(|s| {
                s.input.insert(key.into(), v.into());
            });
        }
    };
    let commit = move || {
        let n = draft
            .with_untracked(|s| s.trim().parse::<u64>().ok())
            .filter(|n| *n <= max)
            .unwrap_or_else(current);
        set(n);
    };
    let (frame, input) = field(draft, 68.0);
    flow(10.0)
        .child(note(label.to_owned()).w(130.0))
        .child(slider(
            210.0,
            move || value.get() as f32 / max as f32,
            move |x| set((x * max as f32).round() as u64),
        ))
        .child(
            frame.child(
                input
                    .on_submit(move |_| commit())
                    .on_focus_change(move |focused| {
                        if !focused {
                            commit()
                        }
                    }),
            ),
        )
        .child(note(unit).w(55.0))
        .child(cp_link("Reset", false, move || set(default)))
}

pub fn input_page() -> Div {
    let speed = &[
        "System default",
        "Slower",
        "Slow",
        "Normal",
        "Fast",
        "Faster",
    ];
    let switch = &["System default", "On", "Off"];
    let section = |icon: &'static str, label: &'static str| {
        row(8.0)
            .child(crate::ui::desktop_icon(icon, 24.0))
            .child(sub_heading(label))
    };
    let (test, typing) = field(signal(String::new()), 360.0);
    page(10.0)
        .child(heading("Keyboard, Mouse and Touchpad"))
        .child(section("computer", "Keyboard"))
        .child(repeat_control(
            "repeatRate",
            "Key repeat rate",
            "keys/s",
            50,
            200,
        ))
        .child(repeat_control(
            "repeatDelay",
            "Repeat delay",
            "ms",
            200,
            2000,
        ))
        .child(
            flow(10.0)
                .child(note("Test repeat").w(130.0))
                .child(test.child(typing)),
        )
        .child(note(
            "Hold a key to test it. Set the rate to 0 to turn repeat off.",
        ))
        .child(section("display", "Mouse"))
        .child(input_choice("speed", "Pointer speed", speed))
        .child(input_choice(
            "profile",
            "Acceleration",
            &["System default", "Adaptive", "Flat"],
        ))
        .child(input_choice("left", "Swap mouse buttons", switch))
        .child(input_choice("scroll", "Natural scrolling", switch))
        .child(section("control-panel", "Touchpad"))
        .child(input_choice("padSpeed", "Pointer speed", speed))
        .child(input_choice("tap", "Tap to click", switch))
        .child(input_choice("padScroll", "Natural scrolling", switch))
        .child(input_choice("typing", "Disable while typing", switch))
        .child(section("run", "Keyboard shortcuts"))
        .child(input_choice(
            "terminal",
            "Terminal",
            &["Super+Return", "Ctrl+Alt+T", "Off"],
        ))
        .child(input_choice(
            "files",
            "File manager",
            &["Super+E", "Ctrl+Alt+E", "Off"],
        ))
        .child(input_choice(
            "browser",
            "Browser",
            &["Super+B", "Ctrl+Alt+B", "Off"],
        ))
        .child(input_choice(
            "run",
            "Run",
            &["Super+R", "Ctrl+Alt+R", "Off"],
        ))
        .child(input_choice(
            "tasks",
            "Task Manager",
            &["Ctrl+Shift+Escape", "Ctrl+Alt+Escape", "Off"],
        ))
        .child(row(10.0).child(cp_button("Restore defaults", || {
            change(|s| s.input.clear())
        })))
}

pub fn gadgets_page() -> Div {
    let mut list = page(14.0)
        .child(heading("Desktop Gadgets"))
        .child(note(
            "Drag a gadget to move it. Turn it off to stop updates.",
        ))
        .child(option(
            "computer",
            "CPU Meter",
            setting(|s| s.show_cpu_meter, |s, v| s.show_cpu_meter = v),
            "Processor and memory use.",
        ))
        .child(option(
            "calendar",
            "Clock",
            setting(|s| s.show_clock_gadget, |s, v| s.show_clock_gadget = v),
            "Local time on an analog dial.",
        ));
    for tile in crate::desktop::gadgets::TILES {
        list = list.child(option(
            tile.icon,
            tile.title,
            Binding::new(move || tile.enabled(), move |on| tile.set_enabled(on)),
            tile.help,
        ));
        if let Some(action) = tile.action {
            let value = signal(untrack(move || tile.value()));
            let error = signal(String::new());
            let apply = move || {
                if let Err(message) = tile.configure(value.get_untracked().trim()) {
                    error.set(message.into());
                } else {
                    error.set(String::new());
                }
            };
            let (frame, input) = field(value, 285.0);
            list = list
                .child(
                    row(8.0)
                        .ml(44.0)
                        .child(frame.child(input.on_submit(move |_| apply())))
                        .child(cp_button(action, apply)),
                )
                .child(show(
                    move || !error.with(String::is_empty),
                    move || super::note_text(move || error.get()),
                ));
        }
    }
    list
}

pub fn placement_page() -> Div {
    page(18.0)
        .child(heading("Window Placement"))
        .child(
            row(12.0)
                .child(note("Layout mode:"))
                .child(cp_combo(
                    labels(&["Desktop", "Tiling"]),
                    Binding::new(
                        || usize::from(crate::compositor::layout_mode()),
                        |index| set_tiling(index == 1),
                    ),
                )),
        )
        .child(show(
            || crate::compositor::active_workspace().is_some(),
            workspace_controls,
        ))
        .child(tiling_gaps())
        .child(option(
            "folder",
            "Restore a saved session at sign-in",
            setting(|s| s.restore_session, |s,v| s.restore_session=v),
            "Reopen installed programs in their saved positions and tab groups. Programs manage their own documents.",
        ))
        .child(crate::session::controls())
        .child(option(
            "pictures",
            "Pinned live preview",
            setting(|s| s.pinned_preview, |s, v| s.pinned_preview = v),
            "Right-click a taskbar thumbnail to keep a live preview in a corner. Click the preview to activate its window.",
        ))
        .child(show(
            || !settings().with(|s| s.tiling) && !crate::compositor::layout_mode(),
            || {
                option(
                    "computer",
                    "Ten virtual desktops",
                    setting(|s| s.virtual_desktops, |s, v| s.virtual_desktops = v),
                    "Super+W shows the desktop overview. Ctrl+Alt+Left or Right switches desktops. Add Shift to take the current window with you.",
                )
            },
        ))
        .child(option(
            "display",
            "Flip 3D",
            setting(|s| s.flip_3d, |s, v| s.flip_3d = v),
            "Hold Super and press Tab to browse windows. Release Super to switch. Press Esc to cancel.",
        ))
        .child(option(
            "display",
            "Allow Always on top and window opacity",
            setting(|s| s.window_effects, |s, v| s.window_effects = v),
            "Right-click a taskbar thumbnail to change one window. Turn this off to reset all windows.",
        ))
        .child(option(
            "display",
            "Snap to quarters at screen corners",
            setting(|s| s.snap_corners, |s, v| s.snap_corners = v),
            "Drag a window to a corner. Release it when the preview fits.",
        ))
        .child(
            row(12.0)
                .child(crate::ui::desktop_icon("control-panel", 32.0))
                .child(note("Columns along the bottom edge:"))
                .child(
                    cp_combo(
                        labels(&["Off", "Two", "Three", "Four", "Five"]),
                        choice(
                            vec![0, 2, 3, 4, 5],
                            |s| s.snap_columns,
                            |s, v| s.snap_columns = v,
                        ),
                    )
                    .w(100.0),
                ),
        )
        .child(column_editor())
        .child(option(
            "display",
            "Suggest windows for the other half of the screen",
            setting(|s| s.snap_suggestions, |s, v| s.snap_suggestions = v),
            "Snap a window to the left or right. Choose a thumbnail or press Escape to leave the space free.",
        ))
        .child(option(
            "computer",
            "Move windows between screens",
            setting(
                |s| s.move_between_screens,
                |s, v| s.move_between_screens = v,
            ),
            "Press Super+Shift+Left or Super+Shift+Right to move the active window.",
        ))
        .child(option(
            "run",
            "Shake a title bar to minimize other windows",
            setting(|s| s.shake_window, |s, v| s.shake_window = v),
            "Shake it again or press Super+Home to bring them back.",
        ))
        .child(tiling_palette())
}

fn workspace_controls() -> Div {
    let active = Binding::new(
        || crate::compositor::active_workspace().unwrap_or(crate::compositor::WORKSPACE_COUNT),
        crate::compositor::select_workspace,
    );
    page(8.0)
        .self_stretch()
        .child(sub_heading("Workspaces"))
        .child(flow(10.0).child(for_each(
            crate::compositor::occupied_workspaces,
            |index| *index,
            move |index| cp_radio(format!("Workspace {}", index + 1), active.clone(), index),
        )))
        .child(show(crate::status::empty_workspace_available, || {
            cp_button(
                "Open an empty workspace",
                crate::status::open_empty_workspace,
            )
        }))
}

fn tiling_gaps() -> Div {
    let set_both = |gap| {
        change(|s| {
            s.tiling_inner_gap = gap;
            s.tiling_outer_gap = gap;
        });
    };
    page(8.0)
        .self_stretch()
        .child(sub_heading("Tiling Gaps"))
        .child(tiling_gap_slider(
            "Between tiles",
            |s| s.tiling_inner_gap,
            |s, gap| s.tiling_inner_gap = gap,
        ))
        .child(tiling_gap_slider(
            "Around the work area",
            |s| s.tiling_outer_gap,
            |s, gap| s.tiling_outer_gap = gap,
        ))
        .child(
            flow(8.0)
                .child(cp_button("Remove gaps", move || set_both(0)))
                .child(cp_button("Restore default gaps", move || {
                    set_both(TILING_GAP_DEFAULT)
                })),
        )
}

fn tiling_gap_slider(
    label: &'static str,
    get: fn(&Settings) -> u32,
    set: fn(&mut Settings, u32),
) -> Div {
    let binding = Binding::new(
        move || settings().with(get) as f32,
        move |value: f32| change(|s| set(s, value.round() as u32)),
    );
    flow(8.0)
        .child(note(label).w(125.0))
        .child(stepped_slider(binding, 0.0, TILING_GAP_MAX as f32, 1.0).w(144.0))
        .child(super::note_text(move || format!("{} px", settings().with(get))).w(44.0))
}

fn tiling_palette() -> Div {
    const STATES: [&str; 4] = [
        "Focused",
        "Selected in an inactive group",
        "Inactive",
        "Urgent",
    ];
    const PARTS: [&str; 4] = [
        "Title background",
        "Title rules",
        "Title text",
        "Client frame",
    ];
    let palette = memo(|| settings().with(|s| s.tiling_colors.clone()));
    let drafts = [(); 4].map(|_| [(); 4].map(|_| signal(String::new())));
    let error = signal(String::new());
    let sync = move |colors: TilingColors| {
        let rows = [
            colors.focus,
            colors.selected,
            colors.inactive,
            colors.urgent,
        ];
        for (fields, values) in drafts.into_iter().zip(rows) {
            for (field, value) in fields.into_iter().zip(values) {
                field.set_if_changed(value);
            }
        }
        error.set_if_changed(String::new());
    };
    effect(move || sync(palette.get()));
    let apply = move || {
        let mut rows: [[String; 4]; 4] = Default::default();
        for (state, fields) in drafts.iter().enumerate() {
            for (part, field) in fields.iter().enumerate() {
                let Some(color) =
                    field.with_untracked(|value| TilingColors::parse_color(value.trim()))
                else {
                    error.set(format!(
                        "{} — {}: enter a color as #rrggbb.",
                        STATES[state], PARTS[part]
                    ));
                    return;
                };
                rows[state][part] = color;
            }
        }
        let [focus, selected, inactive, urgent] = rows;
        let colors = TilingColors {
            focus,
            selected,
            inactive,
            urgent,
        };
        sync(colors.clone());
        change(move |s| s.tiling_colors = colors);
    };

    let mut editor = page(10.0)
        .self_stretch()
        .child(sub_heading("Tiling Colors"));
    for (state, fields) in STATES.into_iter().zip(drafts) {
        let mut colors = flow(10.0);
        for (part, value) in PARTS.into_iter().zip(fields) {
            let (frame, input) = field(value, 106.0);
            colors = colors.child(
                page(4.0)
                    .child(
                        row(4.0)
                            .child(div().size(10.0).border(1.0_f32).dyn_style(move |s| {
                                let color = value.with(|v| {
                                    TilingColors::parse_color(v.trim()).and_then(|v| parse_hex(&v))
                                });
                                s.border_color(scheme().field_border)
                                    .bg(color.unwrap_or(Color::TRANSPARENT))
                            }))
                            .child(note(part)),
                    )
                    .child(
                        frame.child(
                            input
                                .access(move |a| a.label(format!("{state}: {part}")))
                                .on_submit(move |_| apply()),
                        ),
                    ),
            );
        }
        editor = editor.child(
            page(4.0)
                .self_stretch()
                .child(sub_heading(state))
                .child(colors),
        );
    }

    editor
        .child(show(
            move || !error.with(String::is_empty),
            move || super::note_text(move || error.get()),
        ))
        .child(
            flow(8.0)
                .child(cp_button("Apply colors", apply))
                .child(cp_button("Restore default colors", move || {
                    let colors = TilingColors::default();
                    sync(colors.clone());
                    change(move |s| s.tiling_colors = colors);
                })),
        )
}

pub fn files_page() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(18.0_f32)
        .child(heading("Files and Folders"))
        .child(option(
            "downloads",
            "Track desktop file transfers",
            setting(
                |s| s.transfers,
                |s, v| {
                    s.transfers = v;
                    if !v {
                        crate::desktop::transfers::clear();
                    }
                },
            ),
            "Keep a list of copies, moves, archives and downloads for this session.",
        ))
        .child(show(|| settings().with(|s| s.transfers), transfer_controls))
        .child(option(
            "pictures",
            "Preview desktop files with Space",
            setting(|s| s.quick_look, |s, v| s.quick_look = v),
            "Select a picture or text file. Press Space again or Escape to close the preview.",
        ))
        .child(option(
            "recycle-bin-full",
            "Open the desktop Recycle Bin in its own window",
            setting(|s| s.recycle_view, |s, v| s.recycle_view = v),
            "See the original location and deletion date. Turn this off to use your file manager.",
        ))
        .child(option(
            "documents",
            "Search files and folders from the Start menu",
            setting(|s| s.file_search, |s, v| s.file_search = v),
            "Search visible names in your home folder. The index stays in memory.",
        ))
}

fn transfer_controls() -> Div {
    use crate::desktop::transfers;
    let url = signal(String::new());
    let (frame, input) = field(url, 320.0);
    let start = move || {
        let address = url.get_untracked();
        if transfers::download(address.trim()) {
            url.set(String::new());
        }
    };
    page(8.0)
        .child(sub_heading("File transfers"))
        .child(
            row(8.0)
                .child(note("HTTPS URL:"))
                .child(frame.child(input.on_submit(move |_| start())))
                .child(cp_button("Download", start)),
        )
        .child(
            row(8.0)
                .child(cp_button("Open Downloads", || {
                    crate::apps::open_path(&crate::apps::user_dir("DOWNLOAD", "Downloads"))
                }))
                .child(cp_button("Clear finished", transfers::clear)),
        )
        .child(transfers::list())
}

/// A setting as a binding for a control: `get` reads it, `set` writes it.
fn setting<T: 'static>(get: fn(&Settings) -> T, set: fn(&mut Settings, T)) -> Binding<T> {
    Binding::new(
        move || settings().with(get),
        move |value| change(|s| set(s, value)),
    )
}

/// A setting that takes one of `values`, as the index of a combo box. A value that is not in
/// the list reads as the first.
fn choice<T: PartialEq + Clone + 'static>(
    values: Vec<T>,
    get: fn(&Settings) -> T,
    set: fn(&mut Settings, T),
) -> Binding<usize> {
    let values = Rc::new(values);
    let known = values.clone();
    Binding::new(
        move || {
            let now = settings().with(get);
            known.iter().position(|v| *v == now).unwrap_or(0)
        },
        move |index| {
            if let Some(value) = values.get(index).cloned() {
                change(|s| set(s, value));
            }
        },
    )
}

fn labels(list: &[&str]) -> Vec<String> {
    list.iter().map(|l| (*l).to_owned()).collect()
}

/// A page: its parts one under the other.
fn page(gap: f32) -> Div {
    div().flex().flex_col().items_start().gap(gap)
}

/// Controls side by side, centred on their middle line.
fn row(gap: f32) -> Div {
    div().flex().flex_row().items_center().gap(gap)
}

/// Controls side by side that wrap to the next line when the page is narrow.
fn flow(gap: f32) -> Div {
    row(gap).flex_wrap().self_stretch()
}

/// A note as wide as the page, which wraps.
fn wide_note(label: impl Into<String>) -> Div {
    note(label).self_stretch()
}

/// A plain text field bound to `value`: its border in the focus colour while it has the
/// keyboard.
pub(super) fn field(value: Signal<String>, width: f32) -> (Div, TextInput) {
    let focused = signal(false);
    let input = text_input()
        .value(value)
        .flex_1()
        .min_w(0.0)
        .on_focus_change(move |on| focused.set(on))
        .dyn_style(|s| {
            let c = scheme();
            s.font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text)
                .caret_color(c.text)
        });
    let frame = div()
        .flex_none()
        .w(width)
        .h(24.0)
        .flex()
        .flex_row()
        .items_center()
        .px(6.0_f32)
        .border(1.0_f32)
        .dyn_style(move |s| {
            let c = scheme();
            s.rounded(field_radius())
                .bg(c.field)
                .border_color(if focused.get() {
                    c.field_focus
                } else {
                    c.field_border
                })
        });
    (frame, input)
}

/// How far the pointer can be beside a slider's track and still move it.
const SLIDER_REACH: f32 = 6.0;
/// The height of a slider, and of its knob.
const SLIDER_HEIGHT: f32 = 24.0;
const KNOB: (f32, f32) = (10.0, 20.0);

/// A track `width` wide with a knob on it at `fraction` (0 to 1); pressing or dragging along it
/// calls `set` with the fraction under the pointer.
fn slider(width: f32, fraction: impl Fn() -> f32 + 'static, set: impl Fn(f32) + 'static) -> Div {
    let ui = Interaction::new();
    let held = signal(false);
    let lit = move || ui.hovered() || held.get();
    let track = div()
        .absolute()
        .left(SLIDER_REACH)
        .top((SLIDER_HEIGHT - 4.0) / 2.0)
        .w(width)
        .h(4.0)
        .border(1.0_f32)
        .dyn_style(|s| {
            let c = scheme();
            s.rounded(corner(2.0))
                .bg(c.field)
                .border_color(c.field_border)
        });
    let knob = div()
        .absolute()
        .top((SLIDER_HEIGHT - KNOB.1) / 2.0)
        .w(KNOB.0)
        .h(KNOB.1)
        .border(1.0_f32)
        .fill(move || {
            let c = scheme();
            let [top, bottom] = if ui.hovered() {
                [c.button_hot_top, c.button_hot_bottom]
            } else {
                [c.button_top, c.button_bottom]
            };
            vertical_gradient(&[(0.0, top), (1.0, bottom)])
        })
        .dyn_style(move |s| {
            let c = scheme();
            let at = fraction().clamp(0.0, 1.0) * width;
            s.left(SLIDER_REACH + at - KNOB.0 / 2.0)
                .rounded(corner(2.0))
                .border_color(if lit() { c.field_focus } else { c.field_border })
        });
    div()
        .relative()
        .flex_none()
        .w(width + 2.0 * SLIDER_REACH)
        .h(SLIDER_HEIGHT)
        .select_none()
        .interaction(ui)
        .grab_threshold(0.0)
        .on_grab(move |e| match e.phase {
            GrabPhase::Start | GrabPhase::Move => {
                held.set(true);
                let x = e.local.x / window_scale().as_f32() - SLIDER_REACH;
                set((x / width).clamp(0.0, 1.0));
            }
            GrabPhase::End | GrabPhase::Cancel => held.set(false),
        })
        .child(track)
        .child(knob)
}

// ----- light, dark and glass -------------------------------------------------------------------

/// The small window each light or dark choice shows: its outline, its caption's gradient, its
/// page and its lines of text, light then dark.
const PREVIEW_OUTLINE: Color = rgb(0x5d7489);
const PREVIEW_CAPTION: [Color; 2] = [rgb(0xa6c8e6), rgb(0x6f9cc4)];
const PREVIEW_PAGE: [Color; 2] = [rgb(0xffffff), rgb(0x1e262e)];
const PREVIEW_LINES: [Color; 2] = [rgb(0xc3d3e0), rgb(0x5d7489)];
/// A warning that the choice reaches no program.
const ERROR_TEXT: Color = rgb(0xc42b1c);
/// The taskbar's glass under each colour swatch, as the swatches of Windows 7 show it.
const SWATCH_GLASS: [Color; 2] = [rgb(0x7fa3c4), rgb(0x1d3550)];
/// How strongly a swatch shows its colour over the glass.
const SWATCH_TINT: f32 = 0.75;
const SWATCH_SIZE: f32 = 40.0;

/// The colours of the glass, by value ("" for the plain glass) and name.
const GLASS_COLOURS: &[(&str, &str)] = &[
    ("", "Plain glass"),
    ("#3b8fd6", "Sky"),
    ("#1f5aa8", "Twilight"),
    ("#1aa2a8", "Sea"),
    ("#4fa83d", "Leaf"),
    ("#9cc93a", "Lime"),
    ("#e8c22f", "Sun"),
    ("#e8892f", "Pumpkin"),
    ("#e0607e", "Blush"),
    ("#a64fb3", "Violet"),
    ("#b49bd9", "Lavender"),
    ("#a69b85", "Taupe"),
    ("#6b4a2f", "Chocolate"),
    ("#6b7b8c", "Slate"),
    ("#e6eef2", "Frost"),
];

/// The levels of blur behind the glass.
const BLUR_LEVELS: &[(i64, &str)] = &[
    (0, "Clear"),
    (1, "Light"),
    (2, "Medium"),
    (3, "Strong"),
    (4, "Frosted"),
];

/// The range of the colour's intensity.
const STRENGTH_LOW: f64 = 0.1;
const STRENGTH_HIGH: f64 = 0.9;

const DCONF_SCHEME_KEY: &str = "/org/gnome/desktop/interface/color-scheme";

thread_local! {
    static SCHEME_REACHABLE: std::cell::Cell<Option<Signal<bool>>> =
        const { std::cell::Cell::new(None) };
}

/// Whether dconf answers, so that programs see the light or dark choice. Asked once; true
/// until it has answered. Reading it tracks it.
fn system_scheme_available() -> bool {
    SCHEME_REACHABLE.with(|cell| {
        cell.get()
            .unwrap_or_else(|| {
                let (reachable, _) = untrack(|| {
                    create_root(|| {
                        let reachable = signal(true);
                        // `dconf` runs on a worker: the UI thread starts no process.
                        task(|| {
                            std::process::Command::new("dconf")
                                .args(["read", DCONF_SCHEME_KEY])
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .status()
                                .is_ok_and(|status| status.success())
                        })
                        .then(move |ok| reachable.set(ok));
                        reachable
                    })
                });
                cell.set(Some(reachable));
                reachable
            })
            .get()
    })
}

/// "Choose light or dark", the theme, the corners and the glass.
pub fn appearance_page() -> Div {
    let theme_choice = setting(|s| s.theme.clone(), |s, v| s.theme = v);
    let kernel_theme = theme_choice;
    let corners = setting(|s| s.square_corners, |s, v| s.square_corners = v);
    let square = corners;
    page(12.0)
        .child(heading("Choose light or dark"))
        .child(wide_note(
            "This is the system's own setting: programs that follow it (GTK, libadwaita, Qt, \
             Firefox, Chromium) change with it, and so do the menus of this desktop. The \
             taskbar and the window frames stay dark glass.",
        ))
        .child(
            flow(18.0)
                .child(scheme_choice("light", "Light"))
                .child(scheme_choice("dark", "Dark"))
                .child(scheme_choice("sun", "Automatic (sunrise and sunset)")),
        )
        .child(show(
            || settings().with(|s| s.color_scheme_mode == "sun"),
            || wide_note(sun_note()),
        ))
        .child(show(
            || !system_scheme_available(),
            || {
                wide_note(
                    "dconf could not be reached, so programs will not see this choice; only \
                     this desktop will, until it restarts. On NixOS: programs.dconf.enable = \
                     true (the Paravent module of nixconfig sets it).",
                )
                .dyn_style(|s| s.text_color(ERROR_TEXT))
            },
        ))
        .child(sub_heading("Theme"))
        .child(wide_note(
            "How the window frames and this desktop's own surfaces are drawn. Aero: pale \
             glass that blurs what is behind it. Kernel: a deep blue-black desk, frames with a steel-blue caption plate \
             and a dark outline.",
        ))
        .child(
            flow(16.0)
                .child(cp_radio("Aero", theme_choice, "aero".to_owned()))
                .child(cp_radio("Kernel", kernel_theme, "kernel".to_owned())),
        )
        .child(show(
            || !is_kernel(),
            move || {
                page(12.0)
                    .self_stretch()
                    .child(sub_heading("Corners"))
                    .child(wide_note(
                        "The shape of the windows, menus, buttons and fields. What is round by \
                         nature, as the Start button, stays round.",
                    ))
                    .child(
                        flow(16.0)
                            .child(cp_radio("Rounded", corners, false))
                            .child(cp_radio("Square", square, true)),
                    )
            },
        ))
        .child(sub_heading("Glass"))
        .child(wide_note(
            "How much the caption bars, the taskbar and the menus blur what is behind them. \
             More blur costs more of the graphics card.",
        ))
        .child(
            flow(16.0).children(BLUR_LEVELS.iter().map(|&(level, label)| {
                cp_radio(
                    label,
                    setting(|s| s.glass_blur, |s, v| s.glass_blur = v),
                    level,
                )
            })),
        )
        .child(wide_note(
            "The colour of the taskbar's and the Start menu's glass:",
        ))
        .child(
            flow(8.0).children(
                GLASS_COLOURS
                    .iter()
                    .map(|&(value, name)| swatch(value, name)),
            ),
        )
        .child(label_text(|| {
            let now = settings().with(|s| s.glass_color.clone());
            let name = GLASS_COLOURS
                .iter()
                .find(|(value, _)| *value == now)
                .map_or(now.clone(), |(_, name)| (*name).to_owned());
            format!("Colour: {name}")
        }))
        .child(show(
            || settings().with(|s| !s.glass_color.is_empty()),
            || {
                row(12.0).child(note("Colour intensity:")).child(slider(
                    220.0,
                    || {
                        let strength = settings().with(|s| s.glass_color_strength);
                        ((strength - STRENGTH_LOW) / (STRENGTH_HIGH - STRENGTH_LOW)) as f32
                    },
                    |fraction| {
                        let strength =
                            STRENGTH_LOW + fraction as f64 * (STRENGTH_HIGH - STRENGTH_LOW);
                        let strength = (strength * 100.0).round() / 100.0;
                        change(|s| s.glass_color_strength = strength);
                    },
                ))
            },
        ))
}

/// The note under the choices while the sun chooses: today's sunrise and sunset.
fn sun_note() -> String {
    let time = |unix| crate::status::short_time(&LocalTime::at(unix));
    if crate::sun::place() == crate::sun::Place::Looking {
        return "Looking for the place of your time zone\u{2026}".to_owned();
    }
    match crate::sun::today() {
        None => "The place of your time zone could not be found, so the scheme stays as it \
                 is. Set the time zone on the Date and Time page."
            .to_owned(),
        Some(SunDay::PolarDay) => "The sun does not set today: light all day.".to_owned(),
        Some(SunDay::PolarNight) => "The sun does not rise today: dark all day.".to_owned(),
        Some(SunDay::Times { rise, set }) => format!(
            "Today the sun rises at {} and sets at {}: dark from sunset to sunrise, light \
             in between. The place is your time zone's.",
            time(rise),
            time(set)
        ),
    }
}

/// A light, dark or automatic choice: a small window in that scheme (half and half for the
/// sun) over its radio button. A click anywhere on it chooses it.
fn scheme_choice(mode: &'static str, label: &'static str) -> Div {
    let ui = Interaction::new();
    let chosen = move || settings().with(|s| s.color_scheme_mode == mode);
    let sun = mode == "sun";
    let which = usize::from(mode != "light");
    let width = if sun { 240.0 } else { 200.0 };
    let lines = (0..4).map(move |i| {
        div()
            .flex_none()
            .w(120.0 - i as f32 * 18.0)
            .h(6.0)
            .bg(PREVIEW_LINES[which])
            .dyn_style(|s| s.rounded(corner(3.0)))
    });
    // The sun's choice: the right half of the page dark.
    let night = div()
        .absolute()
        .top(0.0)
        .bottom(0.0)
        .right(0.0)
        .w((width - 32.0) / 2.0)
        .bg(PREVIEW_PAGE[1])
        .dyn_style(move |s| if sun { s } else { s.hidden() });
    let window = div()
        .absolute()
        .left(16.0)
        .top(12.0)
        .w(width - 32.0)
        .h(96.0)
        .border(1.0_f32)
        .border_color(PREVIEW_OUTLINE)
        .bg(PREVIEW_PAGE[usize::from(mode == "dark")])
        .overflow_clip()
        .dyn_style(|s| s.rounded(corner(4.0)))
        .child(night)
        .child(
            div()
                .absolute()
                .left(0.0)
                .top(0.0)
                .right(0.0)
                .h(18.0)
                .fill(|| vertical_gradient(&[(0.0, PREVIEW_CAPTION[0]), (1.0, PREVIEW_CAPTION[1])]))
                .dyn_style(|s| s.rounded(corner(4.0))),
        )
        .child(
            div()
                .absolute()
                .left(10.0)
                .top(28.0)
                .flex()
                .flex_col()
                .gap(6.0_f32)
                .children(lines),
        );
    let radio = div()
        .absolute()
        .left(0.0)
        .right(0.0)
        .bottom(10.0)
        .flex()
        .justify_center()
        .child(
            cp_radio(
                label,
                Binding::new(
                    || settings().with(|s| s.color_scheme_mode.clone()),
                    |mode: String| choose_mode(&mode),
                ),
                mode.to_owned(),
            )
            // The box below chooses it too: once is enough.
            .on_click(|e| e.stop_propagation()),
        );
    div()
        .relative()
        .flex_none()
        .w(width)
        .h(150.0)
        .border(1.0_f32)
        .interaction(ui)
        .on_click(move |_| choose_mode(mode))
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.rounded(corner(4.0));
            if chosen() {
                s.bg(c.selection).border_color(c.selection_border)
            } else if ui.hovered() {
                s.bg(c.hover).border_color(c.selection_border)
            } else {
                s.bg(Color::TRANSPARENT).border_color(Color::TRANSPARENT)
            }
        })
        .child(window)
        .child(radio)
}

/// A colour of the glass: the colour over the taskbar's glass. A click chooses it.
fn swatch(value: &'static str, name: &'static str) -> Div {
    let ui = Interaction::new();
    let chosen = move || settings().with(|s| s.glass_color == value);
    let tint = div()
        .absolute()
        .inset(2.0)
        .opacity(SWATCH_TINT)
        .bg(parse_hex(value).unwrap_or(Color::TRANSPARENT))
        .dyn_style(|s| s.rounded(corner(2.0)));
    div()
        .relative()
        .flex_none()
        .size(SWATCH_SIZE)
        .interaction(ui)
        .access(move |a| a.role(Role::Radio).label(name).checked(chosen()))
        .on_click(move |_| change(|s| s.glass_color = value.to_owned()))
        .fill(|| vertical_gradient(&[(0.0, SWATCH_GLASS[0]), (1.0, SWATCH_GLASS[1])]))
        .dyn_style(move |s| {
            let c = scheme();
            let s = s.rounded(corner(4.0));
            if chosen() {
                s.border(2.0_f32).border_color(c.field_focus)
            } else {
                s.border(1.0_f32).border_color(if ui.hovered() {
                    c.selection_border
                } else {
                    c.field_border
                })
            }
        })
        .child(tint)
}

// ----- desktop background ----------------------------------------------------------------------

const POSITIONS: &[&str] = &["fill", "fit", "stretch", "tile", "center", "panorama"];
const POSITION_LABELS: &[&str] = &["Fill", "Fit", "Stretch", "Tile", "Center", "Panorama"];
const SLIDESHOW_MINUTES: &[i64] = &[1, 10, 30, 60, 360, 1440];
const SLIDESHOW_LABELS: &[&str] = &[
    "1 minute",
    "10 minutes",
    "30 minutes",
    "1 hour",
    "6 hours",
    "1 day",
];
/// The width of the slide show's folder field.
const FOLDER_FIELD_WIDTH: f32 = 320.0;
/// The height of each line of the slide show's settings.
const LINE_HEIGHT: f32 = 24.0;

/// "Choose your desktop background", how it fills the screen, and the slide show.
pub fn background_page() -> Div {
    page(12.0)
        .child(heading("Choose your desktop background"))
        .child(wide_note(
            "Click a picture to make it your desktop background.",
        ))
        .child(
            picture_chooser(
                || settings().with(|s| s.wallpaper.clone()),
                built_in_wallpaper,
                "Built-in picture",
                false,
                |path| change(|s| s.wallpaper = path),
            )
            .self_stretch(),
        )
        .child(
            row(12.0).child(note("Picture position:")).child(
                cp_combo(
                    labels(POSITION_LABELS),
                    choice(
                        POSITIONS
                            .iter()
                            .map(|p| (*p).to_owned())
                            .collect::<Vec<String>>(),
                        |s| s.wallpaper_position.clone(),
                        |s, v| s.wallpaper_position = v,
                    ),
                )
                .w(160.0),
            ),
        )
        .child(show(
            || settings().with(|s| s.wallpaper_position != "panorama"),
            screen_backgrounds,
        ))
        .child(sub_heading("Night light"))
        .child(
            row(10.0)
                .child(crate::ui::desktop_icon("display", 28.0))
                .child(
                    cp_combo(
                        labels(&["Off", "On", "Sunset to sunrise"]),
                        choice(
                            vec!["off".to_owned(), "on".to_owned(), "sun".to_owned()],
                            |s| s.night_light.clone(),
                            |s, v| s.night_light = v,
                        ),
                    )
                    .w(180.0),
                )
                .child(
                    cp_combo(
                        labels(&["Mild", "Warm", "Very warm"]),
                        choice(
                            vec![1, 2, 3],
                            |s| s.night_strength,
                            |s, v| s.night_strength = v,
                        ),
                    )
                    .w(135.0),
                ),
        )
        .child(show(
            || settings().with(|s| s.night_light == "sun") && crate::sun::location().is_none(),
            || note("No location is available for this time zone. Select On to use night light."),
        ))
        .child(sub_heading("Slide show"))
        .child(cp_check(
            "Change the picture on its own, from a folder",
            Binding::new(
                || settings().with(|s| !s.slideshow_folder.is_empty()),
                |on| {
                    let folder = if on {
                        crate::apps::user_dir("PICTURES", "Pictures")
                    } else {
                        String::new()
                    };
                    change(|s| s.slideshow_folder = folder);
                },
            ),
        ))
        .child(show(
            || settings().with(|s| !s.slideshow_folder.is_empty()),
            slideshow_settings,
        ))
}

fn screen_backgrounds() -> Div {
    use anti_webui::shell::prelude::outputs;
    page(8.0)
        .child(sub_heading("Individual displays"))
        .child(dyn_view(|| {
            let mut list = page(10.0);
            for output in outputs() {
                list = list.child(screen_background(output.name));
            }
            list
        }))
}

fn screen_background(name: String) -> Div {
    let screen = signal(name.clone());
    let config = memo(move || settings().with(|s| s.screen_backgrounds.get(&name).cloned()));
    let path = signal(String::new());
    let folder = signal(String::new());
    let minutes = signal(1_usize);
    effect(move || {
        let data = config.get().unwrap_or_default();
        path.set(data["picture"].as_str().unwrap_or_default().to_owned());
        folder.set(data["folder"].as_str().unwrap_or_default().to_owned());
        minutes.set(
            SLIDESHOW_MINUTES
                .iter()
                .position(|v| Some(*v) == data["minutes"].as_i64())
                .unwrap_or(1),
        );
    });
    let save = move || {
        let data = serde_json::json!({"picture":path.get_untracked().trim(),"folder":folder.get_untracked().trim(),"minutes":SLIDESHOW_MINUTES[minutes.get_untracked()]});
        change(|s| {
            s.screen_backgrounds.insert(screen.get_untracked(), data);
        });
    };
    let (a, picture) = field(path, FOLDER_FIELD_WIDTH);
    let (b, directory) = field(folder, FOLDER_FIELD_WIDTH);
    page(6.0)
        .child(
            row(10.0)
                .child(crate::ui::desktop_icon("display", 24.0))
                .child(cp_check(
                    move || format!("Customize {}", screen.get()),
                    Binding::new(
                        move || config.with(Option::is_some),
                        move |on| {
                            if on {
                                save()
                            } else {
                                change(|s| {
                                    s.screen_backgrounds.remove(&screen.get_untracked());
                                })
                            }
                        },
                    ),
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(6.0_f32)
                .dyn_style(move |s| {
                    if config.with(Option::is_some) {
                        s
                    } else {
                        s.hidden()
                    }
                })
                .child(
                    row(10.0)
                        .child(note("Picture:").w(70.0))
                        .child(a.child(picture.on_submit(move |_| save()))),
                )
                .child(
                    row(10.0)
                        .child(note("Folder:").w(70.0))
                        .child(b.child(directory.on_submit(move |_| save()))),
                )
                .child(
                    row(10.0)
                        .child(
                            cp_combo(
                                labels(SLIDESHOW_LABELS),
                                Binding::new(move || minutes.get(), move |i| minutes.set(i)),
                            )
                            .w(145.0),
                        )
                        .child(cp_button("Apply", save)),
                )
                .child(note(
                    "A folder starts a slide show. Clear it to keep one picture.",
                )),
        )
}

/// The folder, how often the picture changes, the order, and a button for the next picture:
/// labels on the left, controls on the right.
fn slideshow_settings() -> Div {
    let folder = signal(untrack(|| settings().with(|s| s.slideshow_folder.clone())));
    // The field follows the setting when it changes elsewhere.
    effect(move || {
        let now = settings().with(|s| s.slideshow_folder.clone());
        if untrack(|| folder.get()) != now {
            folder.set(now);
        }
    });
    let commit = move || {
        let typed = folder.get_untracked().trim().to_owned();
        if !typed.is_empty() && settings().with_untracked(|s| s.slideshow_folder != typed) {
            change(|s| s.slideshow_folder = typed);
        }
    };
    let (frame, input) = field(folder, FOLDER_FIELD_WIDTH);
    let input = input
        .on_submit(move |_| commit())
        .on_focus_change(move |on| {
            if !on {
                commit();
            }
        });
    let line = |content: Div| {
        div()
            .flex_none()
            .h(LINE_HEIGHT)
            .flex()
            .items_center()
            .child(content)
    };
    div()
        .flex()
        .flex_row()
        .gap(12.0_f32)
        .pl(24.0_f32)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(8.0_f32)
                .child(line(note("Folder:")))
                .child(line(note("Change every:"))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(8.0_f32)
                .child(line(frame.child(input)))
                .child(line(
                    cp_combo(
                        labels(SLIDESHOW_LABELS),
                        choice(
                            SLIDESHOW_MINUTES.to_vec(),
                            |s| s.slideshow_minutes,
                            |s, v| s.slideshow_minutes = v,
                        ),
                    )
                    .w(160.0),
                ))
                .child(cp_check(
                    "Shuffle",
                    setting(|s| s.slideshow_shuffle, |s, v| s.slideshow_shuffle = v),
                ))
                .child(cp_button("Next picture", crate::desktop::wallpaper::next)),
        )
}

// ----- lock screen -----------------------------------------------------------------------------

/// A small monitor that runs the chosen screen saver, with its options; it starts again when
/// either changes. With no saver, it shows a plain desktop.
fn saver_monitor() -> Div {
    let chosen =
        memo(|| settings().with(|s| (s.screensaver.clone(), crate::savers::Options::of(s))));
    let (width, height) = MONITOR_SCREEN;
    let screen = div()
        .relative()
        .w(width)
        .h(height)
        .overflow_clip()
        .fill(|| vertical_gradient(&[(0.0, MONITOR_DESKTOP[0]), (1.0, MONITOR_DESKTOP[1])]))
        .child(dyn_view(move || {
            let (id, _) = chosen.get();
            if id == "none" {
                div()
            } else {
                crate::savers::view(&id, width, height)
            }
        }));
    let bezel = div()
        .p(MONITOR_BEZEL)
        .border(1.0_f32)
        .border_color(MONITOR_FRAME[1])
        .rounded(6.0_f32)
        .fill(|| vertical_gradient(&[(0.0, MONITOR_FRAME[0]), (1.0, MONITOR_FRAME[1])]))
        .child(screen);
    let neck = div()
        .w(36.0)
        .h(10.0)
        .fill(|| vertical_gradient(&[(0.0, MONITOR_FRAME[1]), (1.0, MONITOR_FRAME[0])]));
    let foot = div()
        .w(96.0)
        .h(6.0)
        .rounded(3.0_f32)
        .fill(|| vertical_gradient(&[(0.0, MONITOR_FRAME[0]), (1.0, MONITOR_FRAME[1])]));
    div()
        .flex()
        .flex_col()
        .items_center()
        .access(|a| a.role(Role::Image).label("Screen saver preview"))
        .child(bezel)
        .child(neck)
        .child(foot)
}

/// Bubbles' choices of how many, and Starfield's speeds (1 to 4).
const BUBBLE_COUNTS: &[i64] = &[6, 12, 24, 36];
const BUBBLE_COUNT_LABELS: &[&str] = &["6", "12", "24", "36"];
const STAR_SPEEDS: &[i64] = &[1, 2, 3, 4];
const STAR_SPEED_LABELS: &[&str] = &["Slow", "Medium", "Fast", "Warp"];
/// The preview's screen, in logical pixels, and the frame around it.
const MONITOR_SCREEN: (f32, f32) = (216.0, 135.0);
const MONITOR_BEZEL: f32 = 8.0;
const MONITOR_FRAME: [Color; 2] = [rgb(0x3a434d), rgb(0x16191d)];
/// What the preview's screen shows under a saver that lets the desktop through.
const MONITOR_DESKTOP: [Color; 2] = [rgb(0x2f6fa8), rgb(0x0e2f52)];
const SAVER_MINUTES: &[i64] = &[1, 2, 5, 10, 15, 30];
const SAVER_MINUTE_LABELS: &[&str] = &[
    "1 minute",
    "2 minutes",
    "5 minutes",
    "10 minutes",
    "15 minutes",
    "30 minutes",
];
/// The delays before the lock, in minutes (0 for never).
const LOCK_AFTER: &[(i64, &str)] = &[
    (1, "1 minute"),
    (5, "5 minutes"),
    (10, "10 minutes"),
    (15, "15 minutes"),
    (30, "30 minutes"),
    (60, "1 hour"),
    (0, "Never"),
];

/// The lock screen's picture, the screen saver, and when the computer locks.
pub fn lock_page() -> Div {
    page(12.0)
        .child(heading("Lock screen"))
        .child(sub_heading("Picture"))
        .child(cp_check(
            "Use the desktop background",
            Binding::new(
                || settings().with(|s| s.lock_background.is_empty()),
                |on| {
                    change(|s| {
                        s.lock_background = if on {
                            String::new()
                        } else if s.wallpaper.is_empty() {
                            "builtin".to_owned()
                        } else {
                            s.wallpaper.clone()
                        };
                    })
                },
            ),
        ))
        .child(show(
            || settings().with(|s| !s.lock_background.is_empty()),
            || {
                picture_chooser(
                    || {
                        settings().with(|s| {
                            if s.lock_background == "builtin" {
                                String::new()
                            } else {
                                s.lock_background.clone()
                            }
                        })
                    },
                    built_in_wallpaper,
                    "Built-in picture",
                    false,
                    // "" means "the desktop's": keep a real choice instead.
                    |path| {
                        change(|s| {
                            s.lock_background = if path.is_empty() {
                                "builtin".to_owned()
                            } else {
                                path
                            }
                        })
                    },
                )
                .self_stretch()
            },
        ))
        .child(sub_heading("Screen saver"))
        .child(saver_monitor())
        .child(
            row(12.0)
                .child(
                    cp_combo(
                        crate::savers::KINDS
                            .iter()
                            .map(|k| k.label.to_owned())
                            .collect(),
                        choice(
                            crate::savers::KINDS
                                .iter()
                                .map(|k| k.id.to_owned())
                                .collect::<Vec<String>>(),
                            |s| s.screensaver.clone(),
                            |s, v| s.screensaver = v,
                        ),
                    )
                    .w(160.0),
                )
                .child(note("Wait:"))
                .child(
                    cp_combo(
                        labels(SAVER_MINUTE_LABELS),
                        choice(
                            SAVER_MINUTES.to_vec(),
                            |s| s.screensaver_minutes,
                            |s, v| s.screensaver_minutes = v,
                        ),
                    )
                    .w(120.0),
                )
                .child(show(
                    || settings().with(|s| s.screensaver != "none"),
                    || cp_button("Preview", crate::dialogs::preview_screen_saver),
                )),
        )
        .child(show(
            || settings().with(|s| s.screensaver == "photos"),
            || {
                let folder = signal(settings().with_untracked(|s| s.photo_folder.clone()));
                let (frame, input) = field(folder, FOLDER_FIELD_WIDTH);
                let commit =
                    move || change(|s| s.photo_folder = folder.get_untracked().trim().to_owned());
                row(10.0).child(note("Photo folder:")).child(
                    frame.child(
                        input
                            .on_submit(move |_| commit())
                            .on_focus_change(move |on| {
                                if !on {
                                    commit();
                                }
                            }),
                    ),
                )
            },
        ))
        .child(show(
            || settings().with(|s| s.screensaver == "bubbles"),
            || {
                row(12.0).child(note("Number of bubbles:")).child(
                    cp_combo(
                        labels(BUBBLE_COUNT_LABELS),
                        choice(
                            BUBBLE_COUNTS.to_vec(),
                            |s| s.screensaver_bubbles,
                            |s, v| s.screensaver_bubbles = v,
                        ),
                    )
                    .w(80.0),
                )
            },
        ))
        .child(show(
            || settings().with(|s| s.screensaver == "starfield"),
            || {
                row(12.0).child(note("Speed:")).child(
                    cp_combo(
                        labels(STAR_SPEED_LABELS),
                        choice(
                            STAR_SPEEDS.to_vec(),
                            |s| s.screensaver_star_speed,
                            |s, v| s.screensaver_star_speed = v,
                        ),
                    )
                    .w(120.0),
                )
            },
        ))
        .child(wide_note(
            "It runs while the computer is left alone, before the lock; the mouse or a key \
             ends it.",
        ))
        .child(sub_heading("Lock the computer"))
        .child(note(
            "After the mouse and the keyboard have been left alone for:",
        ))
        .child(
            flow(16.0).children(LOCK_AFTER.iter().map(|&(minutes, label)| {
                cp_radio(
                    label,
                    setting(|s| s.lock_after_minutes, |s, v| s.lock_after_minutes = v),
                    minutes,
                )
            })),
        )
        .child(cp_check(
            "Lock when the computer goes to sleep",
            setting(|s| s.lock_on_suspend, |s, v| s.lock_on_suspend = v),
        ))
        .child(
            row(10.0)
                .pt(8.0_f32)
                .child(cp_button("Lock now", crate::lock::lock))
                .child(note("Also Super+L, and loginctl lock-session.")),
        )
}

// ----- account picture -------------------------------------------------------------------------

/// The mat the account picture sits on.
const PICTURE_MAT: Color = rgb(0xffffff);
const PICTURE_SIZE: f32 = 96.0;

/// "Choose your account picture": the picture now, the user's name, and the pictures to pick
/// from.
pub fn account_page() -> Div {
    let picture = div()
        .flex_none()
        .size(PICTURE_SIZE)
        .p(4.0_f32)
        .border(1.0_f32)
        .bg(PICTURE_MAT)
        .overflow_clip()
        .dyn_style(|s| s.rounded(corner(6.0)).border_color(scheme().field_border))
        .child(
            img(user_picture_source)
                .w_full()
                .h_full()
                .object_fit(ObjectFit::Cover),
        );
    let about = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(6.0_f32)
        .child(
            div()
                .dyn_style(|s| {
                    s.font_family(font())
                        .text_size(theme().font_size + 4.0)
                        .text_color(scheme().text)
                })
                .child(text(crate::apps::user_name)),
        )
        .child(show(
            || settings().with(|s| !s.user_picture.is_empty()),
            || {
                cp_link("Go back to the default picture", false, || {
                    change(|s| s.user_picture = String::new())
                })
            },
        ));
    page(12.0)
        .child(heading("Choose your account picture"))
        .child(wide_note(
            "Shown in the Start menu and on the lock screen. With none chosen here, the \
             system's is used, as log-in screens read it: AccountsService's icon, ~/.face, \
             then ~/.face.icon.",
        ))
        .child(row(16.0).child(picture).child(about))
        .child(
            picture_chooser(
                || settings().with(|s| s.user_picture.clone()),
                || asset("user.svg"),
                "The default picture",
                true,
                |path| change(|s| s.user_picture = path),
            )
            .self_stretch(),
        )
}

// ----- taskbar and Start menu ------------------------------------------------------------------

/// The icons the desktop can show beside the Recycle Bin, by kind.
const SYSTEM_ICONS: &[(&str, &str)] = &[
    ("computer", "Computer"),
    ("userfiles", "User's Files"),
    ("controlpanel", "Control Panel"),
];
/// How many programs started last the launcher lists (0 for none).
const LAUNCHER_COUNTS: &[i64] = &[0, 10, 15, 20, 25, 30, 40, 50];

/// The taskbar, the window tabs, the desktop icons, the Start menu and the power button.
pub fn taskbar_page() -> Div {
    let check = |label: &'static str, get: fn(&Settings) -> bool, set: fn(&mut Settings, bool)| {
        cp_check(label, setting(get, set))
    };
    let power_choices = |get: fn() -> String, set: fn(&mut Settings, String)| {
        flow(16.0).children(
            crate::power::POWER_ACTIONS
                .iter()
                .filter(|action| action.id != "separator")
                .map(move |action| {
                    cp_radio(
                        action.label.to_string(),
                        Binding::new(get, move |id| change(|s| set(s, id))),
                        action.id.to_string(),
                    )
                }),
        )
    };
    page(10.0)
        .child(heading("Taskbar and Start menu"))
        .child(sub_heading("Taskbar"))
        .child(check(
            "Raise a window when I hold a file over its button",
            |s| s.raise_on_drag,
            |s, v| s.raise_on_drag = v,
        ))
        .child(check(
            "Show pinned folders on the taskbar",
            |s| s.folder_menu,
            |s, v| s.folder_menu = v,
        ))
        .child(show(
            || settings().with(|s| s.folder_menu),
            || {
                let path = signal(String::new());
                let error = signal(String::new());
                let (frame, input) = field(path, 290.0);
                let owner = Owner::current();
                let pin = move || {
                    let folder = path.get_untracked().trim().to_owned();
                    crate::background::off_thread_in(
                        owner,
                        move || {
                            let p = std::path::Path::new(&folder);
                            (p.is_absolute() && p.is_dir()).then_some(folder)
                        },
                        move |folder| {
                            if let Some(folder) = folder {
                                crate::taskbar::pin_folder(&folder, true);
                                path.set(String::new());
                                error.set(String::new());
                            } else {
                                error.set("Enter the full path of a folder.".into());
                            }
                        },
                    );
                };
                page(5.0)
                    .child(
                        row(8.0)
                            .child(crate::ui::desktop_icon("folder", 24.0))
                            .child(frame.child(input.on_submit(move |_| pin())))
                            .child(cp_button("Pin folder", pin)),
                    )
                    .child(show(
                        move || !error.with(String::is_empty),
                        move || super::note_text(move || error.get()),
                    ))
                    .child(dyn_view(|| {
                        let mut list = page(4.0);
                        for folder in settings().with(|s| s.pinned_folders.clone()) {
                            list = list.child(row(8.0).child(note(folder.clone()).w(300.0)).child(
                                cp_button("Unpin", move || {
                                    crate::taskbar::pin_folder(&folder, false)
                                }),
                            ));
                        }
                        list
                    }))
            },
        ))
        .child(check(
            "Combine the windows of a program into one button",
            |s| s.combine_windows,
            |s, v| s.combine_windows = v,
        ))
        .child(check(
            "Compact: show the icons alone, without labels",
            |s| s.taskbar_compact,
            |s, v| s.taskbar_compact = v,
        ))
        .child(check(
            "Auto-hide the taskbar",
            |s| s.taskbar_auto_hide,
            |s, v| s.taskbar_auto_hide = v,
        ))
        .child(
            row(10.0).child(note("Taskbar location on screen:")).child(
                cp_combo(
                    labels(&["Bottom", "Top"]),
                    choice(
                        vec!["bottom".to_owned(), "top".to_owned()],
                        |s| s.taskbar_side.clone(),
                        |s, v| s.taskbar_side = v,
                    ),
                )
                .w(100.0),
            ),
        )
        .child(check(
            "Preview the desktop when you point at Show desktop",
            |s| s.peek,
            |s, v| s.peek = v,
        ))
        .child(sub_heading("Window tabs"))
        .child(check(
            "Group any windows as tabs",
            |s| s.tabs_everywhere,
            |s, v| s.tabs_everywhere = v,
        ))
        .child(wide_note(
            "Drag a window onto the title bar of another to put both in one frame, as tabs. \
             Windows that draw their own title bar (as Firefox and GNOME programs do) never \
             become tabs: their title bar would sit under the tabs.",
        ))
        .child(check(
            "Open new terminal windows as tabs",
            |s| s.terminal_tabs,
            |s, v| s.terminal_tabs = v,
        ))
        .child(wide_note(
            "A new Ghostty or foot window opens as a tab of the one used last. With the \
             choice above off, their windows can still be dragged onto each other as tabs.",
        ))
        .child(sub_heading("Desktop icons"))
        .child(note("Show these on the desktop, beside the Recycle Bin:"))
        .children(SYSTEM_ICONS.iter().map(|&(kind, label)| {
            cp_check(
                label,
                Binding::new(
                    move || settings().with(|s| s.desktop_system_icons.iter().any(|k| k == kind)),
                    move |on| {
                        change(|s| {
                            s.desktop_system_icons =
                                Settings::with_member(&s.desktop_system_icons, kind, on)
                        })
                    },
                ),
            )
        }))
        .child(sub_heading("Start menu"))
        .child(check(
            "Use large icons",
            |s| s.start_menu_large_icons,
            |s, v| s.start_menu_large_icons = v,
        ))
        .child(check(
            "Show the programs used most",
            |s| s.show_frequent,
            |s, v| s.show_frequent = v,
        ))
        .child(
            row(10.0)
                .child(note(
                    "Programs started last in the launcher (Super+Shift+D):",
                ))
                .child(
                    cp_combo(
                        LAUNCHER_COUNTS
                            .iter()
                            .map(|&n| {
                                if n == 0 {
                                    "None".to_owned()
                                } else {
                                    n.to_string()
                                }
                            })
                            .collect(),
                        choice(
                            LAUNCHER_COUNTS.to_vec(),
                            |s| s.launcher_recent_count,
                            |s, v| s.launcher_recent_count = v,
                        ),
                    )
                    .w(80.0),
                ),
        )
        .child(note("The power button:"))
        .child(power_choices(
            || crate::power::power_button_action().to_string(),
            |s, v| s.power_button_action = v,
        ))
        .child(note("What the Shut Down dialog (Super+Shift+E) selects:"))
        .child(power_choices(
            || crate::power::shutdown_dialog_action().to_string(),
            |s, v| s.shutdown_dialog_action = v,
        ))
}

// ----- notification area icons -----------------------------------------------------------------

/// The size of an icon in the list, and the width of its name.
const TRAY_ICON_SIZE: f32 = 20.0;
const TRAY_NAME_WIDTH: f32 = 260.0;
/// How faint the list is while every icon shows anyway.
const OVERRIDDEN_OPACITY: f32 = 0.5;

/// "Select which icons appear on the taskbar": a line for each icon of the notification area.
pub fn notifications_page() -> Div {
    page(10.0)
        .child(heading("Select which icons appear on the taskbar"))
        .child(option("microphone", "Show microphone and camera activity",
            setting(|s|s.privacy_panel, |s,v|s.privacy_panel=v),
            "See which programs capture through PipeWire and disconnect a capture stream."))
        .child(option("display", "Show on-screen indicators",
            setting(|s|s.indicators, |s,v|s.indicators=v),
            "Show changes to volume, microphone, audio output, brightness and Caps Lock."))
        .child(row(12.0).child(crate::ui::desktop_icon("display",32.0))
            .child(div().flex().flex_col().flex_1().gap(4.0_f32)
                .child(crate::status::presentation_control())
                .child(note("Silence notifications and prevent sleep and the screen saver until you turn this off."))))
        .child(option(
            "network",
            "Show transfer rates in the network panel",
            setting(|s| s.network_rates, |s, v| s.network_rates = v),
            "Show download and upload speeds for physical network interfaces.",
        ))
        .child(option(
            "computer",
            "Show power options on the taskbar",
            setting(|s| s.power_panel, |s, v| s.power_panel = v),
            "Check battery charge, choose an available power profile or put the computer to sleep.",
        ))
        .child(option(
            "computer",
            "Show battery percentage on the taskbar",
            setting(|s| s.show_battery_percentage, |s, v| s.show_battery_percentage = v),
            "Hide the number to save space. The gauge stays visible.",
        ))
        .child(option(
            "computer",
            "Show USB drives when connected",
            setting(|s| s.usb_panel, |s, v| s.usb_panel = v),
            "Mount, unmount and safely remove USB storage.",
        ))
        .child(option(
            "music",
            "Show media controls in the volume panel",
            setting(|s| s.media_controls, |s, v| s.media_controls = v),
            "Choose a player and move through the current track.",
        ))
        .child(wide_note(
            "To see hidden icons, select the arrow next to the clock.",
        ))
        .child(cp_check(
            "Always show all icons on the taskbar",
            setting(|s| s.tray_show_all, |s, v| s.tray_show_all = v),
        ))
        .child(div().flex_none().h(4.0))
        .child(for_each(tray_items, TrayItem::key, tray_line))
        .child(show(
            || tray_items().is_empty(),
            || wide_note("No program has an icon in the notification area now."),
        ))
}

/// An icon of the notification area: its picture, its name, and whether it shows on the
/// taskbar.
fn tray_line(item: TrayItem) -> Div {
    let id = item.id.clone();
    let name = item
        .tooltip
        .as_ref()
        .map(|t| t.title.clone())
        .filter(|t| !t.is_empty())
        .or_else(|| Some(item.title.clone()).filter(|t| !t.is_empty()))
        .unwrap_or_else(|| item.id.clone());
    let icon = match item.icon.name.clone().filter(|n| !n.is_empty()) {
        Some(name) => shell_icon(name, TRAY_ICON_SIZE).into_view(),
        None => {
            let picture = item.icon.best((TRAY_ICON_SIZE * 2.0) as u32);
            bitmap_view(move || picture.clone())
                .flex_none()
                .size(TRAY_ICON_SIZE)
                .into_view()
        }
    };
    let shown = id.clone();
    row(12.0)
        .dyn_style(|s| {
            let all = settings().with(|s| s.tray_show_all);
            s.opacity(if all { OVERRIDDEN_OPACITY } else { 1.0 })
        })
        .child(icon)
        .child(
            div()
                .flex_none()
                .w(TRAY_NAME_WIDTH)
                .overflow_clip()
                .whitespace_nowrap()
                .child(label_text(name)),
        )
        .child(cp_check(
            "Show on the taskbar",
            Binding::new(
                move || tray_visible(&shown),
                move |on| set_tray_visible(&id, on),
            ),
        ))
}
