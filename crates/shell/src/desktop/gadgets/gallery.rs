use super::*;
use serde_json::{Value, json};
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tile {
    key: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub help: &'static str,
    pub action: Option<&'static str>,
    right: u16,
    top: u16,
    height: u16,
}

pub(crate) const TILES: [Tile; 8] = [
    Tile {
        key: "calendar",
        title: "Calendar",
        icon: "calendar",
        help: "Browse months and return to today.",
        action: None,
        right: 222,
        top: 20,
        height: 290,
    },
    Tile {
        key: "disk",
        title: "Disk space",
        icon: "computer",
        help: "Available space on mounted disks.",
        action: None,
        right: 222,
        top: 325,
        height: 128,
    },
    Tile {
        key: "network",
        title: "Network",
        icon: "network",
        help: "Download and upload speeds.",
        action: None,
        right: 222,
        top: 468,
        height: 82,
    },
    Tile {
        key: "music",
        title: "Now playing",
        icon: "music",
        help: "Track and artist from your media player.",
        action: None,
        right: 222,
        top: 565,
        height: 106,
    },
    Tile {
        key: "photos",
        title: "Photos",
        icon: "pictures",
        help: "Enter a folder path. Show a new picture every 30 seconds.",
        action: Some("Apply"),
        right: 490,
        top: 20,
        height: 182,
    },
    Tile {
        key: "timer",
        title: "Countdown",
        icon: "run",
        help: "Enter a duration in minutes, from 1 to 10,080.",
        action: Some("Start"),
        right: 490,
        top: 217,
        height: 96,
    },
    Tile {
        key: "weather",
        title: "Weather",
        icon: "network-wireless",
        help: "Enter latitude, longitude. Open-Meteo receives these coordinates every 30 minutes.",
        action: Some("Apply"),
        right: 490,
        top: 328,
        height: 115,
    },
    Tile {
        key: "feed",
        title: "Headlines",
        icon: "documents",
        help: "Enter an HTTPS address for an RSS or Atom feed. Refresh every 15 minutes.",
        action: Some("Apply"),
        right: 490,
        top: 458,
        height: 180,
    },
];

impl Tile {
    fn data<T>(self, f: impl FnOnce(&Value) -> T) -> T {
        settings().with(|s| f(s.gadgets.get(self.key).unwrap_or(&Value::Null)))
    }
    fn edit(self, f: impl FnOnce(&mut Value)) {
        change(|s| {
            let item = s.gadgets.entry(self.key).or_insert(Value::Null);
            if !item.is_object() {
                *item = json!({});
            }
            f(item);
        })
    }
    pub fn enabled(self) -> bool {
        self.data(|v| v["enabled"] == true)
    }
    pub fn set_enabled(self, on: bool) {
        self.edit(|v| v["enabled"] = json!(on));
    }
    pub fn value(self) -> String {
        self.data(|v| v["value"].as_str().unwrap_or_default().into())
    }
    pub fn configure(self, input: &str) -> Result<(), &'static str> {
        let mut deadline = 0;
        match self.key {
            "timer" => {
                let minutes = input
                    .parse::<i64>()
                    .ok()
                    .filter(|v| (1..=10080).contains(v))
                    .ok_or("Enter 1 to 10,080 minutes.")?;
                deadline = local_time(Every::Second).unix + 60 * minutes;
            }
            "weather" if coordinates(input).is_none() => {
                return Err("Use decimal degrees, for example 48.86, 2.35.");
            }
            "feed" if !input.starts_with("https://") || input.len() <= 8 => {
                return Err("Enter an HTTPS feed address.");
            }
            "photos" if !std::path::Path::new(input).is_absolute() => {
                return Err("Enter the full path of a folder.");
            }
            _ => {}
        }
        self.edit(|v| {
            v["value"] = json!(input);
            v["enabled"] = json!(true);
            if deadline > 0 {
                v["deadline"] = json!(deadline);
            }
        });
        Ok(())
    }
    pub(super) fn place(self) -> Place {
        self.data(|v| Place {
            right: v["right"].as_f64().unwrap_or(self.right as f64) as f32,
            top: v["top"].as_f64().unwrap_or(self.top as f64) as f32,
        })
    }
    pub(super) fn move_to(self, p: Place) {
        self.edit(|v| {
            v["right"] = json!(p.right);
            v["top"] = json!(p.top);
        });
    }
}

pub(super) fn view(area: Signal<(f32, f32)>) -> impl IntoView {
    fragment(TILES.map(|tile| {
        show(
            move || tile.enabled() && !crate::dialogs::desktop_covered(),
            move || {
                let input = memo(move || tile.value());
                frame(
                    Gadget::Tile(tile),
                    area,
                    (252.0, tile.height as f32),
                    Vec::new(),
                    div()
                        .size_full()
                        .child(dyn_view(move || card(tile, input.get()))),
                )
            },
        )
    }))
}

