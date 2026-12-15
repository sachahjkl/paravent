//! Whether the Control Panel is open and on which page, the pages it has, and the tasks its
//! search box and the Start menu's find (QML `ControlPanelState`).

use anti_webui::prelude::*;
use std::cell::{Cell, RefCell};

/// A page has a stable IPC key and a visible name in its category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub key: &'static str,
    pub title: &'static str,
    pub category: &'static str,
}

/// One catalogue supplies Home, the sidebar and the search index.
pub struct Category {
    pub name: &'static str,
    pub symbol: &'static str,
    ink: (u32, u32),
    pub pages: &'static [(&'static str, &'static str)],
}

impl Category {
    pub fn color(&self) -> Color {
        rgb(if crate::ui::dark_look() {
            self.ink.1
        } else {
            self.ink.0
        })
    }
}

pub const CATEGORIES: &[Category] = &[
    Category {
        name: "Personalization",
        ink: (0x8542ac, 0xd1a4ff),
        symbol: "M12 3a9 9 0 1 0 0 18h1a2 2 0 0 0 2-2c0-1.6-2-2-2-3.5a2 2 0 0 1 2-2h3a3 3 0 0 0 3-3C21 6 16 3 12 3Z M7 12h.2 M9 8h.2 M13 7h.2 M17 9h.2",
        pages: &[
            ("appearance", "Appearance"),
            ("background", "Desktop background"),
            ("fonts", "Fonts"),
        ],
    },
    Category {
        name: "Desktop",
        ink: (0x1567ad, 0x84bfff),
        symbol: "M3 4H21V20H3Z M3 15H21 M10 4V15 M6 17.5H8",
        pages: &[
            ("placement", "Windows & tiling"),
            ("taskbar", "Taskbar & Start menu"),
            ("gadgets", "Desktop gadgets"),
        ],
    },
    Category {
        name: "Display & input",
        ink: (0x13727d, 0x75d4df),
        symbol: "M10 17H3V4H21V10 M9 17V21 M6 21H11 M14 13L21 16L18 17.5L17 21Z",
        pages: &[
            ("display", "Displays"),
            ("input", "Keyboard, mouse & touchpad"),
            ("ease", "Accessibility"),
        ],
    },
    Category {
        name: "Network & devices",
        ink: (0x147550, 0x72d9ab),
        symbol: "M2 8Q12 -1 22 8 M5 12Q12 5 19 12 M8 16Q12 12 16 16 M11.5 20H12.5",
        pages: &[
            ("network", "Network & Wi-Fi"),
            ("bluetooth", "Bluetooth"),
            ("devices", "Devices & printers"),
        ],
    },
    Category {
        name: "Sound & alerts",
        ink: (0xa53962, 0xf399bc),
        symbol: "M3 9H7L12 5V19L7 15H3Z M16 9Q19 12 16 15 M19 6Q25 12 19 18",
        pages: &[
            ("sound", "Sound"),
            ("notifications", "Notification area"),
            ("clock", "Date & time"),
        ],
    },
    Category {
        name: "Account & security",
        ink: (0x996012, 0xf3bf73),
        symbol: "M12 2L21 6V11Q21 17 12 22Q3 17 3 11V6Z M8 12L11 15L16 9",
        pages: &[
            ("account", "Account picture"),
            ("lockscreen", "Lock screen"),
            ("certificates", "Certificates"),
        ],
    },
    Category {
        name: "Apps & files",
        ink: (0x994618, 0xffaa79),
        symbol: "M3 5H10L12 8H21V20H3Z M3 11H21",
        pages: &[
            ("defaults", "Default apps"),
            ("startup", "Startup apps"),
            ("files", "Files & folders"),
        ],
    },
    Category {
        name: "System",
        ink: (0x405e83, 0xa3bad8),
        symbol: "M5 5H19V19H5Z M9 9H15V15H9Z M9 2V5 M15 2V5 M9 19V22 M15 19V22 M2 9H5 M2 15H5 M19 9H22 M19 15H22",
        pages: &[
            ("tasks", "Task Manager"),
            ("maintenance", "Maintenance & recovery"),
            ("about", "About this PC"),
        ],
    },
];

