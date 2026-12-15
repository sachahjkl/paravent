//! The desktop's picture (the wallpaper layer of `shell.qml`) and the slide show of Windows 7's
//! Desktop Background (QML `Slideshow`).
//!
//! A custom picture takes priority over the desktop preset.

use crate::background::off_thread_in;
use crate::paths::asset;
use crate::settings::appearance::{Look, preset};
use crate::settings::{change, dark, settings};
use anti_webui::prelude::*;
use std::cell::Cell;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Under a picture that does not cover the screen (fit, center): the dark blue of Windows 7's
/// background colour.
pub const BACKDROP: Color = rgb(0x1d3550);

/// The pictures a slide show takes.
const SLIDE_SUFFIXES: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// A choice must survive a new Nix store path and changes to the display name.
pub const COLLECTION: &[(&str, &str)] = &[
    ("paravent:heure-bleue", "Heure bleue"),
    ("paravent:courant", "Courant"),
    ("paravent:oscilloscope", "Oscilloscope"),
    ("paravent:voile-boreal", "Voile boréal"),
    ("paravent:ruban-de-verre", "Ruban de verre"),
    ("paravent:graphite", "Graphite"),
    ("paravent:lame-d-acier", "Lame d’acier"),
    ("paravent:bande-magnetique", "Bande magnétique"),
    ("paravent:quadrants", "Quadrants"),
    ("paravent:biseau", "Biseau"),
    ("paravent:persistance", "Persistance"),
    ("paravent:maillage", "Maillage"),
    ("paravent:tampon-video", "Tampon vidéo"),
    ("paravent:sinus-cathodique", "Sinus cathodique"),
    ("paravent:bus-de-donnees", "Bus de données"),
    ("paravent:aurore", "Aurore"),
    ("paravent:diaphragme", "Diaphragme"),
    ("paravent:papier-carbone", "Papier carbone"),
    ("paravent:interference", "Interférence"),
    ("paravent:equinoxe", "Équinoxe"),
    ("paravent:phosphore", "Phosphore"),
    ("paravent:onde-d-encre", "Onde d’encre"),
    ("paravent:cuivre", "Cuivre"),
    ("paravent:lagon", "Lagon"),
];

pub fn find(value: &str) -> Option<&'static str> {
    COLLECTION
        .iter()
        .find_map(|&(key, name)| (key == value).then_some(name))
}

pub fn resolve(value: &str) -> PathBuf {
    match value.strip_prefix("paravent:") {
        Some(id) if find(value).is_some() => asset(&format!("wallpapers/{id}.svg")),
        None if !value.is_empty() => PathBuf::from(value),
        _ => built_in(),
    }
}

/// The theme's own picture.
pub fn built_in() -> PathBuf {
    asset(match preset() {
        Look::I3 => "wallpapers/aurore.svg",
        Look::Modus => "modus/wallpaper.svg",
        Look::Aero if dark() => "wallpaper-dark.svg",
        Look::Aero => "wallpaper.svg",
    })
}

/// The desktop's picture now. Reading it tracks the settings and the theme.
pub fn source() -> PathBuf {
    let chosen = settings().with(|s| s.wallpaper.clone());
    resolve(&chosen)
}

/// The picture, the size of the desktop, placed as the settings say.
pub fn view(screen: String) -> View {
    let position = memo(|| settings().with(|s| s.wallpaper_position.clone()));
    let name = screen.clone();
    let custom = memo(move || settings().with(|s| s.screen_backgrounds.get(&name).cloned()));
    dyn_view(move || {
        let mode = position.get();
        if mode == "panorama" {
            let screens = anti_webui::shell::prelude::outputs();
            if let Some(here) = screens.iter().find(|o| o.name == screen) {
                let mut left = here.position.x;
                let mut top = here.position.y;
                let mut right = left + here.logical_size.width;
                let mut bottom = top + here.logical_size.height;
                for o in &screens {
                    left = left.min(o.position.x);
                    top = top.min(o.position.y);
                    right = right.max(o.position.x + o.logical_size.width);
                    bottom = bottom.max(o.position.y + o.logical_size.height);
                }
                return img(source)
                    .absolute()
                    .left((left - here.position.x) as f32)
                    .top((top - here.position.y) as f32)
                    .w((right - left) as f32)
                    .h((bottom - top) as f32)
                    .object_fit(ObjectFit::Cover)
                    .into_view();
            }
        }
        let custom = custom.get().unwrap_or_default();
        let path = custom["picture"].as_str().unwrap_or_default().to_owned();
        let folder = custom["folder"].as_str().unwrap_or_default().to_owned();
        let current = signal(path);
        if !folder.is_empty() {
            let minutes = custom["minutes"].as_u64().unwrap_or(10).clamp(1, 1440);
            screen_turn(current, folder, Duration::from_secs(minutes * 60));
        }
        let source = move || {
            current.with(|p| {
                if p.is_empty() {
                    self::source()
                } else {
                    resolve(p)
                }
            })
        };
        let picture = move || img(source).absolute().inset(0.0).size_full();
        match mode.as_str() {
            // Tile and center keep the picture's own size; tiles start at the top left.
            "tile" => div()
                .absolute()
                .inset(0.0)
                .bg_repeat(BackgroundRepeat::Repeat)
                .bg_size(BackgroundSize::Auto)
                .bg_position(px(0.0), px(0.0))
                .dyn_style(move |s| s.bg_image(source()))
                .into_view(),
            "center" => picture().object_fit(ObjectFit::None).into_view(),
            "fit" => picture().object_fit(ObjectFit::Contain).into_view(),
            "stretch" => picture().object_fit(ObjectFit::Fill).into_view(),
            _ => picture().object_fit(ObjectFit::Cover).into_view(),
        }
    })
}

