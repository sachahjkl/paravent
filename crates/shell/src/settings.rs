//! What the Control Panel changes, kept in `~/.config/shojiwm/settings.json`: beside the
//! installed configuration, which an update replaces, so the settings survive it. The keys and
//! their defaults are the QML shell's (`shell/Settings.qml`), so both read the same file while
//! the shell moves over. The file is watched: editing it by hand works too.
//!
//! The light or dark choice is not kept here: it is the system's own preference (dconf's
//! `color-scheme`), which the programs read as well ([`dark`], [`set_dark`]).

use anti_webui::prelude::*;
use serde_json::{Map, Value, json};
use std::cell::Cell;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

pub mod appearance;
pub mod motion;
use appearance::{Choices, Look, Part, resolved};
use motion::{Preset, Profile};

/// A place on the desktop, from the right and top edges of the screen less the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub right: f32,
    pub top: f32,
}

/// One of the Additional Clocks.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtraClock {
    /// An IANA zone, as `America/New_York`.
    pub zone: String,
    pub label: String,
}

pub const TILING_GAP_DEFAULT: u32 = 4;
pub const TILING_GAP_MAX: u32 = 64;

/// Title background, rules, title text and client frame, in that order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TilingColors {
    pub focus: [String; 4],
    pub selected: [String; 4],
    pub inactive: [String; 4],
    pub urgent: [String; 4],
}

impl Default for TilingColors {
    fn default() -> Self {
        Self {
            focus: ["#285577", "#4c7899", "#ffffff", "#285577"].map(String::from),
            selected: ["#5f676a", "#333333", "#ffffff", "#5f676a"].map(String::from),
            inactive: ["#222222", "#333333", "#888888", "#222222"].map(String::from),
            urgent: ["#900000", "#2f343a", "#ffffff", "#900000"].map(String::from),
        }
    }
}

impl TilingColors {
    pub fn parse_color(value: &str) -> Option<String> {
        let hex = value.strip_prefix('#')?;
        (hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| value.to_ascii_lowercase())
    }

    fn from_json(value: &Value) -> Self {
        let mut colors = Self::default();
        for (key, slots) in [
            ("focus", &mut colors.focus),
            ("selected", &mut colors.selected),
            ("inactive", &mut colors.inactive),
            ("urgent", &mut colors.urgent),
        ] {
            if let Some(values) = value[key].as_array() {
                for (slot, value) in slots.iter_mut().zip(values) {
                    if let Some(color) = value.as_str().and_then(Self::parse_color) {
                        *slot = color;
                    }
                }
            }
        }
        colors
    }

    pub fn to_json(&self) -> Value {
        json!({
            "focus": self.focus,
            "selected": self.selected,
            "inactive": self.inactive,
            "urgent": self.urgent,
        })
    }
}