pub fn page_info(key: &str) -> Page {
    for category in CATEGORIES {
        for &(id, title) in category.pages {
            if id == key {
                return Page {
                    key: id,
                    title,
                    category: category.name,
                };
            }
        }
    }
    Page {
        key: "home",
        title: "Home",
        category: "",
    }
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
        text: "Change tiling gaps and focus",
        page: "placement",
        words: "tiling tiled layout outer inner gaps work area margins spacing pointer mouse click focus follows",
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
        words: "appearance preset theme aero modus i3 frames taskbar start launcher controls applications colors",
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
    static NAVIGATION: RefCell<Navigation> = RefCell::new(Navigation::new("home"));
    static NAVIGATION_SIGNALS: NavigationSignals = create_root(|| NavigationSignals {
        page: signal("home"),
        query: signal(String::new()),
        directions: signal((false, false)),
    }).0;
    static WINDOW: RefCell<Option<WindowHandle>> = const { RefCell::new(None) };
    /// The window's last size in this session, in logical pixels: it opens at it again.
    static KEPT_SIZE: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

struct Visit {
    page: &'static str,
    query: String,
    scroll: f32,
}

impl Visit {
    fn new(page: &'static str) -> Self {
        Self {
            page,
            query: String::new(),
            scroll: 0.0,
        }
    }

    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }
}

struct Navigation {
    current: Visit,
    previous: Vec<Visit>,
    next: Vec<Visit>,
    viewport: Option<NodeRef>,
}

impl Navigation {
    fn new(page: &'static str) -> Self {
        Self {
            current: Visit::new(page),
            previous: Vec::new(),
            next: Vec::new(),
            viewport: None,
        }
    }

    fn leave(&mut self, destination: Visit) -> Visit {
        let mut visit = std::mem::replace(&mut self.current, destination);
        // A scroll event can still be queued when navigation removes the viewport.
        if let Some(viewport) = self.viewport.take() {
            visit.scroll = viewport.scroll_offset().y;
        }
        visit
    }

    fn visit(&mut self, destination: Visit) {
        self.next.clear();
        let departed = self.leave(destination);
        self.previous.push(departed);
    }

    fn go(&mut self, page: &'static str) {
        if self.current.page == page && !self.current.searching() {
            self.current.query.clear();
            return;
        }
        self.visit(Visit::new(page));
    }

    fn back(&mut self) {
        if let Some(destination) = self.previous.pop() {
            let departed = self.leave(destination);
            self.next.push(departed);
        }
    }

    fn forward(&mut self) {
        if let Some(destination) = self.next.pop() {
            let departed = self.leave(destination);
            self.previous.push(departed);
        }
    }

    fn set_query(&mut self, typed: &str) {
        if self.current.query == typed {
            return;
        }
        let searching = !typed.trim().is_empty();
        match (self.current.searching(), searching) {
            (false, true) => self.visit(Visit::new(self.current.page)),
            (true, true) => self.next.clear(),
            (true, false) => {
                self.next.clear();
                self.viewport = None;
                self.current = self.previous.pop().expect("a search has a starting page");
            }
            (false, false) => {}
        }
        self.current.query = typed.to_owned();
    }
}

#[derive(Clone, Copy)]
struct NavigationSignals {
    page: Signal<&'static str>,
    query: Signal<String>,
    directions: Signal<(bool, bool)>,
}

fn update_navigation(change: impl FnOnce(&mut Navigation)) {
    let (page, query, directions) = NAVIGATION.with(|navigation| {
        let mut navigation = navigation.borrow_mut();
        change(&mut navigation);
        (
            navigation.current.page,
            navigation.current.query.clone(),
            (!navigation.previous.is_empty(), !navigation.next.is_empty()),
        )
    });
    let signals = NAVIGATION_SIGNALS.with(|signals| *signals);
    batch(|| {
        signals.page.set_if_changed(page);
        signals.query.set_if_changed(query);
        signals.directions.set_if_changed(directions);
    });
}

/// The window's last size in this session, if it was open before.
pub fn kept_size() -> Option<(i32, i32)> {
    KEPT_SIZE.with(Cell::get)
}

pub fn keep_size(size: (i32, i32)) {
    KEPT_SIZE.with(|k| k.set(Some(size)));
}

/// The page shown, by key. Reading it tracks it.
pub fn page() -> &'static str {
    NAVIGATION_SIGNALS.with(|signals| signals.page.get())
}

/// The signal bound to the search box. Use [`set_query`] to record input in the history.
pub fn query() -> Signal<String> {
    NAVIGATION_SIGNALS.with(|signals| signals.query)
}

pub fn set_query(typed: &str) {
    update_navigation(|navigation| navigation.set_query(typed));
}

/// Opens a new page visit or keeps the current visit if it already shows that page.
pub fn go(key: &str) {
    update_navigation(|navigation| navigation.go(page_info(key).key));
}

