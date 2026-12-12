//! The folder belongs to the saver, independent of the desktop slide show.
use super::*;

pub fn view(width: f32, height: f32) -> Div {
    let folder = memo(|| settings().with(|s| s.photo_folder.clone()));
    div()
        .w(width)
        .h(height)
        .bg(Color::BLACK)
        .overflow_clip()
        .child(dyn_view(move || {
            let path = folder.get();
            let slides = signal(None::<Rc<Vec<String>>>);
            crate::background::off_thread(
                move || crate::desktop::wallpaper::pictures(&path),
                move |list| {
                    if slides.is_alive() {
                        slides.set(Some(Rc::new(list)));
                    }
                },
            );
            div().size_full().child(dyn_view(move || {
                let Some(list) = slides.get() else {
                    return div();
                };
                if list.is_empty() {
                    return div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(Color::WHITE)
                        .child(text("Choose a folder with pictures."));
                }
                let index = signal(0_usize);
                if list.len() > 1 {
                    advance(index, list.len());
                }
                div().size_full().relative().child(dyn_view(move || {
                    let i = index.get();
                    let shown = signal(i == 0 && list.len() == 1);
                    let alpha = follow(
                        move || if shown.get() { 1.0 } else { 0.0 },
                        Transition::ms(900).ease_out(),
                    );
                    set_timeout(Duration::ZERO, move || shown.set(true));
                    let picture = |n: usize| {
                        img(list[n].clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                    };
                    div()
                        .relative()
                        .size_full()
                        .child(picture((i + list.len() - 1) % list.len()))
                        .child(
                            div()
                                .absolute()
                                .left(0.0)
                                .top(0.0)
                                .size_full()
                                .bg(Color::BLACK)
                                .dyn_style(move |s| s.opacity(alpha.get()))
                                .child(picture(i)),
                        )
                }))
            }))
        }))
}

fn advance(index: Signal<usize>, count: usize) {
    set_timeout(Duration::from_secs(12), move || {
        index.set((index.get_untracked() + 1) % count);
        advance(index, count);
    });
}