fn screen_turn(current: Signal<String>, folder: String, every: Duration) {
    let read = folder.clone();
    let previous = current.get_untracked();
    let owner = Owner::current();
    off_thread_in(
        owner,
        move || choose(pictures(&read), &previous, false, 0),
        move |next| {
            if current.is_alive()
                && let Some(path) = next
            {
                current.set(path);
            }
        },
    );
    set_timeout(every, move || screen_turn(current, folder, every));
}

// ----- the slide show --------------------------------------------------------------------------

thread_local! {
    /// The root of the slide show, once it is started: the readings of its folder end there.
    static SLIDESHOW: Cell<Option<Owner>> = const { Cell::new(None) };
}

/// Starts the slide show: while a folder is chosen, its pictures become the wallpaper in turn,
/// every few minutes, in name order or shuffled. The folder is read again at each change, so
/// pictures added to it join the show. Starting a show, or changing its folder, shows a picture
/// of it at once. Call it once, from the shell's root.
pub fn install_slideshow() {
    if SLIDESHOW.with(|s| s.get()).is_some() {
        return;
    }
    create_root(|| {
        SLIDESHOW.with(|s| s.set(Owner::current()));
        let folder = memo(|| settings().with(|s| s.slideshow_folder.clone()));
        let minutes = memo(|| settings().with(|s| s.slideshow_minutes.max(1)));
        // A new folder or a new interval starts the turns again; a new folder shows at once.
        let turn: std::rc::Rc<Cell<Option<Timeout>>> = std::rc::Rc::default();
        // The folder of the show when the shell starts: its picture is already the wallpaper.
        let shown_folder = std::rc::Rc::new(std::cell::RefCell::new(untrack(|| folder.get())));
        effect(move || {
            let now = folder.get();
            let every = Duration::from_secs(minutes.get() as u64 * 60);
            if let Some(t) = turn.take() {
                t.cancel();
            }
            if now.is_empty() {
                shown_folder.borrow_mut().clear();
                return;
            }
            if *shown_folder.borrow() != now {
                *shown_folder.borrow_mut() = now.clone();
                next();
            }
            schedule(turn.clone(), every);
        });
    });
}

/// The next turn, `every` from now, and the one after it.
fn schedule(turn: std::rc::Rc<Cell<Option<Timeout>>>, every: Duration) {
    let again = turn.clone();
    turn.set(Some(set_timeout(every, move || {
        next();
        schedule(again, every);
    })));
}

/// Shows the next picture of the show soon: the folder is read on a worker.
pub fn next() {
    let Some(root) = SLIDESHOW.with(|s| s.get()) else {
        return;
    };
    let (folder, shuffle, current) = untrack(|| {
        settings().with(|s| {
            (
                s.slideshow_folder.clone(),
                s.slideshow_shuffle,
                s.wallpaper.clone(),
            )
        })
    });
    if folder.is_empty() {
        return;
    }
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as usize ^ d.as_secs() as usize);
    let read = folder.clone();
    off_thread_in(
        Some(root),
        move || choose(pictures(&read), &current, shuffle, seed),
        move |chosen| {
            // The folder changed meanwhile: its own reading shows its picture.
            let still = untrack(|| settings().with(|s| s.slideshow_folder == folder));
            if let Some(chosen) = chosen.filter(|_| still) {
                change(|s| s.wallpaper = chosen);
            }
        },
    );
}

/// The pictures of a folder, in name order. On a worker only.
pub(crate) fn pictures(folder: &str) -> Vec<String> {
    let mut pictures: Vec<String> = std::fs::read_dir(folder)
        .map(|dir| {
            dir.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| SLIDE_SUFFIXES.contains(&e.to_lowercase().as_str()))
                })
                .map(|p| p.to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    pictures.sort();
    pictures
}

/// The picture after `current` in `pictures` (name order), or, shuffled, any other one: `seed`
/// picks it.
pub(crate) fn choose(
    mut pictures: Vec<String>,
    current: &str,
    shuffle: bool,
    seed: usize,
) -> Option<String> {
    if pictures.is_empty() {
        return None;
    }
    let at = pictures.iter().position(|p| p == current);
    let index = if shuffle && pictures.len() > 1 {
        // Any other picture than the one showing.
        let pick = seed % (pictures.len() - 1);
        match at {
            Some(i) if pick >= i => pick + 1,
            _ => pick,
        }
    } else {
        at.map_or(0, |i| (i + 1) % pictures.len())
    };
    Some(pictures.swap_remove(index))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Vec<String> {
        ["a.jpg", "b.jpg", "c.jpg"].map(String::from).to_vec()
    }

    #[test]
    fn in_order_the_next_one_comes_and_turns_round() {
        assert_eq!(choose(list(), "a.jpg", false, 0).as_deref(), Some("b.jpg"));
        assert_eq!(choose(list(), "c.jpg", false, 0).as_deref(), Some("a.jpg"));
        assert_eq!(choose(list(), "x.jpg", false, 0).as_deref(), Some("a.jpg"));
        assert_eq!(choose(Vec::new(), "a.jpg", false, 0), None);
    }

    #[test]
    fn shuffled_the_one_showing_never_comes_again() {
        for seed in 0..10 {
            assert_ne!(
                choose(list(), "b.jpg", true, seed).as_deref(),
                Some("b.jpg")
            );
        }
        let one = vec!["a.jpg".to_owned()];
        assert_eq!(choose(one, "a.jpg", true, 3).as_deref(), Some("a.jpg"));
    }
}