/// Every setting of the shell. The field names are the file's keys in snake_case.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Absolute paths; "" for the built-in picture. For the lock screen, "" is the desktop's
    /// picture and "builtin" the built-in one.
    pub wallpaper: String,
    pub screen_backgrounds: Map<String, Value>,
    pub night_light: String,
    pub night_strength: i64,
    pub lock_background: String,
    pub user_picture: String,
    pub combine_windows: bool,
    /// Taskbar buttons show the icon alone, as Windows 7's "hide labels".
    pub taskbar_compact: bool,
    pub raise_on_drag: bool,
    pub folder_menu: bool,
    pub pinned_folders: Vec<String>,
    /// The blur behind the glass: 0 for none, up to 4.
    pub glass_blur: i64,
    /// The square variant of Aero.
    pub square_corners: bool,
    /// Any window dropped on another's caption joins it as a tab.
    pub tabs_everywhere: bool,
    /// New windows of a terminal that asks for tabs (the compositor's TABBED_PROGRAMS) open as
    /// tabs of its window used last, and its windows can be dropped on each other as tabs.
    pub terminal_tabs: bool,
    pub quick_look: bool,
    pub recycle_view: bool,
    pub file_search: bool,
    pub transfers: bool,
    pub bluetooth_files: bool,
    pub usb_panel: bool,
    pub power_panel: bool,
    pub show_battery_percentage: bool,
    pub network_rates: bool,
    pub indicators: bool,
    pub locate_pointer: bool,
    pub sound_scheme: String,
    pub privacy_panel: bool,
    pub media_controls: bool,
    pub snap_corners: bool,
    pub snap_columns: i64,
    pub snap_suggestions: bool,
    pub column_weights: [u8; 5],
    pub shake_window: bool,
    pub window_effects: bool,
    pub flip_3d: bool,
    pub alt_tab_current_workspace_only: bool,
    pub pinned_preview: bool,
    pub virtual_desktops: bool,
    pub tiling: bool,
    pub tiling_focus_follows_mouse: bool,
    pub tiling_colors: TilingColors,
    pub tiling_inner_gap: u32,
    pub tiling_outer_gap: u32,
    pub restore_session: bool,
    pub saved_session: Vec<Value>,
    pub move_between_screens: bool,
    pub theme: Look,
    pub choices: Choices,
    /// Empty to use the Modus palette, or an opaque `#rrggbb` color.
    pub modus_accent: String,
    /// The programs the desktop starts, by key (terminal, fileManager, taskManager, clipboard,
    /// screenshot, ...): command lines. A key missing or empty: the session's.
    pub programs: Map<String, Value>,
    pub input: Map<String, Value>,
    pub motion_desktop: Profile,
    pub motion_tiling: Profile,
    /// Mode and scale per screen, by connector: `{ "DP-2": { width, height, refreshRate, scale } }`.
    pub display_choices: Map<String, Value>,
    pub display_profiles: Map<String, Value>,
    pub auto_profiles: bool,
    pub projection_shortcut: bool,
    pub extra_clocks: Vec<ExtraClock>,
    pub show_cpu_meter: bool,
    pub cpu_meter_place: Place,
    pub show_clock_gadget: bool,
    pub gadgets: Map<String, Value>,
    pub clock_gadget_place: Place,
    pub slideshow_folder: String,
    pub slideshow_minutes: i64,
    pub slideshow_shuffle: bool,
    /// Files pinned to a program's jump list, by .desktop file name.
    pub jump_pins: Map<String, Value>,
    /// "computer", "userfiles", "controlpanel".
    pub desktop_system_icons: Vec<String>,
    /// "" for the plain glass, else a colour laid over it at `glass_color_strength`.
    pub glass_color: String,
    pub glass_color_strength: f64,
    /// "fill", "fit", "stretch", "tile" or "center".
    pub wallpaper_position: String,
    /// "none" or the id of one of `savers::KINDS`.
    pub screensaver: String,
    pub photo_folder: String,
    pub screensaver_minutes: i64,
    /// How many bubbles the Bubbles screen saver shows.
    pub screensaver_bubbles: i64,
    /// The Starfield screen saver's speed, 1 (slow) to 4 (warp).
    pub screensaver_star_speed: i64,
    pub taskbar_auto_hide: bool,
    /// The side of the screen the bar stands on: "bottom" or "top".
    pub taskbar_side: String,
    pub start_menu_large_icons: bool,
    pub show_frequent: bool,
    pub launcher_recent_count: i64,
    pub launcher_width: i64,
    pub launcher_height: i64,
    /// 32 to 256.
    pub desktop_icon_size: i64,
    pub show_desktop_icons: bool,
    /// "name", "size", "type" or "date".
    pub desktop_sort: String,
    /// By connector name; "" for the first screen.
    pub primary_screen: String,
    pub last_color_scheme: String,
    /// "light", "dark", or "sun": dark from sunset to sunrise (`sun.rs`).
    pub color_scheme_mode: String,
    pub desktop_auto_arrange: bool,
    pub desktop_align_to_grid: bool,
    /// Each desktop icon's place, by key: `{ screen, x, y }`.
    pub desktop_places: Map<String, Value>,
    /// "shutdown", "restart", "sleep", "hibernate", "lock" or "logoff".
    pub power_button_action: String,
    pub shutdown_dialog_action: String,
    pub peek: bool,
    /// "locale", "24h" or "12h".
    pub clock_format: String,
    pub show_date: bool,
    /// 0 for never.
    pub lock_after_minutes: i64,
    pub lock_on_suspend: bool,
    pub tray_show_all: bool,
    pub tray_shown: Vec<String>,
    pub tray_hidden: Vec<String>,
    /// .desktop file names, in order.
    pub start_pinned: Vec<String>,
    pub taskbar_pinned: Vec<String>,
    /// Keys this shell does not know, kept as they are.
    pub rest: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            wallpaper: String::new(),
            screen_backgrounds: Map::new(),
            night_light: "off".into(),
            night_strength: 2,
            lock_background: String::new(),
            user_picture: String::new(),
            combine_windows: true,
            taskbar_compact: true,
            raise_on_drag: true,
            folder_menu: true,
            pinned_folders: Vec::new(),
            glass_blur: 2,
            square_corners: false,
            tabs_everywhere: true,
            terminal_tabs: true,
            quick_look: true,
            recycle_view: true,
            file_search: true,
            transfers: true,
            bluetooth_files: false,
            usb_panel: true,
            power_panel: true,
            show_battery_percentage: true,
            network_rates: true,
            indicators: true,
            locate_pointer: false,
            sound_scheme: "off".into(),
            privacy_panel: true,
            media_controls: true,
            snap_corners: true,
            snap_columns: 3,
            snap_suggestions: false,
            column_weights: [5; 5],
            shake_window: false,
            window_effects: true,
            flip_3d: false,
            alt_tab_current_workspace_only: false,
            pinned_preview: true,
            virtual_desktops: false,
            tiling: false,
            tiling_focus_follows_mouse: true,
            tiling_colors: TilingColors::default(),
            tiling_inner_gap: TILING_GAP_DEFAULT,
            tiling_outer_gap: TILING_GAP_DEFAULT,
            restore_session: false,
            saved_session: Vec::new(),
            move_between_screens: true,
            theme: Look::Modus,
            choices: Choices::default(),
            modus_accent: String::new(),
            programs: Map::new(),
            input: Map::new(),
            motion_desktop: Profile::new(Preset::Classic),
            motion_tiling: Profile::new(Preset::Off),
            display_choices: Map::new(),
            display_profiles: Map::new(),
            auto_profiles: false,
            projection_shortcut: true,
            extra_clocks: Vec::new(),
            show_cpu_meter: true,
            cpu_meter_place: Place {
                right: 24.0,
                top: 24.0,
            },
            show_clock_gadget: true,
            gadgets: Map::new(),
            clock_gadget_place: Place {
                right: 52.0,
                top: 168.0,
            },
            slideshow_folder: String::new(),
            slideshow_minutes: 30,
            slideshow_shuffle: false,
            jump_pins: Map::new(),
            desktop_system_icons: vec!["computer".into()],
            glass_color: String::new(),
            glass_color_strength: 0.35,
            wallpaper_position: "fill".into(),
            screensaver: "none".into(),
            photo_folder: String::new(),
            screensaver_minutes: 5,
            screensaver_bubbles: 12,
            screensaver_star_speed: 2,
            taskbar_auto_hide: false,
            taskbar_side: "bottom".into(),
            start_menu_large_icons: false,
            show_frequent: true,
            launcher_recent_count: 25,
            launcher_width: 560,
            launcher_height: 520,
            desktop_icon_size: 48,
            show_desktop_icons: true,
            desktop_sort: "name".into(),
            primary_screen: String::new(),
            last_color_scheme: "default".into(),
            color_scheme_mode: "sun".into(),
            desktop_auto_arrange: false,
            desktop_align_to_grid: true,
            desktop_places: Map::new(),
            power_button_action: "shutdown".into(),
            shutdown_dialog_action: "logoff".into(),
            peek: true,
            clock_format: "locale".into(),
            show_date: true,
            lock_after_minutes: 10,
            lock_on_suspend: true,
            tray_show_all: false,
            tray_shown: Vec::new(),
            tray_hidden: Vec::new(),
            start_pinned: ["kitty.desktop", "thunar.desktop", "chromium.desktop"]
                .map(String::from)
                .to_vec(),
            taskbar_pinned: ["thunar.desktop", "chromium.desktop", "kitty.desktop"]
                .map(String::from)
                .to_vec(),
            rest: Map::new(),
        }
    }
}

