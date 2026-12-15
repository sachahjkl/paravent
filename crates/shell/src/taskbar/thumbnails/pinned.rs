use super::*;
use crate::ui::cp_button;

pub(super) fn follow(bar: Bar) {
    let target = bar.pinned_preview;
    let last = bar.pinned_picture;
    let corner = signal(0_usize);
    let large = signal(false);
    let enabled = memo(|| crate::settings::settings().with(|s| s.pinned_preview));
    let source = memo(move || {
        let id = target.get()?;
        toplevels()
            .all()
            .into_iter()
            .find(|w| w.identifier.as_ref() == Some(&id))
    });
    let present = memo(move || source.with(Option::is_some));
    effect(move || {
        if target.with(Option::is_none) {
            last.set(None);
        }
    });
    effect(move || {
        if target.with(Option::is_some) && (!enabled.get() || !present.get()) {
            target.set(None);
        }
    });
    effect(move || {
        let Some(id) = target.get() else { return };
        if !enabled.get() || crate::dialogs::desktop_covered() {
            return;
        }
        let Some(window) = untrack(|| source.get()).filter(|w| w.identifier.as_ref() == Some(&id))
        else {
            return;
        };
        let position = corner.get();
        let top = position < 2;
        let right = position == 0 || position == 3;
        let anchor = if top { Anchor::TOP } else { Anchor::BOTTOM }
            | if right { Anchor::RIGHT } else { Anchor::LEFT };
        let gap = theme().taskbar_height.ceil() as i32 + 10;
        let above = bar_at_top();
        let margin = Margin {
            top: if top && above { gap } else { 10 },
            bottom: if !top && !above { gap } else { 10 },
            left: 10,
            right: 10,
        };
        let output = bar.output.current().unwrap_or_else(|| bar.output.clone());
        let width = (if large.get() { 520_f32 } else { 340_f32 })
            .min((output.logical_size.width as f32 - 36.0).max(260.0));
        let options = LayerOptions::new()
            .layer(Layer::Top)
            .anchor(anchor)
            .exclusive(Exclusive::Ignore)
            .keyboard(Keyboard::None)
            .fit_content()
            .margin(margin)
            .output(&output)
            .namespace("paravent-pinned-preview");
        let handle = untrack(|| {
            open_layer(options, move || {
                let height = width * 0.5625;
                // A static surface can wait for damage before delivering another frame.
                let (capture, _) = live_picture(&window, width, height, output.scale);
                effect(move || {
                    if let Some(frame) = capture.picture() {
                        last.set(Some(frame));
                    }
                });
                let picture = bitmap_view(move || last.get()).object_fit(ObjectFit::Contain);
                let player = memo(move || source.with(|w| player_of(w.as_slice())));
                let activate = move || {
                    if let Some(w) = untrack(|| source.get()) {
                        let _ = w.set_minimized(false);
                        let _ = w.activate();
                    }
                };
                popup_frame()
                    .p(7.0_f32)
                    .gap(6.0_f32)
                    .child(
                        div()
                            .w(width)
                            .overflow_clip()
                            .whitespace_nowrap()
                            .child(text(move || {
                                source.with(|w| w.as_ref().map(title_of).unwrap_or_default())
                            })),
                    )
                    .child(
                        div()
                            .relative()
                            .w(width)
                            .h(height)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor(CursorIcon::Pointer)
                            .on_click(move |_| activate())
                            .child(show(
                                move || last.with(Option::is_none),
                                || text("Preview unavailable"),
                            ))
                            .child(picture.absolute().left(0.0).top(0.0).w(width).h(height)),
                    )
                    .child(show(
                        move || player.with(Option::is_some),
                        move || transport(move || player.get()),
                    ))
                    .child(
                        div()
                            .w(width)
                            .flex()
                            .flex_row()
                            .justify_between()
                            .child(cp_button("Move", move || corner.set((position + 1) % 4)))
                            .child(cp_button(
                                if large.get_untracked() {
                                    "Smaller"
                                } else {
                                    "Larger"
                                },
                                move || large.set(!large.get_untracked()),
                            ))
                            .child(cp_button("Minimize", move || {
                                if let Some(w) = untrack(|| source.get()) {
                                    let _ = w.set_minimized(true);
                                }
                            }))
                            .child(cp_button("Unpin", move || target.set(None))),
                    )
            })
        });
        on_cleanup(move || handle.close());
    });
}
