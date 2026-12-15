//! Whether the Control Panel is open and on which page, the pages it has, and the tasks its
//! search box and the Start menu's find (QML `ControlPanelState`).

use anti_webui::prelude::*;
use std::cell::{Cell, RefCell};

/// A page of the Control Panel: its key, its title and the category it belongs to, as the
/// address bar shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub key: &'static str,
    pub title: &'static str,
    pub category: &'static str,
}

/// Every page, home first.
pub const PAGES: &[Page] = &[
    Page {
        key: "home",
        title: "Control Panel Home",
        category: "",
    },
    Page {
        key: "appearance",
        title: "Appearance",
        category: "Appearance and Personalization",
    },
    Page {
        key: "gadgets",
        title: "Desktop Gadgets",
        category: "Appearance and Personalization",
    },
    Page {
        key: "background",
        title: "Desktop Background",
        category: "Appearance and Personalization",
    },
    Page {
        key: "lockscreen",
        title: "Lock Screen",
        category: "Appearance and Personalization",
    },
    Page {
        key: "account",
        title: "Account Picture",
        category: "User Accounts",
    },
    Page {
        key: "taskbar",
        title: "Taskbar and Start Menu",
        category: "Appearance and Personalization",
    },
    Page {
        key: "notifications",
        title: "Notification Area Icons",
        category: "Appearance and Personalization",
    },
    Page {
        key: "clock",
        title: "Date and Time",
        category: "Clock and Region",
    },
    Page {
        key: "ease",
        title: "Ease of Access",
        category: "Ease of Access",
    },
    Page {
        key: "startup",
        title: "Startup Programs",
        category: "System",
    },
    Page {
        key: "defaults",
        title: "Default Programs",
        category: "Programs",
    },
    Page {
        key: "sound",
        title: "Sound",
        category: "Hardware and Sound",
    },
    Page {
        key: "bluetooth",
        title: "Bluetooth",
        category: "Hardware and Sound",
    },
    Page {
        key: "placement",
        title: "Window Placement",
        category: "Appearance and Personalization",
    },
    Page {
        key: "files",
        title: "Files and Folders",
        category: "Files and Folders",
    },
    Page {
        key: "input",
        title: "Keyboard, Mouse and Touchpad",
        category: "Hardware and Sound",
    },
    Page {
        key: "devices",
        title: "Devices and Printers",
        category: "Hardware and Sound",
    },
    Page {
        key: "network",
        title: "Network and Sharing Center",
        category: "Network and Internet",
    },
    Page {
        key: "display",
        title: "Screen Resolution",
        category: "Appearance and Personalization",
    },
    Page {
        key: "tasks",
        title: "Task Manager",
        category: "System",
    },
    Page {
        key: "fonts",
        title: "Fonts",
        category: "System",
    },
    Page {
        key: "certificates",
        title: "Certificates",
        category: "System",
    },
    Page {
        key: "maintenance",
        title: "Maintenance and Recovery",
        category: "System",
    },
    Page {
        key: "about",
        title: "System",
        category: "System",
    },
];

/// The pages the pane of links lists, in its order.
pub const SIDE_PAGES: &[&str] = &[
    "appearance",
    "placement",
    "gadgets",
    "background",
    "display",
    "lockscreen",
    "account",
    "taskbar",
    "notifications",
    "clock",
    "ease",
    "network",
    "bluetooth",
    "files",
    "devices",
    "input",
    "sound",
    "defaults",
    "startup",
    "tasks",
    "maintenance",
    "fonts",
    "certificates",
    "about",
];

/// The page of `key`; the home page for a key that is not one.
pub fn page_info(key: &str) -> Page {
    PAGES
        .iter()
        .copied()
        .find(|p| p.key == key)
        .unwrap_or(PAGES[0])
}

/// A task one of the pages holds, and the words it is found by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Task {
    pub text: &'static str,
    pub page: &'static str,
    pub words: &'static str,
}

