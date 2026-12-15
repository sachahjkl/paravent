use super::*;

const LIMIT: usize = 6;
#[derive(Clone, PartialEq, Default)]
struct Listing {
    dir: PathBuf,
    files: Vec<(PathBuf, bool)>,
    offset: usize,
    total: usize,
}
fn read(dir: PathBuf, tool: Tool, offset: usize) -> io::Result<Listing> {
    let mut files = Vec::new();
    for entry in fs::read_dir(&dir)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        let directory = path.is_dir();
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if directory
            || match tool {
                Tool::Fonts => matches!(ext.as_str(), "ttf" | "ttc" | "otf"),
                Tool::Certificates => matches!(ext.as_str(), "pem" | "crt" | "cer"),
            }
        {
            files.push((path, directory))
        }
    }
    files.sort_by_cached_key(|(path, folder)| (!folder, path.to_string_lossy().to_lowercase()));
    Ok(Listing {
        dir,
        offset,
        total: files.len(),
        files: files.into_iter().skip(offset).take(LIMIT).collect(),
    })
}
pub(super) fn view(browser: Browser, visible: Signal<bool>) -> Div {
    let path = signal(String::new());
    let listing = signal(Listing::default());
    let error = signal(String::new());
    let ticket = signal(0u64);
    let load = move |dir: PathBuf, offset: usize| {
        let id = ticket.get_untracked() + 1;
        ticket.set(id);
        crate::background::off_thread(
            move || read(dir, browser.tool, offset),
            move |result| {
                if !ticket.is_alive() || ticket.get_untracked() != id {
                    return;
                }
                match result {
                    Ok(page) => {
                        error.set(String::new());
                        path.set(page.dir.to_string_lossy().into());
                        listing.set(page);
                    }
                    Err(e) => error.set(e.to_string()),
                }
            },
        );
    };
    let home = crate::settings::home().unwrap_or_else(|| PathBuf::from("/"));
    let downloads = home.join("Downloads");
    load(home.clone(), 0);
    let apply = move || {
        let selected = path.get_untracked();
        if browser.busy.get_untracked() {
            return;
        }
        let file = PathBuf::from(selected.trim());
        crate::background::off_thread(
            move || file.is_dir(),
            move |directory| {
                if !visible.is_alive() || !visible.get_untracked() || !path.is_alive() {
                    return;
                }
                if directory {
                    load(PathBuf::from(selected.trim()), 0);
                    return;
                }
                browser.personal.set(true);
                browser.query.set(String::new());
                visible.set(false);
                browser.load(0, move || install(browser.tool, &selected));
            },
        );
    };
    let (frame, input) = field(path, 310.0);
    panel()
        .child(
            row()
                .child(cp_link("Home", false, move || load(home.clone(), 0)))
                .child(cp_link("Downloads", false, move || {
                    load(downloads.clone(), 0)
                }))
                .child(cp_link("Up", false, move || {
                    let mut p = listing.with_untracked(|l| l.dir.clone());
                    p.pop();
                    load(p, 0)
                }))
                .child(div().flex_1())
                .child(note(if browser.tool == Tool::Fonts {
                    "TTF · TTC · OTF"
                } else {
                    "PEM · CRT · CER"
                })),
        )
        .child(dyn_view(move || {
            let page = listing.get();
            let mut list = column().gap(4.0_f32);
            for (file, folder) in page.files {
                let name = file
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                list = list.child(
                    line()
                        .child(desktop_icon(if folder { "folder" } else { "file" }, 16.0))
                        .child(cp_link(name, false, move || {
                            if folder {
                                load(file.clone(), 0)
                            } else {
                                path.set(file.to_string_lossy().into())
                            }
                        })),
                );
            }
            let mut nav = row();
            if page.offset > 0 {
                let previous = page.dir.clone();
                nav = nav.child(cp_link("Previous", false, move || {
                    load(previous.clone(), page.offset - LIMIT)
                }))
            }
            if page.offset + LIMIT < page.total {
                nav = nav.child(cp_link("Next", false, move || {
                    load(page.dir.clone(), page.offset + LIMIT)
                }))
            }
            list.child(nav)
        }))
        .child(
            row()
                .child(frame.child(input.on_submit(move |_| apply())))
                .child(cp_button(
                    if browser.tool == Tool::Fonts {
                        "Install"
                    } else {
                        "Import"
                    },
                    apply,
                ))
                .child(cp_button("Cancel", move || visible.set(false))),
        )
        .child(note_text(move || error.get()))
}