/// The keys of the file this shell reads, in its order.
const KEYS: &[&str] = &[
    "wallpaper",
    "screenBackgrounds",
    "nightLight",
    "nightStrength",
    "lockBackground",
    "userPicture",
    "combineWindows",
    "taskbarCompact",
    "raiseOnDrag",
    "folderMenu",
    "pinnedFolders",
    "glassBlur",
    "squareCorners",
    "tabsEverywhere",
    "terminalTabs",
    "quickLook",
    "recycleView",
    "fileSearch",
    "transfers",
    "bluetoothFiles",
    "usbPanel",
    "powerPanel",
    "showBatteryPercentage",
    "networkRates",
    "indicators",
    "locatePointer",
    "soundScheme",
    "privacyPanel",
    "mediaControls",
    "snapCorners",
    "snapColumns",
    "snapSuggestions",
    "columnWeights",
    "shakeWindow",
    "windowEffects",
    "flip3D",
    "altTabCurrentWorkspaceOnly",
    "pinnedPreview",
    "virtualDesktops",
    "tiling",
    "tilingFocusFollowsMouse",
    "tilingColors",
    "tilingInnerGap",
    "tilingOuterGap",
    "restoreSession",
    "savedSession",
    "moveBetweenScreens",
    "theme",
    "appearance",
    "modusAccent",
    "programs",
    "input",
    "animationSpeed",
    "motionDesktop",
    "motionTiling",
    "displayChoices",
    "displayProfiles",
    "autoProfiles",
    "projectionShortcut",
    "extraClocks",
    "showCpuMeter",
    "cpuMeterPlace",
    "showClockGadget",
    "gadgets",
    "clockGadgetPlace",
    "slideshowFolder",
    "slideshowMinutes",
    "slideshowShuffle",
    "jumpPins",
    "desktopSystemIcons",
    "glassColor",
    "glassColorStrength",
    "wallpaperPosition",
    "screensaver",
    "photoFolder",
    "screensaverMinutes",
    "screensaverBubbles",
    "screensaverStarSpeed",
    "taskbarAutoHide",
    "taskbarSide",
    "startMenuLargeIcons",
    "showFrequent",
    "launcherRecentCount",
    "launcherWidth",
    "launcherHeight",
    "desktopIconSize",
    "showDesktopIcons",
    "desktopSort",
    "primaryScreen",
    "lastColorScheme",
    "colorSchemeMode",
    "desktopAutoArrange",
    "desktopAlignToGrid",
    "desktopPlaces",
    "powerButtonAction",
    "shutdownDialogAction",
    "peek",
    "clockFormat",
    "showDate",
    "lockAfterMinutes",
    "lockOnSuspend",
    "trayShowAll",
    "trayShown",
    "trayHidden",
    "startPinned",
    "taskbarPinned",
];

fn strings(v: &Value) -> Option<Vec<String>> {
    v.as_array().map(|list| {
        list.iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect()
    })
}

fn place(v: &Value) -> Option<Place> {
    Some(Place {
        right: v.get("right")?.as_f64()? as f32,
        top: v.get("top")?.as_f64()? as f32,
    })
}

fn tiling_gap(value: &Value) -> Option<u32> {
    if let Some(gap) = value.as_i64() {
        return Some(gap.clamp(0, i64::from(TILING_GAP_MAX)) as u32);
    }
    value.as_u64().map(|_| TILING_GAP_MAX)
}

impl Settings {
    pub(crate) fn preferred_primary_screen(&self) -> String {
        if self.primary_screen.is_empty() {
            std::env::var("PARAVENT_PRIMARY_SCREEN").unwrap_or_default()
        } else {
            self.primary_screen.clone()
        }
    }