/// Every task the pages hold: the Control Panel's search box and the Start menu's find them.
pub const TASKS: &[Task] = &[
    Task {
        text: "View processes in Task Manager",
        page: "tasks",
        words: "end task cpu memory process pid usage",
    },
    Task {
        text: "Install and preview fonts",
        page: "fonts",
        words: "font family typeface remove personal",
    },
    Task {
        text: "Inspect and import certificates",
        page: "certificates",
        words: "trust CA PEM X509 expiry issuer",
    },
    Task {
        text: "Review reliability and startup",
        page: "maintenance",
        words: "history failures crashes journal errors service impact duration performance",
    },
    Task {
        text: "Check storage, backups and updates",
        page: "maintenance",
        words: "disk space restore recovery maintenance settings backup packages nix profile",
    },
    Task {
        text: "Configure the keyboard, mouse and touchpad",
        page: "input",
        words: "speed acceleration pointer left handed natural scrolling repeat delay tap click typing",
    },
    Task {
        text: "Change keyboard shortcuts",
        page: "input",
        words: "terminal browser files task manager launcher run hotkeys",
    },
    Task {
        text: "Restore a saved session at sign-in",
        page: "placement",
        words: "startup reopen programs layout groups tabs login",
    },
    Task {
        text: "Pin a live window preview",
        page: "placement",
        words: "miniature thumbnail picture in picture corner floating",
    },
    Task {
        text: "Switch between virtual desktops",
        page: "placement",
        words: "workspaces overview preview move window shortcuts",
    },
    Task {
        text: "Manage file transfers and downloads",
        page: "files",
        words: "archive zip copy paste move history progress cancel",
    },
    Task {
        text: "Locate the pointer with two taps of Ctrl",
        page: "ease",
        words: "cursor mouse find double control crosshair",
    },
    Task {
        text: "Change desktop sounds",
        page: "sound",
        words: "scheme theme chime notifications events usb",
    },
    Task {
        text: "Choose desktop gadgets",
        page: "gadgets",
        words: "gallery clock cpu meter weather forecast RSS feeds calendar disks storage network photos music countdown timer",
    },
    Task {
        text: "Pin folders and raise windows while dragging files",
        page: "taskbar",
        words: "directory cascade navigation hover drag drop",
    },
    Task {
        text: "Show microphone and camera activity",
        page: "notifications",
        words: "privacy recording webcam capture disconnect access",
    },
    Task {
        text: "Show on-screen indicators",
        page: "notifications",
        words: "osd volume microphone mute audio output brightness caps lock",
    },
    Task {
        text: "Change night light and individual screen backgrounds",
        page: "background",
        words: "warm tint sunset sunrise temperature wallpaper panorama display monitor folder slideshow",
    },
    Task {
        text: "Turn presentation mode on or off",
        page: "notifications",
        words: "silent meeting notifications do not disturb sleep screen saver",
    },
    Task {
        text: "Show power options and network speeds",
        page: "notifications",
        words: "battery profile energy sleep upload download rates bandwidth traffic",
    },
    Task {
        text: "Show removable drives and media controls",
        page: "notifications",
        words: "usb disk eject safely remove unmount storage music player volume playback",
    },
    Task {
        text: "Arrange windows on your screens",
        page: "placement",
        words: "flip 3d switch windows super tab shake minimize snap corners grid thirds quarters columns custom zones widths layout move monitors shortcut always on top opacity transparency thumbnail suggestions free space",
    },
    Task {
        text: "Preview files with Space",
        page: "files",
        words: "quick look images text desktop",
    },
    Task {
        text: "Change how the Recycle Bin opens",
        page: "files",
        words: "trash recover restore deleted files",
    },
    Task {
        text: "Search files from the Start menu",
        page: "files",
        words: "index folders find home",
    },
    Task {
        text: "Choose a look",
        page: "appearance",
        words: "appearance preset theme aero kernel i3 frames taskbar start launcher controls applications colors",
    },
    Task {
        text: "Choose light or dark",
        page: "appearance",
        words: "dark light theme colour color scheme night appearance",
    },
    Task {
        text: "Change the colour of the taskbar and the Start menu",
        page: "appearance",
        words: "window color colour glass tint taskbar start menu intensity personalize",
    },
    Task {
        text: "Change how much the glass blurs",
        page: "appearance",
        words: "glass blur transparency aero frosted taskbar window colour color",
    },
    Task {
        text: "Change the desktop background on its own (slide show)",
        page: "background",
        words: "slide show slideshow wallpaper change rotate shuffle background folder",
    },
    Task {
        text: "Change desktop background",
        page: "background",
        words: "wallpaper picture image desktop background",
    },
    Task {
        text: "Change the size of desktop icons",
        page: "taskbar",
        words: "desktop icons size large small medium zoom",
    },
    Task {
        text: "Lock screen and its picture",
        page: "lockscreen",
        words: "lock screen picture password idle delay suspend sleep",
    },
    Task {
        text: "Change the screen saver",
        page: "lockscreen",
        words: "screen saver screensaver mystify aurora bubbles clock neon lines ribbons starfield \
                blank idle wait preview",
    },
    Task {
        text: "Lock the computer after a delay",
        page: "lockscreen",
        words: "lock idle minutes delay timeout screensaver",
    },
    Task {
        text: "Change your account picture",
        page: "account",
        words: "account user picture avatar face photo profile",
    },
    Task {
        text: "Show or hide common icons on the desktop",
        page: "taskbar",
        words: "desktop icons computer user files control panel recycle bin show hide",
    },
    Task {
        text: "Combine taskbar buttons",
        page: "taskbar",
        words: "taskbar combine group buttons windows",
    },
    Task {
        text: "Group windows as tabs",
        page: "taskbar",
        words: "tabs tabbed group windows frame terminal ghostty foot drag title bar",
    },
    Task {
        text: "Show labels on taskbar buttons",
        page: "taskbar",
        words: "taskbar labels compact icons text",
    },
    Task {
        text: "Preview the desktop when you point at Show desktop",
        page: "taskbar",
        words: "peek preview desktop show",
    },
    Task {
        text: "Show the programs used most in the Start menu",
        page: "taskbar",
        words: "start menu frequent recent programs",
    },
    Task {
        text: "Change what the power button does",
        page: "taskbar",
        words: "power button shut down shutdown restart sleep hibernate log off lock",
    },
    Task {
        text: "Select which icons appear on the taskbar",
        page: "notifications",
        words: "notification area tray icons hidden show",
    },
    Task {
        text: "Show clocks for other time zones",
        page: "clock",
        words: "additional clocks time zone world clock other city",
    },
    Task {
        text: "Change the clock format",
        page: "clock",
        words: "clock time date format 24 12 hour",
    },
    Task {
        text: "See the time zone and time synchronization",
        page: "clock",
        words: "time zone timezone ntp synchronization sync server internet",
    },
    Task {
        text: "Turn off all unnecessary animations",
        page: "ease",
        words: "animations motion reduce reduced effects ease access accessibility",
    },
    Task {
        text: "Change the animation speed",
        page: "ease",
        words: "animation speed fast faster slow slower motion duration",
    },
    Task {
        text: "Change the screen resolution and scale",
        page: "display",
        words: "display screen monitor resolution scale size dpi refresh rate hz mode text bigger project projection duplicate extend mirror profile automatic connect super p",
    },
    Task {
        text: "View network status and tasks",
        page: "network",
        words: "network sharing center internet connection status ip address gateway dns ethernet wired wi-fi wifi wireless adapter",
    },
    Task {
        text: "Manage saved network connections",
        page: "network",
        words: "network connections saved profiles connect disconnect forget autoconnect vpn properties edit",
    },
    Task {
        text: "Connect to a nearby Wi-Fi network",
        page: "network",
        words: "wifi wireless scan refresh available networks ssid signal join password security key",
    },
    Task {
        text: "Change the IP address and DNS servers",
        page: "network",
        words: "ip address ipv4 ipv6 dhcp static manual gateway dns server tcp/ip",
    },
    Task {
        text: "Turn Wi-Fi on or off",
        page: "network",
        words: "wifi wi-fi wireless radio adapter enable disable airplane",
    },
    Task {
        text: "Connect to a hidden network",
        page: "network",
        words: "hidden network ssid wifi wi-fi wireless join security key",
    },
    Task {
        text: "Pair and manage Bluetooth devices",
        page: "bluetooth",
        words: "adapter discover nearby scan wireless headphones headset speaker keyboard mouse connect disconnect remove trust pin passkey pairing send receive files obex transfers",
    },
    Task {
        text: "View devices and printers",
        page: "devices",
        words: "devices printers usb hardware keyboard mouse webcam printer monitor",
    },
    Task {
        text: "Manage audio devices",
        page: "sound",
        words: "sound audio speakers headphones microphone recording playback default device output input",
    },
    Task {
        text: "Choose the programs that open your files and links",
        page: "defaults",
        words: "default programs apps browser web mail email open with file association mime pdf pictures music video folder",
    },
    Task {
        text: "Choose the programs that start when you log on",
        page: "startup",
        words: "startup start log on login boot autostart programs run session",
    },
    Task {
        text: "About this desktop",
        page: "about",
        words: "about system version information",
    },
];