fn card(tile: Tile, input: String) -> Div {
    if tile.key == "calendar" {
        return crate::status::month_view(false);
    }
    let mut body = div()
        .size_full()
        .rounded(10.0_f32)
        .overflow_clip()
        .bg(rgba(0x102335e6))
        .flex()
        .flex_col()
        .p(12.0_f32)
        .gap(8.0_f32)
        .text_color(Color::WHITE)
        .font_family(font())
        .text_size(14.0_f32)
        .child(
            div()
                .flex()
                .flex_row()
                .gap(9.0_f32)
                .items_center()
                .font_weight(FontWeight::BOLD)
                .child(crate::ui::desktop_icon(tile.icon, 20.0))
                .child(tile.title),
        );
    if input.is_empty() && tile.action.is_some() {
        return body.child("Set up in Desktop Gadgets.");
    }
    match tile.key {
        "disk" => {
            let stats = system_every(Duration::from_secs(5));
            body = body.child(text(move || {
                let disks = stats.disks();
                if disks.is_empty() {
                    return "No disk readings".into();
                }
                disks
                    .iter()
                    .take(4)
                    .map(|d| {
                        format!(
                            "{}  ·  {:.1} GiB free",
                            d.mount,
                            d.available as f64 / 1073741824.0
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }));
        }
        "network" => {
            let label = crate::status::rate_label();
            body = body.child(text(move || label.get()));
        }
        "music" => {
            body = body.child(text(|| {
                let players = media().players();
                players
                    .iter()
                    .find(|p| p.status == PlaybackStatus::Playing)
                    .or(players.first())
                    .map(|p| {
                        format!(
                            "{}\n{}",
                            if p.title.is_empty() {
                                &p.identity
                            } else {
                                &p.title
                            },
                            p.artists.join(", ")
                        )
                    })
                    .unwrap_or_else(|| "No player open".into())
            }))
        }
        "timer" => {
            body = body.child(
                text(move || {
                    let end = tile.data(|v| v["deadline"].as_i64().unwrap_or_default());
                    let left = end - local_time(Every::Second).unix;
                    if left <= 0 {
                        "Time is up".into()
                    } else {
                        format!("{:02}:{:02}:{:02}", left / 3600, left / 60 % 60, left % 60)
                    }
                })
                .text_size(25.0_f32),
            )
        }
        "photos" => {
            let picture = signal(String::new());
            next_picture(input.clone(), picture);
            crate::background::every(Duration::from_secs(30), move || {
                next_picture(input.clone(), picture)
            });
            body = body.child(dyn_view(move || {
                let path = picture.get();
                if path.is_empty() {
                    return div().child("No pictures found.");
                }
                div().child(img(path).w(228.0).h(130.0).object_fit(ObjectFit::Contain))
            }));
        }
        "weather" | "feed" => {
            let label = signal("Updating…".to_owned());
            refresh(tile, input.clone(), label);
            let seconds = if tile.key == "weather" { 1800 } else { 900 };
            crate::background::every(Duration::from_secs(seconds), move || {
                refresh(tile, input.clone(), label)
            });
            body = body.child(text(move || label.get()));
        }
        _ => {}
    }
    body
}

fn next_picture(folder: String, current: Signal<String>) {
    let previous = current.get_untracked();
    let path = folder;
    crate::background::off_thread(
        move || {
            use crate::desktop::wallpaper::{choose, pictures};
            choose(pictures(&path), &previous, false, 0)
        },
        move |next| {
            if current.is_alive() {
                current.set_if_changed(next.unwrap_or_default());
            }
        },
    );
}

fn coordinates(input: &str) -> Option<(f64, f64)> {
    let (a, b) = input.split_once(',')?;
    let lat = a.trim().parse::<f64>().ok()?;
    let lon = b.trim().parse::<f64>().ok()?;
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
}

fn refresh(tile: Tile, input: String, label: Signal<String>) {
    let weather = tile.key == "weather";
    let query = input;
    crate::background::off_thread(
        move || fetch(weather, &query),
        move |result| {
            if !label.is_alive() {
                return;
            }
            label.set_if_changed(
                result.unwrap_or_else(|| "Cannot update. Check Desktop Gadgets.".into()),
            );
        },
    );
}

fn fetch(weather: bool, input: &str) -> Option<String> {
    let url = if weather {
        let (lat, lon) = coordinates(input)?;
        format!(
            "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,wind_speed_10m,precipitation"
        )
    } else {
        input.to_owned()
    };
    let out = Command::new("curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-filesize",
            "1048576",
            "--max-time",
            "10",
            "--",
            &url,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    if !weather {
        return headlines(std::str::from_utf8(&out.stdout).ok()?);
    }
    let data: Value = serde_json::from_slice(&out.stdout).ok()?;
    let now = &data["current"];
    Some(format!(
        "{:.1} °C  ·  {:.1} mm\nWind {:.0} km/h\nOpen-Meteo",
        now["temperature_2m"].as_f64()?,
        now["precipitation"].as_f64()?,
        now["wind_speed_10m"].as_f64()?
    ))
}

fn headlines(xml: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let titles = doc
        .descendants()
        .filter(|n| matches!(n.tag_name().name(), "item" | "entry"))
        .filter_map(|n| {
            n.children()
                .find(|child| child.tag_name().name() == "title")?
                .text()
        })
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .take(3)
        .map(|s| s.chars().take(50).collect::<String>())
        .collect::<Vec<_>>();
    (!titles.is_empty()).then(|| titles.join("\n\n"))
}
