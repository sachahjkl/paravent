//! Preview the selected file without launching its handler.
use super::files::{self, Item};
use crate::theme::{scheme, theme};
use crate::ui::{cp_button, font, themed_scroll_gutter};
use anti_webui::prelude::*;
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
enum Content {
    Picture(Arc<[u8]>),
    Text(String),
}

fn load(path: &Path) -> io::Result<Content> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Only regular files have a preview."));
    }
    let mut bytes = Vec::new();
    let mut reader = io::BufReader::new(file);
    let prefix = std::io::BufRead::fill_buf(&mut reader)?;
    if prefix.starts_with(b"\x89PNG\r\n\x1a\n")
        || prefix.starts_with(b"\xff\xd8\xff")
        || prefix.starts_with(b"GIF8")
        || prefix.get(8..12) == Some(b"WEBP")
    {
        const LIMIT: u64 = 24 * 1024 * 1024;
        reader.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(io::Error::other(
                "The picture exceeds the 24 MiB preview limit.",
            ));
        }
        return Ok(Content::Picture(bytes.into()));
    }
    const LIMIT: usize = 32768;
    reader.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
    let clipped = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let s = match std::str::from_utf8(&bytes) {
        Ok(s) if !s.contains('\0') => s,
        Err(e) if clipped && e.error_len().is_none() && !bytes.contains(&0) => {
            std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or_default()
        }
        _ => {
            return Err(io::Error::other(
                "No preview is available for this file type.",
            ));
        }
    };
    Ok(Content::Text(if clipped {
        format!("{s}\n… (preview truncated)")
    } else {
        s.to_owned()
    }))
}

pub(super) fn frame(space: bool) -> Div {
    let root = node_ref();
    set_timeout(std::time::Duration::ZERO, move || root.focus());
    div()
        .size_full()
        .flex()
        .flex_col()
        .p(14.0_f32)
        .gap(12.0_f32)
        .focusable()
        .node_ref(root)
        .on_key_down(move |e| {
            if e.key == Key::Named(NamedKey::Escape)
                || (space && e.key == Key::Named(NamedKey::Space))
            {
                e.prevent_default();
                close_window();
            }
        })
        .dyn_style(|s| {
            let c = scheme();
            s.bg(c.page)
                .font_family(font())
                .text_size(theme().font_size)
                .text_color(c.text)
        })
}

pub(super) fn open(item: &Item) {
    let options = WindowOptions::new()
        .title(item.label())
        .size(720, 520)
        .top_level()
        .background(untrack(|| scheme().page));
    let item = item.clone();
    open_window(options, move || {
        let path = item.path.clone();
        let content = signal(Content::Text("Loading…".into()));
        crate::background::off_thread(
            move || load(Path::new(&path)),
            move |result| {
                if content.is_alive() {
                    content.set(result.unwrap_or_else(|e| Content::Text(e.to_string())));
                }
            },
        );
        frame(true)
            .child(div().min_h(0.0).flex_1().child(dyn_view(move || {
                match content.get() {
                    Content::Picture(bytes) => img(bytes)
                        .w_full()
                        .h_full()
                        .object_fit(ObjectFit::Contain)
                        .into_view(),
                    Content::Text(body) => themed_scroll_gutter(
                        div()
                            .dyn_style(|mut s| {
                                s.white_space = Some(WhiteSpace::PreWrap);
                                s
                            })
                            .child(text(body)),
                    )
                    .h_full()
                    .into_view(),
                }
            })))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(8.0_f32)
                    .child(cp_button("Open", move || {
                        files::open(&item);
                        close_window();
                    }))
                    .child(cp_button("Close", close_window)),
            )
    });
}