/// A task a search found, and the letters of its text the typed text matched (`fuzzy`), to
/// highlight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundTask {
    pub task: Task,
    pub marks: Vec<usize>,
}

/// The words of `query`, in lower case.
fn words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// The tasks `query` finds, as the launcher finds programs: fuzzy on their text, best first;
/// then the tasks whose text and words (with the page's title and category when `page_words`)
/// hold every word of it. None for an empty query.
fn matching(query: &str, page_words: bool) -> Vec<FoundTask> {
    let wanted = words(query);
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<FoundTask> =
        crate::fuzzy::rank(query, TASKS.iter().copied(), |t| t.text.to_owned())
            .into_iter()
            .map(|m| FoundTask {
                task: m.item,
                marks: m.marks,
            })
            .collect();
    for task in TASKS {
        if found.iter().any(|f| f.task == *task) {
            continue;
        }
        let page = page_info(task.page);
        let haystack = if page_words {
            format!(
                "{} {} {} {}",
                task.text, task.words, page.title, page.category
            )
        } else {
            format!("{} {}", task.text, task.words)
        }
        .to_lowercase();
        if wanted.iter().all(|w| haystack.contains(w.as_str())) {
            found.push(FoundTask {
                task: *task,
                marks: Vec::new(),
            });
        }
    }
    found
}

