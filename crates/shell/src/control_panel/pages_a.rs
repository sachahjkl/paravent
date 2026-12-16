//! The first pages of the Control Panel: appearance, the desktop
//! background (with the slide show), the lock screen, the account picture, the taskbar and the
//! Start menu, and the icons of the notification area.

use super::picture_chooser::{picture_chooser, user_picture_source};
use super::{heading, note, sub_heading};
use crate::desktop::wallpaper::built_in as built_in_wallpaper;
use crate::paths::asset;
use crate::settings::appearance::{Look, Part, resolved};
use crate::settings::{
    Settings, TILING_GAP_DEFAULT, TILING_GAP_MAX, TilingColors, change, set_tiling, settings,
};
use crate::sun::{SunDay, choose_mode};
use crate::taskbar::{set_tray_visible, tray_items, tray_visible};
use crate::theme::{corner, field_radius, parse_hex, scheme, theme};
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
    div()
        .child(dyn_view(move || {
            let n = count.get();
            if n == 0 {
                return div();
            }
            let weights = memo(|| settings().with(|s| s.column_weights));
            let fraction =
                move |i: usize| weights.with(|w| w[i] as f32 / w[..n].iter().sum::<u8>() as f32);
            let mut preview = row(2.0).self_stretch().max_w(440.0);
            let mut controls = page(6.0).self_stretch();
            for i in 0..n {
                preview = preview.child(div().h(24.0).dyn_style(move |s| {
                    s.flex_basis(0.0)
                        .flex_grow(fraction(i))
                        .bg(scheme().selection_border)
                }));
                let label = format!("Zone {}", i + 1);
                let binding = Binding::new(
                    move || f32::from(weights.get()[i]),
                    move |weight: f32| change(|s| s.column_weights[i] = weight as u8),
                );
                controls = controls.child(
                    row(8.0)
                        .child(form_label(label.clone()))
                        .child(
                            stepped_slider(binding, 1.0, 10.0, 1.0)
                                .flex_1()
                                .max_w(230.0)
                                .access(move |a| a.label(label.clone())),
                        )
                        .child(
                            super::note_text(move || format!("{:.1}%", 100.0 * fraction(i)))
                                .w(46.0),
                        ),
                );
            }
            page(8.0)
                .self_stretch()
                .child(preview)
                .child(controls)
                .child(cp_button("Equal widths", || {
                    change(|s| s.column_weights = [5; 5])
                }))
        }))
        .self_stretch()
}

fn input_choice(key: &'static str, label: &'static str, options: &[&str]) -> Div {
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
    form_row(
        label,
        cp_combo(labels(options), selected)
            .w(158.0)
            .access(move |a| a.label(label)),
    )
}

fn repeat_control(
    key: &'static str,
    label: &'static str,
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
    let (frame, input) = field(draft, 48.0);
    let binding = Binding::new(move || value.get() as f32, move |n: f32| set(n as u64));
    row(6.0)
        .self_stretch()
        .max_w(500.0)
        .child(form_label(label).mr(2.0))
        .child(
            stepped_slider(binding, 0.0, max as f32, 1.0)
                .flex_1()
                .access(move |a| a.label(label)),
        )
        .child(
            frame.child(
                input
                    .access(move |a| a.label(format!("{label} ({unit})")))
                    .on_submit(move |_| commit())
                    .on_focus_change(move |focused| {
                        if !focused {
                            commit()
                        }
                    }),
            ),
        )
        .child(note(unit).w(36.0).flex_none())
        .child(
            cp_link("Reset", false, move || set(default))
                .access(move |a| a.label(format!("Reset {label}"))),
        )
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
    let (test, typing) = field(signal(String::new()), 158.0);
    page(18.0)
        .child(page_title("input"))
        .child(
            group("Keyboard")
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
                .child(form_row(
                    "Test repeat",
                    test.child(typing.access(|a| a.label("Test key repeat"))),
                ))
                .child(note(
                    "Hold a key in the test field. Set the rate to 0 to turn repeat off.",
                )),
        )
        .child(
            flow(18.0)
                .items_start()
                .child(
                    group("Mouse")
                        .w(302.0)
                        .child(input_choice("speed", "Pointer speed", speed))
                        .child(input_choice(
                            "profile",
                            "Acceleration",
                            &["System default", "Adaptive", "Flat"],
                        ))
                        .child(input_choice("left", "Swap mouse buttons", switch))
                        .child(input_choice("scroll", "Natural scrolling", switch)),
                )
                .child(
                    group("Touchpad")
                        .w(302.0)
                        .child(input_choice("padSpeed", "Pointer speed", speed))
                        .child(input_choice("tap", "Tap to click", switch))
                        .child(input_choice("padScroll", "Natural scrolling", switch))
                        .child(input_choice("typing", "Disable while typing", switch)),
                ),
        )
        .child(
            group("Keyboard shortcuts")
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
                )),
        )
        .child(row(10.0).child(cp_button("Restore defaults", || {
            change(|s| s.input.clear())
        })))
}

