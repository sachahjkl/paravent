use super::*;
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, Mutex};

const PAGE: usize = 10;
#[derive(Clone, PartialEq)]
struct Process {
    pid: i32,
    start: String,
    name: String,
    rss: u64,
    cpu: f32,
}
#[derive(Default)]
struct Sample {
    total: u64,
    idle: u64,
    ticks: HashMap<(i32, String), u64>,
}
#[derive(Default, Clone, PartialEq)]
struct Table {
    rows: Vec<Process>,
    count: usize,
    offset: usize,
    cpu: f32,
    ram: f32,
    max: u64,
}
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Name,
    Pid,
    Cpu,
    Memory,
}

fn read(
    old: &mut Sample,
    query: String,
    sort: Sort,
    reverse: bool,
    offset: usize,
) -> io::Result<Table> {
    let stat = fs::read_to_string("/proc/stat")?;
    let times = stat
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect::<Vec<_>>();
    let total = times.iter().sum::<u64>();
    let idle = times.iter().skip(3).take(2).sum::<u64>();
    let elapsed = total.saturating_sub(old.total).max(1);
    let mut next = Sample {
        total,
        idle,
        ..Default::default()
    };
    let mem = fs::read_to_string("/proc/meminfo")?;
    let kb = |key: &str| {
        mem.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
            .unwrap_or_default()
    };
    let mut data = Table {
        cpu: if old.total == 0 {
            0.0
        } else {
            100.0 * (1.0 - idle.saturating_sub(old.idle) as f32 / elapsed as f32).clamp(0.0, 1.0)
        },
        ram: 100.0 * (1.0 - kb("MemAvailable:") as f32 / kb("MemTotal:").max(1) as f32),
        ..Default::default()
    };
    let uid = unsafe { libc::geteuid() };
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64;
    for entry in fs::read_dir("/proc")?.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        if !entry.metadata().is_ok_and(|m| m.uid() == uid) {
            continue;
        }
        let Ok(stat) = fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let Some((name, rest)) = stat.rsplit_once(')') else {
            continue;
        };
        let Some((_, name)) = name.split_once('(') else {
            continue;
        };
        let fields = rest.split_whitespace().collect::<Vec<_>>();
        if fields.len() < 22 {
            continue;
        }
        let number = |i: usize| fields[i].parse::<u64>().unwrap_or_default();
        let ticks = number(11) + number(12);
        let start = fields[19].to_owned();
        let key = (pid, start.clone());
        let delta = ticks.saturating_sub(*old.ticks.get(&key).unwrap_or(&ticks));
        next.ticks.insert(key, ticks);
        if !name.to_lowercase().contains(&query) && !pid.to_string().contains(&query) {
            continue;
        }
        let rss = number(21) * page / 1048576;
        data.max = data.max.max(rss);
        data.rows.push(Process {
            name: name.into(),
            pid,
            start,
            rss,
            cpu: 100.0 * delta as f32 / elapsed as f32,
        });
    }
    *old = next;
    data.rows.sort_by(|a, b| {
        let order = match sort {
            Sort::Name => a.name.cmp(&b.name),
            Sort::Pid => a.pid.cmp(&b.pid),
            Sort::Cpu => b.cpu.total_cmp(&a.cpu),
            Sort::Memory => b.rss.cmp(&a.rss),
        };
        (if reverse { order.reverse() } else { order }).then(a.pid.cmp(&b.pid))
    });
    data.count = data.rows.len();
    data.offset = offset.min(data.count.saturating_sub(1) / PAGE * PAGE);
    data.rows = data.rows.into_iter().skip(data.offset).take(PAGE).collect();
    Ok(data)
}
pub(in crate::control_panel) fn page() -> Div {
    let sample = Arc::new(Mutex::new(Sample::default()));
    let data = signal(Table::default());
    let sort = signal((Sort::Memory, false));
    let offset = signal(0usize);
    let filter = signal(String::new());
    let paused = signal(false);
    let busy = signal(false);
    let selected = signal(None::<Process>);
    let status = signal(String::new());
    let load = Rc::new(move || {
        if busy.get_untracked() {
            return;
        }
        let sample = sample.clone();
        let (key, reverse) = sort.get_untracked();
        let start = offset.get_untracked();
        let q = filter.get_untracked().to_lowercase();
        busy.set(true);
        crate::background::off_thread(
            move || read(&mut sample.lock().unwrap(), q, key, reverse, start),
            move |r| {
                if !busy.is_alive() {
                    return;
                }
                busy.set(false);
                match r {
                    Ok(table) => data.set_if_changed(table),
                    Err(e) => status.set(e.to_string()),
                }
            },
        );
    });
    let refresh = load.clone();
    crate::background::every(std::time::Duration::from_secs(2), move || {
        if !paused.get_untracked() && selected.with_untracked(Option::is_none) {
            refresh()
        }
    });
    load();
    let (frame, input) = field(filter, 180.0);
    let search = load.clone();
    let reset = load.clone();
    let mut header = line()
        .px(10.0_f32)
        .py(7.0_f32)
        .dyn_style(|s| s.bg(scheme().side_top));
    for (key, title, width) in [
        (Sort::Name, "Process", 0.0),
        (Sort::Pid, "PID", 68.0),
        (Sort::Cpu, "CPU", 108.0),
        (Sort::Memory, "Memory", 116.0),
    ] {
        let update = load.clone();
        let button = chip(
            move || {
                let (k, r) = sort.get();
                format!(
                    "{title}{}",
                    if k != key {
                        ""
                    } else if r ^ (key == Sort::Name || key == Sort::Pid) {
                        " ↑"
                    } else {
                        " ↓"
                    }
                )
            },
            move || sort.get().0 == key,
            move || {
                let (k, r) = sort.get_untracked();
                sort.set((key, k == key && !r));
                offset.set(0);
                update()
            },
        );
        header = header.child(if width == 0.0 {
            button.flex_1()
        } else {
            button.w(width)
        });
    }
    let previous = load.clone();
    let next = load.clone();
    let toolbar = row()
        .child(desktop_icon("computer", 32.0))
        .child(heading("Task Manager"))
        .child(div().flex_1())
        .child(cp_button(
            move || if paused.get() { "Resume" } else { "Pause" },
            move || {
                paused.update(|v| *v = !*v);
                load()
            },
        ));
    let view = column()
        .child(toolbar)
        .child(dyn_view(move || {
            data.with(|t| {
                line()
                    .child(metric("CPU", t.cpu, BLUE))
                    .child(metric("Memory", t.ram, GREEN))
                    .child(
                        panel()
                            .flex_1()
                            .child(note("Your processes"))
                            .child(title(t.count.to_string(), 22.0)),
                    )
            })
        }))
        .child(
            row()
                .child(frame.child(input.on_submit(move |_| {
                    offset.set(0);
                    search()
                })))
                .child(cp_button("Filter", move || {
                    offset.set(0);
                    reset()
                }))
                .child(div().flex_1())
                .child(cp_link("Previous", false, move || {
                    offset.set(data.with_untracked(|t| t.offset.saturating_sub(PAGE)));
                    previous()
                }))
                .child(note_text(move || {
                    data.with(|t| {
                        format!(
                            "{} / {}",
                            t.offset / PAGE + 1,
                            t.count.div_ceil(PAGE).max(1)
                        )
                    })
                }))
                .child(cp_link("Next", false, move || {
                    offset.set(data.with_untracked(|t| t.offset + PAGE));
                    next()
                })),
        );
    let table = panel()
        .p(0.0_f32)
        .gap(0.0_f32)
        .child(header.child(div().w(48.0)))
        .child(dyn_view(move || {
            let t = data.get();
            let mut list = column().gap(0.0_f32);
            for (i, p) in t.rows.into_iter().enumerate() {
                let protected = p.pid as u32 == std::process::id()
                    || p.pid == unsafe { libc::getppid() }
                    || p.name.trim_start_matches('.').starts_with("shoji_wm");
                let mut item = line()
                    .px(10.0_f32)
                    .h(34.0)
                    .dyn_style(move |s| if i % 2 == 1 { s.bg(scheme().page) } else { s })
                    .child(
                        line()
                            .flex_1()
                            .min_w(0.0)
                            .overflow_clip()
                            .child(desktop_icon("run", 16.0))
                            .child(title(p.name.clone(), 13.0)),
                    )
                    .child(note(p.pid.to_string()).w(68.0))
                    .child(usage(format!("{:.1}%", p.cpu), p.cpu / 100.0, BLUE).w(108.0))
                    .child(
                        usage(
                            format!("{} MiB", p.rss),
                            p.rss as f32 / t.max.max(1) as f32,
                            GREEN,
                        )
                        .w(116.0),
                    );
                item = item.child(if protected {
                    div().w(48.0)
                } else {
                    cp_link("End", false, move || selected.set(Some(p.clone()))).w(48.0)
                });
                list = list.child(item);
            }
            list
        }));
    view.child(dyn_view(move || {
        let Some(p) = selected.get() else {
            return note(
                "CPU shows total capacity. Memory bars compare processes by resident memory.",
            );
        };
        panel().child(
            row()
                .child(title(format!("End {} (PID {})?", p.name, p.pid), 14.0))
                .child(cp_button("End task", move || {
                    let p = p.clone();
                    selected.set(None);
                    crate::background::off_thread(
                        move || terminate(p.pid, &p.start),
                        move |r| {
                            if status.is_alive() {
                                status.set(r.map_or_else(
                                    |e| e.to_string(),
                                    |_| "Termination requested.".into(),
                                ))
                            }
                        },
                    );
                }))
                .child(cp_button("Cancel", move || selected.set(None))),
        )
    }))
    .child(table)
    .child(note_text(move || status.get()))
}