    /// What is in the file over the defaults: a key that is missing or of the wrong type keeps
    /// its default.
    pub fn from_json(v: &Value) -> Self {
        let mut s = Self::default();
        let Some(obj) = v.as_object() else {
            return s;
        };
        let st = |k: &str| obj.get(k).and_then(Value::as_str).map(String::from);
        let b = |k: &str| obj.get(k).and_then(Value::as_bool);
        let i = |k: &str| obj.get(k).and_then(Value::as_i64);
        let f = |k: &str| obj.get(k).and_then(Value::as_f64);
        let m = |k: &str| obj.get(k).and_then(Value::as_object).cloned();
        let l = |k: &str| obj.get(k).and_then(strings);
        macro_rules! set {
            ($field:ident, $get:expr) => {
                if let Some(value) = $get {
                    s.$field = value;
                }
            };
        }
        set!(wallpaper, st("wallpaper"));
        set!(screen_backgrounds, m("screenBackgrounds"));
        set!(night_light, st("nightLight"));
        set!(night_strength, i("nightStrength").map(|v| v.clamp(1, 3)));
        set!(lock_background, st("lockBackground"));
        set!(user_picture, st("userPicture"));
        set!(combine_windows, b("combineWindows"));
        set!(taskbar_compact, b("taskbarCompact"));
        set!(raise_on_drag, b("raiseOnDrag"));
        set!(folder_menu, b("folderMenu"));
        set!(pinned_folders, l("pinnedFolders"));
        set!(glass_blur, i("glassBlur"));
        set!(square_corners, b("squareCorners"));
        set!(tabs_everywhere, b("tabsEverywhere"));
        set!(terminal_tabs, b("terminalTabs"));
        set!(quick_look, b("quickLook"));
        set!(recycle_view, b("recycleView"));
        set!(file_search, b("fileSearch"));
        set!(transfers, b("transfers"));
        set!(bluetooth_files, b("bluetoothFiles"));
        set!(usb_panel, b("usbPanel"));
        set!(power_panel, b("powerPanel"));
        set!(show_battery_percentage, b("showBatteryPercentage"));
        set!(network_rates, b("networkRates"));
        set!(indicators, b("indicators"));
        set!(locate_pointer, b("locatePointer"));
        set!(sound_scheme, st("soundScheme"));
        set!(privacy_panel, b("privacyPanel"));
        set!(media_controls, b("mediaControls"));
        set!(snap_corners, b("snapCorners"));
        set!(snap_suggestions, b("snapSuggestions"));
        set!(
            snap_columns,
            i("snapColumns").filter(|n| matches!(*n, 0 | 2..=5))
        );
        if let Some(weights) = obj.get("columnWeights").and_then(Value::as_array) {
            for (slot, weight) in s.column_weights.iter_mut().zip(weights) {
                if let Some(n @ 1..=10) = weight.as_u64() {
                    *slot = n as u8;
                }
            }
        }
        set!(shake_window, b("shakeWindow"));
        set!(window_effects, b("windowEffects"));
        set!(flip_3d, b("flip3D"));
        set!(
            alt_tab_current_workspace_only,
            b("altTabCurrentWorkspaceOnly")
        );
        set!(pinned_preview, b("pinnedPreview"));
        set!(virtual_desktops, b("virtualDesktops"));
        s.apply_tiling(b("tiling").unwrap_or_default());
        set!(tiling_focus_follows_mouse, b("tilingFocusFollowsMouse"));
        set!(
            tiling_colors,
            obj.get("tilingColors").map(TilingColors::from_json)
        );
        set!(
            tiling_inner_gap,
            obj.get("tilingInnerGap").and_then(tiling_gap)
        );
        set!(
            tiling_outer_gap,
            obj.get("tilingOuterGap").and_then(tiling_gap)
        );
        set!(restore_session, b("restoreSession"));
        if let Some(items) = obj.get("savedSession").and_then(Value::as_array) {
            s.saved_session = items.iter().take(32).cloned().collect();
        }
        set!(move_between_screens, b("moveBetweenScreens"));
        s.theme = Look::parse(&v["theme"]).unwrap_or_default();
        s.choices = Choices::from_json(&v["appearance"]);
        set!(
            modus_accent,
            v["modusAccent"]
                .as_str()
                .and_then(TilingColors::parse_color)
        );
        set!(programs, m("programs"));
        set!(input, m("input"));
        s.motion_desktop = Profile::from_json(&v["motionDesktop"], Preset::Classic);
        s.motion_desktop.speed = f("animationSpeed").map_or(1.0, motion::speed);
        s.motion_tiling = Profile::from_json(&v["motionTiling"], Preset::Off);
        set!(display_choices, m("displayChoices"));
        set!(display_profiles, m("displayProfiles"));
        set!(auto_profiles, b("autoProfiles"));
        set!(projection_shortcut, b("projectionShortcut"));
        if let Some(list) = obj.get("extraClocks").and_then(Value::as_array) {
            s.extra_clocks = list
                .iter()
                .filter_map(|c| {
                    Some(ExtraClock {
                        zone: c.get("zone")?.as_str()?.into(),
                        label: c.get("label").and_then(Value::as_str).unwrap_or("").into(),
                    })
                })
                .collect();
        }
        set!(show_cpu_meter, b("showCpuMeter"));
        set!(cpu_meter_place, obj.get("cpuMeterPlace").and_then(place));
        set!(show_clock_gadget, b("showClockGadget"));
        set!(gadgets, m("gadgets"));
        set!(
            clock_gadget_place,
            obj.get("clockGadgetPlace").and_then(place)
        );
        set!(slideshow_folder, st("slideshowFolder"));
        set!(slideshow_minutes, i("slideshowMinutes"));
        set!(slideshow_shuffle, b("slideshowShuffle"));
        set!(jump_pins, m("jumpPins"));
        set!(desktop_system_icons, l("desktopSystemIcons"));
        set!(glass_color, st("glassColor"));
        set!(glass_color_strength, f("glassColorStrength"));
        set!(wallpaper_position, st("wallpaperPosition"));
        set!(screensaver, st("screensaver"));
        set!(photo_folder, st("photoFolder"));
        set!(screensaver_minutes, i("screensaverMinutes"));
        set!(screensaver_bubbles, i("screensaverBubbles"));
        set!(screensaver_star_speed, i("screensaverStarSpeed"));
        set!(taskbar_auto_hide, b("taskbarAutoHide"));
        set!(taskbar_side, st("taskbarSide"));
        set!(start_menu_large_icons, b("startMenuLargeIcons"));
        set!(show_frequent, b("showFrequent"));
        set!(launcher_recent_count, i("launcherRecentCount"));
        set!(launcher_width, i("launcherWidth"));
        set!(launcher_height, i("launcherHeight"));
        set!(desktop_icon_size, i("desktopIconSize"));
        set!(show_desktop_icons, b("showDesktopIcons"));
        set!(desktop_sort, st("desktopSort"));
        set!(primary_screen, st("primaryScreen"));
        set!(last_color_scheme, st("lastColorScheme"));
        set!(color_scheme_mode, st("colorSchemeMode"));
        set!(desktop_auto_arrange, b("desktopAutoArrange"));
        set!(desktop_align_to_grid, b("desktopAlignToGrid"));
        set!(desktop_places, m("desktopPlaces"));
        set!(power_button_action, st("powerButtonAction"));
        set!(shutdown_dialog_action, st("shutdownDialogAction"));
        set!(peek, b("peek"));
        set!(clock_format, st("clockFormat"));
        set!(show_date, b("showDate"));
        set!(lock_after_minutes, i("lockAfterMinutes"));
        set!(lock_on_suspend, b("lockOnSuspend"));
        set!(tray_show_all, b("trayShowAll"));
        set!(tray_shown, l("trayShown"));
        set!(tray_hidden, l("trayHidden"));
        set!(start_pinned, l("startPinned"));
        set!(taskbar_pinned, l("taskbarPinned"));
        s.rest = obj
            .iter()
            .filter(|(k, _)| !KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        s
    }

    pub fn to_json(&self) -> Value {
        let place = |p: &Place| json!({ "right": p.right, "top": p.top });
        let mut tiling_motion = self.motion_tiling.to_json();
        tiling_motion["speed"] = json!(self.motion_tiling.speed);
        let mut v = json!({
            "wallpaper": self.wallpaper,
            "screenBackgrounds": self.screen_backgrounds,
            "nightLight": self.night_light,
            "nightStrength": self.night_strength,
            "lockBackground": self.lock_background,
            "userPicture": self.user_picture,
            "combineWindows": self.combine_windows,
            "taskbarCompact": self.taskbar_compact,
            "raiseOnDrag": self.raise_on_drag,
            "folderMenu": self.folder_menu,
            "pinnedFolders": self.pinned_folders,
            "glassBlur": self.glass_blur,
            "squareCorners": self.square_corners,
            "tabsEverywhere": self.tabs_everywhere,
            "terminalTabs": self.terminal_tabs,
            "quickLook": self.quick_look,
            "recycleView": self.recycle_view,
            "fileSearch": self.file_search,
            "transfers": self.transfers,
            "bluetoothFiles": self.bluetooth_files,
            "usbPanel": self.usb_panel,
            "powerPanel": self.power_panel,
            "showBatteryPercentage": self.show_battery_percentage,
            "networkRates": self.network_rates,
            "indicators": self.indicators,
            "locatePointer": self.locate_pointer,
            "soundScheme": self.sound_scheme,
            "privacyPanel": self.privacy_panel,
            "mediaControls": self.media_controls,
            "snapCorners": self.snap_corners,
            "snapColumns": self.snap_columns,
            "snapSuggestions": self.snap_suggestions,
            "columnWeights": self.column_weights,
            "shakeWindow": self.shake_window,
            "windowEffects": self.window_effects,
            "flip3D": self.flip_3d,
            "altTabCurrentWorkspaceOnly": self.alt_tab_current_workspace_only,
            "pinnedPreview": self.pinned_preview,
            "virtualDesktops": self.virtual_desktops,
            "tiling": self.tiling,
            "tilingFocusFollowsMouse": self.tiling_focus_follows_mouse,
            "tilingColors": self.tiling_colors.to_json(),
            "tilingInnerGap": self.tiling_inner_gap,
            "tilingOuterGap": self.tiling_outer_gap,
            "restoreSession": self.restore_session,
            "savedSession": self.saved_session,
            "moveBetweenScreens": self.move_between_screens,
            "theme": self.theme.key(),
            "appearance": self.choices.to_json(),
            "modusAccent": self.modus_accent,
            "programs": self.programs,
            "input": self.input,
            "animationSpeed": self.motion_desktop.speed,
            "motionDesktop": self.motion_desktop.to_json(),
            "motionTiling": tiling_motion,
            "displayChoices": self.display_choices,
            "displayProfiles": self.display_profiles,
            "autoProfiles": self.auto_profiles,
            "projectionShortcut": self.projection_shortcut,
            "extraClocks": self.extra_clocks.iter()
                .map(|c| json!({ "zone": c.zone, "label": c.label }))
                .collect::<Vec<_>>(),
            "showCpuMeter": self.show_cpu_meter,
            "cpuMeterPlace": place(&self.cpu_meter_place),
            "showClockGadget": self.show_clock_gadget,
            "gadgets": self.gadgets,
            "clockGadgetPlace": place(&self.clock_gadget_place),
            "slideshowFolder": self.slideshow_folder,
            "slideshowMinutes": self.slideshow_minutes,
            "slideshowShuffle": self.slideshow_shuffle,
            "jumpPins": self.jump_pins,
            "desktopSystemIcons": self.desktop_system_icons,
            "glassColor": self.glass_color,
            "glassColorStrength": self.glass_color_strength,
            "wallpaperPosition": self.wallpaper_position,
            "screensaver": self.screensaver,
            "photoFolder": self.photo_folder,
            "screensaverMinutes": self.screensaver_minutes,
            "screensaverBubbles": self.screensaver_bubbles,
            "screensaverStarSpeed": self.screensaver_star_speed,
            "taskbarAutoHide": self.taskbar_auto_hide,
            "taskbarSide": self.taskbar_side,
            "startMenuLargeIcons": self.start_menu_large_icons,
            "showFrequent": self.show_frequent,
            "launcherRecentCount": self.launcher_recent_count,
            "launcherWidth": self.launcher_width,
            "launcherHeight": self.launcher_height,
            "desktopIconSize": self.desktop_icon_size,
            "showDesktopIcons": self.show_desktop_icons,
            "desktopSort": self.desktop_sort,
            "primaryScreen": self.primary_screen,
            "lastColorScheme": self.last_color_scheme,
            "colorSchemeMode": self.color_scheme_mode,
            "desktopAutoArrange": self.desktop_auto_arrange,
            "desktopAlignToGrid": self.desktop_align_to_grid,
            "desktopPlaces": self.desktop_places,
            "powerButtonAction": self.power_button_action,
            "shutdownDialogAction": self.shutdown_dialog_action,
            "peek": self.peek,
            "clockFormat": self.clock_format,
            "showDate": self.show_date,
            "lockAfterMinutes": self.lock_after_minutes,
            "lockOnSuspend": self.lock_on_suspend,
            "trayShowAll": self.tray_show_all,
            "trayShown": self.tray_shown,
            "trayHidden": self.tray_hidden,
            "startPinned": self.start_pinned,
            "taskbarPinned": self.taskbar_pinned,
        });
        if let Some(obj) = v.as_object_mut() {
            for (k, value) in &self.rest {
                obj.insert(k.clone(), value.clone());
            }
        }
        v
    }

    /// `list` without `id`, and with it at the end when `on` (Settings.qml's `withMember`).
    pub fn with_member(list: &[String], id: &str, on: bool) -> Vec<String> {
        let mut next: Vec<String> = list.iter().filter(|x| *x != id).cloned().collect();
        if on {
            next.push(id.to_owned());
        }
        next
    }

    fn apply_tiling(&mut self, tiling: bool) {
        self.tiling = tiling;
        self.virtual_desktops |= tiling;
    }
}

/// `$XDG_CONFIG_HOME/shojiwm/settings.json`.
pub fn path() -> PathBuf {
    config_home().join("shojiwm").join("settings.json")
}

pub fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

// ----- the file, kept by a worker ---------------------------------------------------------------
//
// One thread, the keeper, owns the file: it reads it, writes it and watches it. The UI thread
// never touches the disk: it sends each new value to the keeper ([`Request::Save`]), and the
// keeper sends back what the file says when another program changes it ([`Request::Listen`]).

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn load(path: &Path) -> Option<Settings> {
    let text = std::fs::read_to_string(path).ok()?;
    let value = serde_json::from_str::<Value>(&text).ok()?;
    Some(Settings::from_json(&value))
}

fn save(path: &Path, settings: &Settings) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text = serde_json::to_string_pretty(&settings.to_json()).unwrap_or_default();
    // Written next to it and moved over it, so that a crash never leaves half a file.
    let partial = path.with_extension("json.partial");
    if std::fs::write(&partial, text + "\n").is_ok() {
        let _ = std::fs::rename(&partial, path);
    }
}