pub fn back() {
    update_navigation(Navigation::back);
}

pub fn forward() {
    update_navigation(Navigation::forward);
}

pub fn can_back() -> bool {
    NAVIGATION_SIGNALS.with(|signals| signals.directions.get().0)
}

pub fn can_forward() -> bool {
    NAVIGATION_SIGNALS.with(|signals| signals.directions.get().1)
}

/// Starts a new history at the requested page.
pub fn open_at(key: &str) {
    update_navigation(|navigation| *navigation = Navigation::new(page_info(key).key));
}

pub fn reset_navigation() {
    open_at("home");
}

/// The main viewport, with its gutter and the current visit's scroll offset.
pub fn page_scroll(content: Div) -> Div {
    let start = NAVIGATION.with(|navigation| navigation.borrow().current.scroll);
    let owner = current_window();
    crate::ui::aero_scroll_gutter_restore(content, start, move |viewport| {
        // A window that is still closing must not replace its successor's viewport.
        if window().is_none_or(|window| window == owner) {
            NAVIGATION.with(|navigation| navigation.borrow_mut().viewport = Some(viewport));
        }
    })
}

/// The window, while it is open.
pub fn window() -> Option<WindowHandle> {
    WINDOW.with(|w| w.borrow().clone().filter(WindowHandle::is_open))
}

pub fn set_window(handle: Option<WindowHandle>) {
    WINDOW.with(|w| *w.borrow_mut() = handle);
}

#[cfg(test)]
mod tests {
    use super::*;
    use anti_webui::core::Ui;
    use anti_webui::core::event::WindowEvent;
    use anti_webui::core::geometry::SizeI;

    fn viewport() -> NodeRef {
        NAVIGATION.with(|navigation| navigation.borrow().viewport.expect("laid out viewport"))
    }

    #[test]
    fn back_and_forward_restore_page_search_and_scroll() {
        open_at("appearance");
        assert!(!can_back());
        let mut ui = Ui::new(|| {
            let shown = memo(|| {
                if query().with(|text| text.trim().is_empty()) {
                    page()
                } else {
                    "search"
                }
            });
            dyn_view(move || {
                let key = shown.get();
                let height = if key == "search" { 900.0 } else { 700.0 };
                page_scroll(div().h(height)).w_full().h_full()
            })
        });
        ui.handle_event(WindowEvent::Resized {
            size: SizeI::new(400, 200),
            scale: Scale::ONE,
        });
        ui.update();
        viewport().scroll_to(0.0, 315.0);
        set_query("f");
        set_query("fo");
        set_query("font");
        ui.update();
        assert_eq!(viewport().scroll_offset().y, 0.0);
        viewport().scroll_to(0.0, 180.0);
        go("fonts");
        ui.update();
        assert_eq!(page(), "fonts");
        assert_eq!(viewport().scroll_offset().y, 0.0);
        viewport().scroll_to(0.0, 85.0);

        back();
        ui.update();
        assert_eq!(page(), "appearance");
        assert_eq!(query().get(), "font");
        assert_eq!(viewport().scroll_offset().y, 180.0);
        back();
        ui.update();
        assert!(!can_back());
        assert_eq!(query().get(), "");
        assert_eq!(viewport().scroll_offset().y, 315.0);

        forward();
        forward();
        ui.update();
        assert!(!can_forward());
        assert_eq!(page(), "fonts");
        assert_eq!(viewport().scroll_offset().y, 85.0);
        back();
        ui.update();
        assert_eq!(viewport().scroll_offset().y, 180.0);
    }

    #[test]
    fn a_new_page_or_query_discards_the_forward_branch() {
        open_at("home");
        go("appearance");
        go("fonts");
        back();
        assert!(can_forward());
        go("clock");
        assert!(!can_forward());

        set_query("wall");
        go("background");
        back();
        assert!(can_forward());
        set_query("wallpaper");
        assert!(!can_forward());
        back();
        assert_eq!(page(), "clock");
        assert_eq!(query().get(), "");
    }

    #[test]
    fn clearing_search_cancels_the_visit_and_closing_clears_the_history() {
        open_at("appearance");
        set_query("  ");
        assert!(!can_back());
        set_query("fonts");
        assert!(can_back());
        set_query("");
        assert!(!can_back());
        assert!(!can_forward());
        assert_eq!(page(), "appearance");

        go("fonts");
        set_query("preview");
        reset_navigation();
        assert_eq!(page(), "home");
        assert_eq!(query().get(), "");
        assert!(!can_back());
        assert!(!can_forward());
    }
}