/// The tasks `query` finds, for the Start menu and the launcher.
pub fn find_tasks(query: &str) -> Vec<FoundTask> {
    matching(query, false)
}

/// The tasks for the Control Panel's own search box: as [`find_tasks`], and the title and the
/// category of the task's page count too.
pub fn search(query: &str) -> Vec<FoundTask> {
    matching(query, true)
}

thread_local! {
    static PAGE: Cell<Option<Signal<String>>> = const { Cell::new(None) };
    static QUERY: Cell<Option<Signal<String>>> = const { Cell::new(None) };
    static WINDOW: RefCell<Option<WindowHandle>> = const { RefCell::new(None) };
    /// The window's last size in this session, in logical pixels: it opens at it again.
    static KEPT_SIZE: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

/// The window's last size in this session, if it was open before.
pub fn kept_size() -> Option<(i32, i32)> {
    KEPT_SIZE.with(Cell::get)
}

pub fn keep_size(size: (i32, i32)) {
    KEPT_SIZE.with(|k| k.set(Some(size)));
}

/// A signal of the shell's life, made under a root of its own the first time it is asked for.
fn lasting(
    cell: &'static std::thread::LocalKey<Cell<Option<Signal<String>>>>,
    first: &str,
) -> Signal<String> {
    cell.with(|c| {
        c.get().unwrap_or_else(|| {
            let first = first.to_owned();
            let (s, _) = create_root(move || signal(first));
            c.set(Some(s));
            s
        })
    })
}

fn page_signal() -> Signal<String> {
    lasting(&PAGE, "home")
}

/// The page shown, by key. Reading it tracks it.
pub fn page() -> String {
    page_signal().get()
}

/// Shows the page `key`; an empty or unknown key shows the home page.
pub fn set_page(key: &str) {
    let key = page_info(key).key;
    page_signal().set(key.to_owned());
}

/// What is typed in the search box. While it holds a word, the search results replace the page.
pub fn query() -> Signal<String> {
    lasting(&QUERY, "")
}

/// Goes to a page: the search box empties, and the page shows from its top.
pub fn go(key: &str) {
    batch(|| {
        query().set(String::new());
        set_page(key);
    });
}

/// The window, while it is open.
pub fn window() -> Option<WindowHandle> {
    WINDOW.with(|w| w.borrow().clone().filter(WindowHandle::is_open))
}

pub fn set_window(handle: Option<WindowHandle>) {
    WINDOW.with(|w| *w.borrow_mut() = handle);
}