/// Whether changes are written. Off for the greeter and for pictures of the shell.
static SAVING: AtomicBool = AtomicBool::new(true);

/// Keeps changes from being written, for pictures of the shell (`preview`) and the greeter. Call
/// it before the first [`settings`] or [`preload`].
pub fn never_save() {
    SAVING.store(false, Ordering::Relaxed);
}

fn saving() -> bool {
    SAVING.load(Ordering::Relaxed)
}

/// How long the settings must stay still before the keeper writes them: not on each step of a
/// slider.
const SETTLE: Duration = Duration::from_millis(300);

/// What the UI thread asks of the keeper.
enum Request {
    /// The settings now: the keeper writes the last of them once they settle.
    Save(Box<Settings>),
    /// Where the keeper sends what the file says after another program changed it.
    Listen(UiSender<Settings>),
    /// The file may have changed: told by the watch thread ([`watch_file`]).
    Changed,
}

struct Keeper {
    requests: Sender<Request>,
    /// The keeper's first read of the file, until a UI thread takes it.
    first: Mutex<Receiver<Option<Settings>>>,
    /// That first read, once taken.
    loaded: OnceLock<Option<Settings>>,
}

fn keeper() -> &'static Keeper {
    static KEEPER: OnceLock<Keeper> = OnceLock::new();
    KEEPER.get_or_init(|| {
        let (requests, inbox) = channel();
        let (first_sender, first) = sync_channel(1);
        let to_keeper = requests.clone();
        std::thread::Builder::new()
            .name("settings".into())
            .spawn(move || keep_file(inbox, to_keeper, first_sender))
            .expect("the settings thread starts");
        Keeper {
            requests,
            first: Mutex::new(first),
            loaded: OnceLock::new(),
        }
    })
}