pub fn gadgets_page() -> Div {
    let mut list = page(14.0)
        .child(page_title("gadgets"))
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
            let (frame, input) = field(value, 210.0);
            list = list
                .child(
                    flow(8.0)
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
        .child(page_title("placement"))
        .child(
            group("Layout and workspaces")
                .child(form_row(
                    "Layout mode",
                    cp_combo(
                        labels(&["Desktop", "Tiling"]),
                        Binding::new(
                            || usize::from(crate::compositor::layout_mode()),
                            |index| set_tiling(index == 1),
                        ),
                    )
                    .w(158.0)
                    .access(|a| a.label("Layout mode")),
                ))
                .child(form_row(
                    "Alt+Tab",
                    cp_combo(
                        labels(&["All workspaces", "Current workspace"]),
                        choice(
                            vec![false, true],
                            |s| s.alt_tab_current_workspace_only,
                            |s, value| s.alt_tab_current_workspace_only = value,
                        ),
                    )
                    .w(158.0)
                    .access(|a| a.label("Alt+Tab")),
                ))
                .child(show(
                    || crate::compositor::active_workspace().is_some(),
                    workspace_controls,
                ))
                .child(show(
                    || !settings().with(|s| s.tiling) && !crate::compositor::layout_mode(),
                    || {
                        check_with_help(
                            "Ten virtual desktops",
                            setting(|s| s.virtual_desktops, |s, v| s.virtual_desktops = v),
                            "Super+W opens the overview. Ctrl+Alt+Left or Right switches desktops. Add Shift to take the active window.",
                        )
                    },
                )),
        )
        .child(tiling_controls())
        .child(
            group("Snap zones")
                .child(check_with_help(
                    "Snap to quarters at screen corners",
                    setting(|s| s.snap_corners, |s, v| s.snap_corners = v),
                    "Drag a window to a corner. Release it when the preview fits.",
                ))
                .child(check_with_help(
                    "Suggest windows for the other half",
                    setting(|s| s.snap_suggestions, |s, v| s.snap_suggestions = v),
                    "Snap a window to the left or right. Choose a thumbnail or press Esc to leave the space free.",
                ))
                .child(form_row(
                    "Bottom columns",
                    cp_combo(
                        labels(&["Off", "Two", "Three", "Four", "Five"]),
                        choice(
                            vec![0, 2, 3, 4, 5],
                            |s| s.snap_columns,
                            |s, v| s.snap_columns = v,
                        ),
                    )
                    .w(158.0)
                    .access(|a| a.label("Bottom-edge columns")),
                ))
                .child(column_editor()),
        )
        .child(
            group("Window actions")
                .child(check_with_help(
                    "Move windows between screens",
                    setting(
                        |s| s.move_between_screens,
                        |s, v| s.move_between_screens = v,
                    ),
                    "Press Super+Shift+Left or Right to move the active window.",
                ))
                .child(check_with_help(
                    "Shake a title bar to minimize other windows",
                    setting(|s| s.shake_window, |s, v| s.shake_window = v),
                    "Shake it again or press Super+Home to bring the windows back.",
                ))
                .child(check_with_help(
                    "Flip 3D",
                    setting(|s| s.flip_3d, |s, v| s.flip_3d = v),
                    "Hold Super and press Tab to browse windows. Release Super to switch. Press Esc to cancel.",
                ))
                .child(check_with_help(
                    "Pinned live preview",
                    setting(|s| s.pinned_preview, |s, v| s.pinned_preview = v),
                    "Right-click a taskbar thumbnail to pin its preview. Click the preview to activate the window.",
                ))
                .child(check_with_help(
                    "Allow Always on top and window opacity",
                    setting(|s| s.window_effects, |s, v| s.window_effects = v),
                    "Right-click a taskbar thumbnail to change one window. Turn this off to reset all windows.",
                )),
        )
        .child(
            group("Saved session")
                .child(check_with_help(
                    "Restore the saved session at sign-in",
                    setting(|s| s.restore_session, |s, v| s.restore_session = v),
                    "Reopen installed programs in their saved positions and tab groups. Programs manage their own documents.",
                ))
                .child(crate::session::controls().ml(24.0)),
        )
}

fn workspace_controls() -> Div {
    use crate::compositor::{
        WORKSPACE_COUNT, active_workspace, empty_workspace_on, focused_workspace_output,
        select_workspace,
    };

    let active = Binding::new(
        || active_workspace().unwrap_or(WORKSPACE_COUNT),
        |index| {
            if let Some(output) = focused_workspace_output() {
                select_workspace(index, &output);
            }
        },
    );
    page(8.0)
        .self_stretch()
        .child(
            flow(10.0).children(
                (0..WORKSPACE_COUNT)
                    .map(|index| cp_radio(format!("Workspace {}", index + 1), active, index))
                    .collect::<Vec<_>>(),
            ),
        )
        .child(show(
            || {
                focused_workspace_output()
                    .is_some_and(|output| empty_workspace_on(&output).is_some())
            },
            || {
                cp_button("Open an empty workspace", || {
                    if let Some(output) = focused_workspace_output()
                        && let Some(index) = empty_workspace_on(&output)
                    {
                        select_workspace(index, &output);
                    }
                })
            },
        ))
}

fn tiling_controls() -> Div {
    let set_both = |gap| {
        change(|s| {
            s.tiling_inner_gap = gap;
            s.tiling_outer_gap = gap;
        });
    };
    group("Tiling")
        .child(form_row(
            "Window focus",
            cp_combo(
                labels(&["Pointer", "Click"]),
                choice(
                    vec![true, false],
                    |s| s.tiling_focus_follows_mouse,
                    |s, value| s.tiling_focus_follows_mouse = value,
                ),
            )
            .w(158.0)
            .access(|a| a.label("Window focus")),
        ))
        .child(tiling_gap_slider(
            "Between tiles",
            |s| s.tiling_inner_gap,
            |s, gap| s.tiling_inner_gap = gap,
        ))
        .child(tiling_gap_slider(
            "Outer gap",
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
    row(8.0)
        .self_stretch()
        .child(form_label(label))
        .child(
            stepped_slider(binding, 0.0, TILING_GAP_MAX as f32, 1.0)
                .w(158.0)
                .access(move |a| a.label(label)),
        )
        .child(super::note_text(move || format!("{} px", settings().with(get))).w(44.0))
}

fn i3_palette() -> Div {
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

    let mut editor = group("i3 frame colors").gap(10.0_f32);
    for (state, fields) in STATES.into_iter().zip(drafts) {
        let mut colors = flow(8.0);
        for (part, value) in PARTS.into_iter().zip(fields) {
            let (frame, input) = field(value, 106.0);
            colors = colors.child(
                page(4.0)
                    .w(142.0)
                    .flex_none()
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
                .child(label_text(state))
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
    page(18.0)
        .child(page_title("files"))
        .child(group("Transfers")
        .child(check_with_help(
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
        .child(show(|| settings().with(|s| s.transfers), transfer_controls)))
        .child(group("File actions")
        .child(check_with_help(
            "Preview desktop files with Space",
            setting(|s| s.quick_look, |s, v| s.quick_look = v),
            "Select a picture or text file. Press Space again or Escape to close the preview.",
        ))
        .child(check_with_help(
            "Open the Recycle Bin in its own window",
            setting(|s| s.recycle_view, |s, v| s.recycle_view = v),
            "See the original location and deletion date. Turn this off to use your file manager.",
        ))
        .child(check_with_help(
            "Search files and folders from the Start menu",
            setting(|s| s.file_search, |s, v| s.file_search = v),
            "Search visible names in your home folder. The index stays in memory.",
        )))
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
        .self_stretch()
        .child(
            row(8.0)
                .self_stretch()
                .max_w(440.0)
                .child(
                    frame.flex_1().min_w(0.0).child(
                        input
                            .placeholder("HTTPS URL")
                            .access(|a| a.label("HTTPS URL"))
                            .on_submit(move |_| start()),
                    ),
                )
                .child(cp_button("Download", start)),
        )
        .child(
            flow(8.0)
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

fn page_title(key: &str) -> Div {
    heading(super::state::page_info(key).title)
}

/// Controls side by side, centred on their middle line.
fn row(gap: f32) -> Div {
    div().flex().flex_row().items_center().gap(gap)
}

/// Controls side by side that wrap to the next line when the page is narrow.
pub(super) fn flow(gap: f32) -> Div {
    row(gap).flex_wrap().self_stretch()
}

pub(super) fn group(label: &'static str) -> Div {
    page(6.0)
        .self_stretch()
        .access(move |a| a.role(Role::Group).label(label))
        .child(sub_heading(label).pt(0.0_f32).self_stretch())
}

fn form_label(label: impl Into<String>) -> Div {
    div().w(136.0).flex_none().child(label_text(label.into()))
}

fn form_row(label: &'static str, control: Div) -> Div {
    row(8.0)
        .self_stretch()
        .child(form_label(label))
        .child(control)
}

fn check_with_help(label: &'static str, binding: Binding<bool>, help: &'static str) -> Div {
    page(3.0)
        .self_stretch()
        .child(cp_check(label, binding))
        .child(note(help).ml(24.0).self_stretch())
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
const SWATCH_SIZE: f32 = 34.0;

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
const STRENGTH_LOW: f32 = 10.0;
const STRENGTH_HIGH: f32 = 90.0;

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

fn color_scheme_controls() -> Div {
    group("System color scheme")
        .child(
            flow(8.0)
                .child(scheme_choice("light", "Light"))
                .child(scheme_choice("dark", "Dark"))
                .child(scheme_choice("sun", "Follow the sun")),
        )
        .child(show(
            || settings().with(|s| s.color_scheme_mode == "sun"),
            || super::note_text(sun_note).self_stretch(),
        ))
        .child(show(
            || !system_scheme_available(),
            || {
                wide_note(
                    "Programs will not see this choice because dconf is unavailable. \
                     The desktop uses it until restart. On NixOS, set programs.dconf.enable = true.",
                )
                .dyn_style(|s| s.text_color(ERROR_TEXT))
            },
        ))
}

/// Presets, component styles and settings for specific looks.
pub fn appearance_page() -> Div {
    page(18.0)
        .child(page_title("appearance"))
        .child(super::appearance::presets())
        .child(super::appearance::individual_styles())
        .child(color_scheme_controls())
        .child(show(
            || {
                uses_aero(&[
                    Part::Frames,
                    Part::Bar,
                    Part::Start,
                    Part::Launcher,
                    Part::Controls,
                ])
            },
            || {
                group("Aero").child(aero_corners()).child(show(
                    || uses_aero(&[Part::Frames, Part::Bar, Part::Start]),
                    aero_glass,
                ))
            },
        ))
        .child(i3_palette())
}

fn uses_aero(parts: &[Part]) -> bool {
    parts.iter().any(|&part| resolved(part) == Look::Aero)
}

fn aero_corners() -> Div {
    let corners = setting(|s| s.square_corners, |s, v| s.square_corners = v);
    flow(8.0).child(form_label("Corners")).child(
        row(14.0)
            .child(cp_radio("Rounded", corners, false))
            .child(cp_radio("Square", corners, true)),
    )
}

fn aero_glass() -> Div {
    page(8.0)
        .self_stretch()
        .child(form_label("Glass blur"))
        .child(
            flow(12.0).children(BLUR_LEVELS.iter().map(|&(level, label)| {
                cp_radio(
                    label,
                    setting(|s| s.glass_blur, |s, v| s.glass_blur = v),
                    level,
                )
            })),
        )
        .child(wide_note("More blur increases graphics load."))
        .child(show(
            || uses_aero(&[Part::Bar, Part::Start]),
            aero_glass_tint,
        ))
}

fn aero_glass_tint() -> Div {
    page(8.0)
        .self_stretch()
        .child(label_text("Taskbar and Start menu tint"))
        .child(
            flow(8.0).children(
                GLASS_COLOURS
                    .iter()
                    .map(|&(value, name)| swatch(value, name)),
            ),
        )
        .child(label_text(|| {
            let now = settings().with(|s| s.glass_color.clone());
            GLASS_COLOURS
                .iter()
                .find(|(value, _)| *value == now)
                .map(|&(_, name)| name.to_owned())
                .unwrap_or(now)
        }))
        .child(show(
            || settings().with(|s| !s.glass_color.is_empty()),
            || {
                let strength = Binding::new(
                    || settings().with(|s| (s.glass_color_strength * 100.0) as f32),
                    |percent: f32| change(|s| s.glass_color_strength = f64::from(percent) / 100.0),
                );
                form_row(
                    "Color intensity",
                    stepped_slider(strength, STRENGTH_LOW, STRENGTH_HIGH, 1.0)
                        .w(158.0)
                        .access(|a| a.label("Color intensity")),
                )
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
        None => {
            "The scheme stays as it is. Set the time zone on the Date and Time page.".to_owned()
        }
        Some(SunDay::PolarDay) => "The sun does not set today: light all day.".to_owned(),
        Some(SunDay::PolarNight) => "The sun does not rise today: dark all day.".to_owned(),
        Some(SunDay::Times { rise, set }) => format!(
            "Today in your time zone: light from {}, dark from {}.",
            time(rise),
            time(set)
        ),
    }
}

fn scheme_choice(mode: &'static str, label: &'static str) -> Div {
    let sun = mode == "sun";
    let dark = mode == "dark";
    let preview = div()
        .relative()
        .w(94.0)
        .h(58.0)
        .overflow_clip()
        .pointer_events_none()
        .rounded(3.0_f32)
        .bg(PREVIEW_PAGE[usize::from(dark)])
        .child(
            div()
                .absolute()
                .top(0.0)
                .bottom(0.0)
                .right(0.0)
                .w(47.0)
                .bg(PREVIEW_PAGE[1])
                .dyn_style(move |s| if sun { s } else { s.hidden() }),
        )
        .child(
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .right(0.0)
                .h(10.0)
                .fill(|| {
                    vertical_gradient(&[(0.0, PREVIEW_CAPTION[0]), (1.0, PREVIEW_CAPTION[1])])
                }),
        )
        .child(
            div()
                .absolute()
                .left(7.0)
                .top(18.0)
                .flex()
                .flex_col()
                .gap(6.0_f32)
                .children([64.0, 54.0, 42.0].into_iter().map(move |width| {
                    div()
                        .w(width)
                        .h(4.0)
                        .rounded(2.0_f32)
                        .bg(PREVIEW_LINES[usize::from(sun || dark)])
                })),
        )
        .border(1.0_f32)
        .border_color(PREVIEW_OUTLINE);
    super::appearance::preview_choice(
        Binding::new(
            || settings().with(|s| s.color_scheme_mode.clone()),
            |mode: String| choose_mode(&mode),
        ),
        mode.to_owned(),
        label,
        preview,
    )
}

/// A colour of the glass: the colour over the taskbar's glass. A click chooses it.
fn swatch(value: &'static str, name: &'static str) -> Div {
    let color = setting(|s| s.glass_color.clone(), |s, v| s.glass_color = v);
    radio_with(color, value.to_owned(), move |state| {
        div()
            .relative()
            .flex_none()
            .size(SWATCH_SIZE)
            .access(move |a| a.label(name))
            .fill(|| vertical_gradient(&[(0.0, SWATCH_GLASS[0]), (1.0, SWATCH_GLASS[1])]))
            .dyn_style(move |s| {
                let c = scheme();
                let s = s.rounded(corner(4.0));
                if state.selected() || state.focus_visible() {
                    s.border(2.0_f32).border_color(c.field_focus)
                } else {
                    s.border(1.0_f32).border_color(if state.hovered() {
                        c.selection_border
                    } else {
                        c.field_border
                    })
                }
            })
            .child(
                div()
                    .absolute()
                    .inset(2.0)
                    .opacity(SWATCH_TINT)
                    .bg(parse_hex(value).unwrap_or(Color::TRANSPARENT))
                    .dyn_style(|s| s.rounded(corner(2.0))),
            )
    })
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

/// "Choose your desktop background", how it fills the screen, and the slide show.
pub fn background_page() -> Div {
    page(18.0)
        .child(page_title("background"))
        .child(group("Picture").child(
            picture_chooser(
                || settings().with(|s| s.wallpaper.clone()),
                built_in_wallpaper,
                "Theme default",
                false,
                |path| change(|s| s.wallpaper = path),
            )
            .self_stretch(),
        )
        .child(
            form_row("Picture position",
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
                .w(158.0).access(|a| a.label("Picture position")),
            ),
        ))
        .child(show(
            || settings().with(|s| s.wallpaper_position != "panorama"),
            screen_backgrounds,
        ))
        .child(group("Night light")
                .child(form_row("Schedule",
                    cp_combo(
                        labels(&["Off", "On", "Sunset to sunrise"]),
                        choice(
                            vec!["off".to_owned(), "on".to_owned(), "sun".to_owned()],
                            |s| s.night_light.clone(),
                            |s, v| s.night_light = v,
                        ),
                    )
                    .w(158.0).access(|a| a.label("Night light schedule")),
                ))
                .child(form_row("Warmth",
                    cp_combo(
                        labels(&["Mild", "Warm", "Very warm"]),
                        choice(
                            vec![1, 2, 3],
                            |s| s.night_strength,
                            |s, v| s.night_strength = v,
                        ),
                    )
                    .w(158.0).access(|a| a.label("Night light warmth")),
                ))
        .child(show(
            || settings().with(|s| s.night_light == "sun") && crate::sun::location().is_none(),
            || note("No location is available for this time zone. Select On to use night light."),
        )))
        .child(group("Slide show")
        .child(cp_check(
            "Change the picture automatically",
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
        )))
}

fn screen_backgrounds() -> Div {
    use anti_webui::shell::prelude::outputs;
    group("Individual displays").child(dyn_view(|| {
        let mut list = page(10.0).self_stretch();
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
        .self_stretch()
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
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .self_stretch()
                .gap(6.0_f32)
                .dyn_style(move |s| {
                    if config.with(Option::is_some) {
                        s
                    } else {
                        s.hidden()
                    }
                })
                .child(form_row(
                    "Picture",
                    a.flex_1().min_w(0.0).max_w(FOLDER_FIELD_WIDTH).child(
                        picture
                            .access(|a| a.label("Display picture"))
                            .on_submit(move |_| save()),
                    ),
                ))
                .child(form_row(
                    "Folder",
                    b.flex_1().min_w(0.0).max_w(FOLDER_FIELD_WIDTH).child(
                        directory
                            .access(|a| a.label("Display slide show folder"))
                            .on_submit(move |_| save()),
                    ),
                ))
                .child(form_row(
                    "Change every",
                    cp_combo(
                        labels(SLIDESHOW_LABELS),
                        Binding::new(move || minutes.get(), move |i| minutes.set(i)),
                    )
                    .w(158.0)
                    .access(|a| a.label("Display slide show interval")),
                ))
                .child(note(
                    "A folder starts a slide show. Clear it to keep one picture.",
                ))
                .child(cp_button("Apply", save).self_start()),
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
        .access(|a| a.label("Slide show folder"))
        .on_submit(move |_| commit())
        .on_focus_change(move |on| {
            if !on {
                commit();
            }
        });
    page(6.0)
        .self_stretch()
        .child(form_row(
            "Folder",
            frame
                .flex_1()
                .min_w(0.0)
                .max_w(FOLDER_FIELD_WIDTH)
                .child(input),
        ))
        .child(form_row(
            "Change every",
            cp_combo(
                labels(SLIDESHOW_LABELS),
                choice(
                    SLIDESHOW_MINUTES.to_vec(),
                    |s| s.slideshow_minutes,
                    |s, v| s.slideshow_minutes = v,
                ),
            )
            .w(158.0)
            .access(|a| a.label("Slide show interval")),
        ))
        .child(
            flow(12.0)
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
    page(18.0)
        .child(page_title("lockscreen"))
        .child(
            group("Picture")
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
                            "Theme default",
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
                )),
        )
        .child(
            group("Screen saver")
                .child(saver_monitor())
                .child(form_row(
                    "Screen saver",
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
                    .w(158.0)
                    .access(|a| a.label("Screen saver")),
                ))
                .child(form_row(
                    "Start after",
                    cp_combo(
                        labels(SAVER_MINUTE_LABELS),
                        choice(
                            SAVER_MINUTES.to_vec(),
                            |s| s.screensaver_minutes,
                            |s, v| s.screensaver_minutes = v,
                        ),
                    )
                    .w(158.0)
                    .access(|a| a.label("Screen saver idle delay")),
                ))
                .child(show(
                    || settings().with(|s| s.screensaver == "photos"),
                    || {
                        let folder = signal(settings().with_untracked(|s| s.photo_folder.clone()));
                        let (frame, input) = field(folder, FOLDER_FIELD_WIDTH);
                        let commit = move || {
                            change(|s| s.photo_folder = folder.get_untracked().trim().to_owned())
                        };
                        form_row(
                            "Photo folder",
                            frame.flex_1().min_w(0.0).max_w(FOLDER_FIELD_WIDTH).child(
                                input
                                    .access(|a| a.label("Screen saver photo folder"))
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
                        form_row(
                            "Number of bubbles",
                            cp_combo(
                                labels(BUBBLE_COUNT_LABELS),
                                choice(
                                    BUBBLE_COUNTS.to_vec(),
                                    |s| s.screensaver_bubbles,
                                    |s, v| s.screensaver_bubbles = v,
                                ),
                            )
                            .w(158.0)
                            .access(|a| a.label("Number of bubbles")),
                        )
                    },
                ))
                .child(show(
                    || settings().with(|s| s.screensaver == "starfield"),
                    || {
                        form_row(
                            "Speed",
                            cp_combo(
                                labels(STAR_SPEED_LABELS),
                                choice(
                                    STAR_SPEEDS.to_vec(),
                                    |s| s.screensaver_star_speed,
                                    |s, v| s.screensaver_star_speed = v,
                                ),
                            )
                            .w(158.0)
                            .access(|a| a.label("Starfield speed")),
                        )
                    },
                ))
                .child(show(
                    || settings().with(|s| s.screensaver != "none"),
                    || cp_button("Preview", crate::dialogs::preview_screen_saver),
                ))
                .child(wide_note(
                    "Move the mouse or press a key to stop the screen saver.",
                )),
        )
        .child(
            group("Lock the computer")
                .child(label_text("Lock after no activity"))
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
                    flow(10.0)
                        .child(cp_button("Lock now", crate::lock::lock))
                        .child(note("Also Super+L or loginctl lock-session.")),
                ),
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
        .child(page_title("account"))
        .child(row(16.0).child(picture).child(about))
        .child(wide_note(
            "The Start menu and lock screen use this picture. The default comes from AccountsService, ~/.face, or ~/.face.icon, in that order.",
        ))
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
    page(18.0)
        .child(page_title("taskbar"))
        .child(
            group("Taskbar")
                .child(form_row(
                    "Screen edge",
                    cp_combo(
                        labels(&["Bottom", "Top"]),
                        choice(
                            vec!["bottom".to_owned(), "top".to_owned()],
                            |s| s.taskbar_side.clone(),
                            |s, v| s.taskbar_side = v,
                        ),
                    )
                    .w(158.0)
                    .access(|a| a.label("Taskbar screen edge")),
                ))
                .child(check(
                    "Auto-hide the taskbar",
                    |s| s.taskbar_auto_hide,
                    |s, v| s.taskbar_auto_hide = v,
                ))
                .child(check(
                    "Combine windows from the same program",
                    |s| s.combine_windows,
                    |s, v| s.combine_windows = v,
                ))
                .child(check(
                    "Use icons without labels",
                    |s| s.taskbar_compact,
                    |s, v| s.taskbar_compact = v,
                ))
                .child(check(
                    "Raise windows when dragging files over their buttons",
                    |s| s.raise_on_drag,
                    |s, v| s.raise_on_drag = v,
                ))
                .child(check(
                    "Preview the desktop when pointing to Show desktop",
                    |s| s.peek,
                    |s, v| s.peek = v,
                )),
        )
        .child(
            group("Pinned folders")
                .child(check(
                    "Show pinned folders on the taskbar",
                    |s| s.folder_menu,
                    |s, v| s.folder_menu = v,
                ))
                .child(show(|| settings().with(|s| s.folder_menu), pinned_folders)),
        )
        .child(
            group("Start menu and Launcher")
                .child(check(
                    "Use large Start menu icons",
                    |s| s.start_menu_large_icons,
                    |s, v| s.start_menu_large_icons = v,
                ))
                .child(check(
                    "Show frequently used programs in Start",
                    |s| s.show_frequent,
                    |s, v| s.show_frequent = v,
                ))
                .child(form_row(
                    "Recent programs",
                    cp_combo(
                        LAUNCHER_COUNTS
                            .iter()
                            .map(|&n| if n == 0 { "None".to_owned() } else { n.to_string() })
                            .collect(),
                        choice(
                            LAUNCHER_COUNTS.to_vec(),
                            |s| s.launcher_recent_count,
                            |s, v| s.launcher_recent_count = v,
                        ),
                    )
                    .w(158.0)
                    .access(|a| a.label("Recent programs in Launcher")),
                )),
        )
        .child(
            group("Power defaults")
                .child(power_choice(
                    "Power button",
                    crate::power::power_button_action,
                    |s, v| s.power_button_action = v,
                ))
                .child(power_choice(
                    "Shut Down dialog",
                    crate::power::shutdown_dialog_action,
                    |s, v| s.shutdown_dialog_action = v,
                ))
                .child(wide_note("Press Super+Shift+E to open the Shut Down dialog.")),
        )
        .child(
            group("Window tabs")
                .child(check_with_help(
                    "Group any windows as tabs",
                    setting(|s| s.tabs_everywhere, |s, v| s.tabs_everywhere = v),
                    "Drag a window onto another window's title bar. Windows with their own title bars cannot join.",
                ))
                .child(check_with_help(
                    "Open new terminal windows as tabs",
                    setting(|s| s.terminal_tabs, |s, v| s.terminal_tabs = v),
                    "A new Ghostty or foot window joins the last-used terminal. With this off, you can still drag terminal windows together.",
                )),
        )
        .child(
            group("Desktop icons").child(flow(12.0).children(SYSTEM_ICONS.iter().map(|&(kind, label)| {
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
            }))),
        )
}

fn pinned_folders() -> Div {
    let path = signal(String::new());
    let error = signal(String::new());
    let (frame, input) = field(path, 240.0);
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
    page(6.0)
        .self_stretch()
        .max_w(440.0)
        .child(
            row(8.0)
                .self_stretch()
                .child(
                    frame.flex_1().min_w(0.0).child(
                        input
                            .placeholder("Full folder path")
                            .access(|a| a.label("Full folder path"))
                            .on_submit(move |_| pin()),
                    ),
                )
                .child(cp_button("Pin folder", pin)),
        )
        .child(show(
            move || !error.with(String::is_empty),
            move || super::note_text(move || error.get()),
        ))
        .child(for_each(
            || settings().with(|s| s.pinned_folders.clone()),
            |folder| folder.clone(),
            |folder| {
                let name = folder.clone();
                row(8.0)
                    .self_stretch()
                    .child(note(name.clone()).flex_1().min_w(0.0).overflow_clip())
                    .child(
                        cp_button("Unpin", move || crate::taskbar::pin_folder(&folder, false))
                            .access(move |a| a.label(format!("Unpin {name}"))),
                    )
            },
        ))
}

fn power_choice(
    label: &'static str,
    get: fn() -> &'static str,
    set: fn(&mut Settings, String),
) -> Div {
    let actions: Vec<_> = crate::power::POWER_ACTIONS
        .iter()
        .filter(|action| action.id != "separator")
        .collect();
    let actions = Rc::new(actions);
    let names = actions
        .iter()
        .map(|action| action.label.to_owned())
        .collect();
    let known = actions.clone();
    form_row(
        label,
        cp_combo(
            names,
            Binding::new(
                move || {
                    known
                        .iter()
                        .position(|action| action.id == get())
                        .unwrap_or(0)
                },
                move |index: usize| {
                    if let Some(action) = actions.get(index) {
                        change(|s| set(s, action.id.to_owned()));
                    }
                },
            ),
        )
        .w(158.0)
        .access(move |a| a.label(label)),
    )
}

// ----- notification area icons -----------------------------------------------------------------

/// The size of an icon in the list.
const TRAY_ICON_SIZE: f32 = 20.0;
/// How faint the list is while every icon shows anyway.
const OVERRIDDEN_OPACITY: f32 = 0.5;

/// "Select which icons appear on the taskbar": a line for each icon of the notification area.
pub fn notifications_page() -> Div {
    let activity = group("Activity and alerts")
        .child(check_with_help(
            "Show microphone and camera activity",
            setting(|s| s.privacy_panel, |s, v| s.privacy_panel = v),
            "See which programs capture through PipeWire and disconnect a capture stream.",
        ))
        .child(check_with_help(
            "Show on-screen indicators",
            setting(|s| s.indicators, |s, v| s.indicators = v),
            "Show changes to volume, microphone, audio output, brightness and Caps Lock.",
        ))
        .child(
            page(3.0)
                .self_stretch()
                .child(crate::status::presentation_control())
                .child(
                    note("Silence notifications and prevent sleep and the screen saver.").ml(24.0),
                ),
        );
    let panels = group("Taskbar panels")
        .child(check_with_help(
            "Show transfer rates in the network panel",
            setting(|s| s.network_rates, |s, v| s.network_rates = v),
            "Show download and upload speeds for physical network interfaces.",
        ))
        .child(check_with_help(
            "Show power options on the taskbar",
            setting(|s| s.power_panel, |s, v| s.power_panel = v),
            "Check battery charge, choose an available power profile or put the computer to sleep.",
        ))
        .child(check_with_help(
            "Show battery percentage on the taskbar",
            setting(
                |s| s.show_battery_percentage,
                |s, v| s.show_battery_percentage = v,
            ),
            "The battery gauge stays visible when the percentage is off.",
        ))
        .child(check_with_help(
            "Show USB drives when connected",
            setting(|s| s.usb_panel, |s, v| s.usb_panel = v),
            "Mount, unmount and safely remove USB storage.",
        ))
        .child(check_with_help(
            "Show media controls in the volume panel",
            setting(|s| s.media_controls, |s, v| s.media_controls = v),
            "Choose a player and move through the current track.",
        ));
    let icons = group("Program icons")
        .child(wide_note(
            "Select the arrow next to the clock to see hidden icons.",
        ))
        .child(cp_check(
            "Always show all icons on the taskbar",
            setting(|s| s.tray_show_all, |s, v| s.tray_show_all = v),
        ))
        .child(for_each(tray_items, TrayItem::key, tray_line))
        .child(show(
            || tray_items().is_empty(),
            || wide_note("No program has an icon in the notification area now."),
        ));
    page(18.0)
        .child(page_title("notifications"))
        .child(activity)
        .child(panels)
        .child(icons)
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
        .self_stretch()
        .dyn_style(|s| {
            let all = settings().with(|s| s.tray_show_all);
            s.opacity(if all { OVERRIDDEN_OPACITY } else { 1.0 })
        })
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .overflow_clip()
                .whitespace_nowrap()
                .child(label_text(name)),
        )
        .child(
            cp_check(
                "Show on the taskbar",
                Binding::new(
                    move || tray_visible(&shown),
                    move |on| set_tray_visible(&id, on),
                ),
            )
            .flex_none(),
        )
}