/// Starts reading the file on the keeper's thread. Call it at the start of `main`, before the
/// shell connects to the compositor: the read is then done by the time [`settings`] needs it.
pub fn preload() {
    keeper();
}

/// The keeper's thread: the first read, then the writes and the watch. `to_self` is its own inbox,
/// for the watch thread it starts with the first listener.
fn keep_file(
    inbox: Receiver<Request>,
    to_self: Sender<Request>,
    first: SyncSender<Option<Settings>>,
) {
    let path = path();
    let loaded = load(&path);
    // The first run: write the defaults out, so there is a file to edit.
    if loaded.is_none() && saving() {
        save(&path, &Settings::default());
    }
    let mut seen = modified(&path);
    let _ = first.send(loaded);
    drop(first);
    let mut listeners: Vec<UiSender<Settings>> = Vec::new();
    let mut to_self = Some(to_self);
    let mut listen = |listener, listeners: &mut Vec<UiSender<Settings>>| {
        listeners.push(listener);
        // Nobody to tell before the first listener: the file is not watched until then.
        if let Some(to_self) = to_self.take() {
            watch_file(path.clone(), to_self.clone());
            // A change between the first read and the watch: looked at once now.
            let _ = to_self.send(Request::Changed);
        }
    };
    while let Ok(request) = inbox.recv() {
        match request {
            Request::Listen(listener) => listen(listener, &mut listeners),
            Request::Save(next) => {
                let next = *next;
                let (latest, more) = settle(next, &inbox, SETTLE);
                for listener in more {
                    listen(listener, &mut listeners);
                }
                if saving() {
                    save(&path, &latest);
                    // Its own write: its events come after this, and the time tells them apart.
                    seen = modified(&path);
                }
            }
            Request::Changed => {
                let now = modified(&path);
                if now.is_some() && now != seen {
                    seen = now;
                    if let Some(read) = load(&path) {
                        for listener in &listeners {
                            listener.send(read.clone());
                        }
                    }
                }
            }
        }
    }
}

/// A thread that tells the keeper each time the file may have changed: inotify on its folder
/// ([`crate::watch`]), which follows the file through the renames that replace it.
fn watch_file(path: PathBuf, keeper: Sender<Request>) {
    let _ = std::thread::Builder::new()
        .name("settings watch".into())
        .spawn(move || {
            let Ok(mut watch) = crate::watch::Watch::files(&[&path]) else {
                return;
            };
            while let Ok(changed) = watch.wait(None) {
                if changed && keeper.send(Request::Changed).is_err() {
                    return;
                }
            }
        });
}

/// The last of the saves that come until none comes for `quiet`: the one to write. The listeners
/// that come meanwhile are given back.
fn settle(
    mut latest: Settings,
    inbox: &Receiver<Request>,
    quiet: Duration,
) -> (Settings, Vec<UiSender<Settings>>) {
    let mut listeners = Vec::new();
    loop {
        match inbox.recv_timeout(quiet) {
            Ok(Request::Save(next)) => latest = *next,
            Ok(Request::Listen(listener)) => listeners.push(listener),
            // The write that ends the wait comes after any change by hand, and wins.
            Ok(Request::Changed) => {}
            Err(_) => return (latest, listeners),
        }
    }
}

/// What the file said at the start, else `None` (no file, or not JSON).
///
/// This is the one wait of the UI thread on the disk, and only if the keeper has not read the file
/// yet: [`preload`] starts the read before the shell connects to the compositor, so it is done by
/// then. The wait is kept because what the shell does first depends on the real values: it
/// sends the screens' modes (`display_choices`) and the theme to the compositor, places the bars
/// on their side, picks light or dark, and follows the sun or not (`sun.rs` writes dconf). With
/// the defaults first, the screens would change mode and back, the desktop would flash, and a
/// change made before the read came would write the defaults over the user's file. No frame is
/// drawn before it.
fn first_read() -> Option<Settings> {
    let keeper = keeper();
    keeper
        .loaded
        .get_or_init(|| {
            keeper
                .first
                .lock()
                .ok()
                .and_then(|first| first.recv().ok())
                .flatten()
        })
        .clone()
}

thread_local! {
    static SETTINGS: Cell<Option<Signal<Settings>>> = const { Cell::new(None) };
}

/// The settings. Reading them tracks them; writing them (`settings().update(..)`) saves them a
/// moment later, on the keeper's thread. A change to the file from elsewhere is read back.
pub fn settings() -> Signal<Settings> {
    SETTINGS.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let first = first_read();
            let (s, _) = create_root(|| {
                let s = signal(first.unwrap_or_default());
                let skip = Rc::new(Cell::new(true));
                {
                    let skip = skip.clone();
                    let requests = keeper().requests.clone();
                    effect(move || {
                        let now = s.get();
                        if skip.replace(false) || !saving() {
                            return;
                        }
                        let _ = requests.send(Request::Save(Box::new(now)));
                    });
                }
                let read_back = ui_channel(move |read: Settings| {
                    if read != s.get_untracked() {
                        // Not written back: it is what the file says already.
                        skip.set(true);
                        s.set(read);
                    }
                });
                let _ = keeper().requests.send(Request::Listen(read_back));
                s
            });
            cell.set(Some(s));
            s
        })
    })
}

/// `settings().update(f)`, for short.
pub fn change(f: impl FnOnce(&mut Settings)) {
    settings().update(f);
}

pub fn set_tiling(tiling: bool) {
    change(|s| s.apply_tiling(tiling));
}

// ----- light or dark ---------------------------------------------------------------------------

const SCHEME_KEY: &str = "/org/gnome/desktop/interface/color-scheme";
const GTK_THEME_KEY: &str = "/org/gnome/desktop/interface/gtk-theme";
const ANIMATIONS_KEY: &str = "/org/gnome/desktop/interface/enable-animations";

thread_local! {
    static DARK: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
    static ANIMATIONS: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
}

/// `'prefer-dark'` (with its quotes, as dconf prints it) to the scheme's name.
fn parse_scheme(line: &str) -> Option<String> {
    let start = line.find('\'')? + 1;
    let end = start + line[start..].find('\'')?;
    Some(line[start..end].to_owned())
}

/// A dconf key, followed: `on_value` gets each line of `dconf read`, then of `dconf watch`, on
/// the UI thread. The two run on a thread of their own, which waits on `dconf watch` for the
/// whole life of the shell.
fn follow_dconf(key: &'static str, on_value: impl Fn(&str) + 'static) {
    let lines = ui_channel(move |line: String| on_value(&line));
    let _ = std::thread::Builder::new()
        .name("dconf".into())
        .spawn(move || {
            if let Ok(out) = Command::new("dconf")
                .args(["read", key])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
            {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    lines.send(line.to_owned());
                }
            }
            let Ok(mut watch) = Command::new("dconf")
                .args(["watch", key])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                return;
            };
            if let Some(out) = watch.stdout.take() {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    lines.send(line);
                }
            }
            let _ = watch.wait();
        });
}

/// The system prefers dark. It starts as the last one seen, kept in the settings, so the shell
/// does not show light for a moment until dconf answers. Reading it tracks it.
pub fn dark() -> bool {
    dark_signal().get()
}

fn dark_signal() -> Signal<bool> {
    DARK.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (d, _) = create_root(|| {
                let d = signal(settings().get_untracked().last_color_scheme == "prefer-dark");
                follow_dconf(SCHEME_KEY, move |line| {
                    if let Some(scheme) = parse_scheme(line) {
                        d.set(scheme == "prefer-dark");
                        if settings().get_untracked().last_color_scheme != scheme {
                            change(|s| s.last_color_scheme = scheme);
                        }
                    }
                });
                d
            });
            cell.set(Some(d));
            d
        })
    })
}

/// Sets the preference for every program: the colour scheme (GTK 4, libadwaita, Qt, the
/// browsers) and, for GTK 3, the light or dark variant of the GTK theme in use (`gtk-switch.sh`).
pub fn set_dark(on: bool) {
    dark_signal().set(on);
    let value = if on { "'prefer-dark'" } else { "'default'" };
    crate::spawn::spawn_detached("dconf", dconf_write(SCHEME_KEY, value));
    switch_gtk_theme(on, untrack(|| resolved(Part::Applications)));
}

/// Moves the GTK theme to the light or dark one of `look` (`gtk-switch.sh`), for a change of
/// light or dark, or of look. The look is passed on: settings.json may not have it yet.
fn switch_gtk_theme(dark: bool, look: Look) {
    // The script is looked for on the spawner too: that is a look at the disk.
    crate::spawn::on_spawner(move || {
        let script = crate::paths::shell_file("gtk-switch.sh")?;
        Command::new("sh")
            .arg(script)
            .args(["dconf", GTK_THEME_KEY, if dark { "dark" } else { "light" }])
            .arg(look.key())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
    });
}

/// Keeps the GTK theme on the desktop's look: at start, and each time the look changes.
pub fn follow_look() {
    let look = memo(|| resolved(Part::Applications));
    effect(move || {
        let look = look.get();
        switch_gtk_theme(untrack(|| dark_signal().get()), look);
    });
}

/// The arguments of `dconf write key value`.
fn dconf_write(key: &str, value: &str) -> Vec<String> {
    vec!["write".into(), key.into(), value.into()]
}

/// The user's own choice of light or dark: it ends the following of the sun (`sun.rs`).
pub fn choose_dark(on: bool) {
    change(|s| s.color_scheme_mode = if on { "dark" } else { "light" }.into());
    set_dark(on);
}

/// Whether the system asks for animations (`enable-animations`). Reading it tracks it.
pub fn animations() -> bool {
    ANIMATIONS.with(|cell| {
        cell.get()
            .unwrap_or_else(|| {
                let (a, _) = create_root(|| {
                    let a = signal(true);
                    follow_dconf(ANIMATIONS_KEY, move |line| match line.trim() {
                        "true" => a.set(true),
                        "false" => a.set(false),
                        _ => {}
                    });
                    a
                });
                cell.set(Some(a));
                a
            })
            .get()
    })
}

pub fn set_animations(on: bool) {
    crate::spawn::spawn_detached(
        "dconf",
        dconf_write(ANIMATIONS_KEY, if on { "true" } else { "false" }),
    );
}

/// Both modes travel together so a mode switch can start without another socket round trip.
pub fn resolved_motion_profile() -> Value {
    let enabled = animations();
    settings().with(|s| {
        json!({
            "desktop": s.motion_desktop.resolved_json(enabled),
            "tiling": s.motion_tiling.resolved_json(enabled),
        })
    })
}

/// The length of a shell animation at the speed of the active profile.
pub fn motion(ms: f32) -> u64 {
    let enabled = animations();
    let speed = settings().with(|s| {
        if s.tiling {
            s.motion_tiling.effective_speed(enabled)
        } else {
            s.motion_desktop.effective_speed(enabled)
        }
    });
    if speed == 0.0 {
        return 0;
    }
    (ms as f64 / speed).round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_wallpaper(name: &str) -> Settings {
        Settings {
            wallpaper: name.into(),
            ..Settings::default()
        }
    }

    #[test]
    fn the_keeper_writes_the_last_of_the_saves_that_came_together() {
        let (requests, inbox) = channel();
        for name in ["b", "c", "d"] {
            requests
                .send(Request::Save(Box::new(with_wallpaper(name))))
                .unwrap();
        }
        let (latest, listeners) = settle(with_wallpaper("a"), &inbox, Duration::from_millis(1));
        assert_eq!(latest.wallpaper, "d");
        assert!(listeners.is_empty());
    }

    #[test]
    fn a_save_alone_is_written_as_it_is() {
        let (_requests, inbox) = channel();
        let (latest, _) = settle(with_wallpaper("a"), &inbox, Duration::from_millis(1));
        assert_eq!(latest.wallpaper, "a");
    }

    #[test]
    fn the_file_reads_back_what_was_written() {
        let s = with_wallpaper("/tmp/a.png");
        assert_eq!(Settings::from_json(&s.to_json()), s);
    }

    #[test]
    fn keeps_separate_animation_speeds_in_the_settings_file() {
        let settings = Settings::from_json(&json!({
            "animationSpeed": 1.25, "motionTiling": { "preset": "Glide", "speed": 2.0 },
        }));
        assert_eq!(settings.motion_desktop.speed, 1.25);
        assert_eq!(settings.motion_tiling.speed, 2.0);
        assert_eq!(Settings::from_json(&settings.to_json()), settings);
    }

    #[test]
    fn returning_to_desktop_keeps_the_workspaces_enabled() {
        let mut settings = Settings::from_json(&json!({ "tiling": true }));
        assert!(settings.tiling);
        assert!(settings.virtual_desktops);

        settings.apply_tiling(false);
        let saved = settings.to_json();
        assert_eq!(saved["tiling"], false);
        assert_eq!(saved["virtualDesktops"], true);
    }

    #[test]
    fn alt_tab_defaults_to_all_workspaces_and_round_trips_current_workspace() {
        assert!(!Settings::from_json(&json!({})).alt_tab_current_workspace_only);
        let mut settings = Settings::from_json(&json!({"altTabCurrentWorkspaceOnly": true}));
        let saved = settings.to_json();
        assert_eq!(saved["altTabCurrentWorkspaceOnly"], true);
        assert_eq!(Settings::from_json(&saved), settings);

        settings.alt_tab_current_workspace_only = false;
        let saved = settings.to_json();
        assert_eq!(saved["altTabCurrentWorkspaceOnly"], false);
        assert_eq!(Settings::from_json(&saved), settings);
    }

    #[test]
    fn tiling_focus_defaults_to_pointer_and_keeps_an_explicit_click_choice() {
        assert!(Settings::from_json(&json!({})).tiling_focus_follows_mouse);
        assert!(
            Settings::from_json(&json!({"tilingFocusFollowsMouse": null}))
                .tiling_focus_follows_mouse
        );

        let mut settings = Settings::from_json(&json!({"tilingFocusFollowsMouse": true}));
        settings.tiling_focus_follows_mouse = false;
        let saved = settings.to_json();
        assert_eq!(saved["tilingFocusFollowsMouse"], false);
        assert_eq!(Settings::from_json(&saved), settings);
    }

    #[test]
    fn tiling_colors_round_trip_with_defaults_for_invalid_slots() {
        let settings = Settings::from_json(&json!({
            "tilingColors": { "focus": ["#ABCDEF", "#123", false, "#123456"] }
        }));
        let saved = settings.to_json();
        assert_eq!(
            saved["tilingColors"]["focus"],
            json!(["#abcdef", "#4c7899", "#ffffff", "#123456"])
        );
        assert_eq!(
            saved["tilingColors"]["urgent"],
            json!(TilingColors::default().urgent)
        );
        assert_eq!(Settings::from_json(&saved), settings);
    }

    #[test]
    fn modus_accent_round_trips_and_can_be_reset() {
        let mut settings = Settings::from_json(&json!({
            "theme": "aero",
            "appearance": { "controls": "modus" },
            "modusAccent": "#ABCDEF",
        }));
        let saved = settings.to_json();
        assert_eq!(saved["modusAccent"], "#abcdef");
        assert_eq!(Settings::from_json(&saved), settings);

        settings.modus_accent.clear();
        let saved = settings.to_json();
        assert_eq!(saved["modusAccent"], "");
        assert_eq!(Settings::from_json(&saved), settings);
    }

    #[test]
    fn invalid_or_missing_modus_accent_uses_the_default() {
        for accent in [
            json!("#123"),
            json!("#12345678"),
            json!("#xxxxxx"),
            json!(42),
        ] {
            assert!(
                Settings::from_json(&json!({"modusAccent": accent}))
                    .modus_accent
                    .is_empty()
            );
        }
        assert!(Settings::from_json(&json!({})).modus_accent.is_empty());
    }

    #[test]
    fn tiling_gaps_round_trip_independently() {
        let settings = Settings::from_json(&json!({
            "tilingInnerGap": 0,
            "tilingOuterGap": 17,
        }));
        let saved = settings.to_json();
        assert_eq!(saved["tilingInnerGap"], 0);
        assert_eq!(saved["tilingOuterGap"], 17);
        assert_eq!(Settings::from_json(&saved), settings);
    }

    #[test]
    fn tiling_gaps_clamp_integers_and_use_defaults_for_invalid_values() {
        let defaults = Settings::from_json(&json!({}));
        assert_eq!(
            (defaults.tiling_inner_gap, defaults.tiling_outer_gap),
            (4, 4)
        );

        let clamped = Settings::from_json(&json!({
            "tilingInnerGap": -10,
            "tilingOuterGap": u64::MAX,
        }));
        assert_eq!(
            (clamped.tiling_inner_gap, clamped.tiling_outer_gap),
            (0, 64)
        );

        let invalid = Settings::from_json(&json!({
            "tilingInnerGap": 3.5,
            "tilingOuterGap": "8",
        }));
        assert_eq!((invalid.tiling_inner_gap, invalid.tiling_outer_gap), (4, 4));
    }

    #[test]
    fn battery_percentage_is_visible_by_default_and_stays_hidden_if_saved() {
        assert!(Settings::from_json(&json!({})).show_battery_percentage);
        assert!(
            Settings::from_json(&json!({"showBatteryPercentage": null})).show_battery_percentage
        );

        let hidden = Settings::from_json(&json!({"showBatteryPercentage": false}));
        let saved = hidden.to_json();
        assert_eq!(saved["showBatteryPercentage"], false);
        assert!(!Settings::from_json(&saved).show_battery_percentage);
    }

    #[test]
    fn reads_the_scheme_as_dconf_prints_it() {
        assert_eq!(
            parse_scheme("'prefer-dark'").as_deref(),
            Some("prefer-dark")
        );
        assert_eq!(parse_scheme(""), None);
    }
}
