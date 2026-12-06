//! Process launcher — a keyboard Task Manager. Enter force-quits.

use super::{ExecResult, Item, acc, act, human_bytes};
use crate::state::APP;
use crate::{launch, win, wm};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::Instant;
use sysinfo::{ProcessesToUpdate, System};
use tachyon_core::fuzzy;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_TERMINATE, TerminateProcess};

#[derive(Clone)]
struct Proc {
    pid: u32,
    parent: Option<u32>,
    name: String,
    path: String,
    mem: u64,
    cpu: f32,
}

#[derive(Clone)]
struct Row {
    id: String,
    name: String,
    pids: Vec<u32>,
    path: String,
    title: String,
    mem: u64,
    cpu: f32,
}

static SYS: Mutex<Option<(System, Instant)>> = Mutex::new(None);

/// Warm up CPU sampling (needs two refreshes).
pub fn prime() {
    std::thread::spawn(|| {
        snapshot(true);
    });
}

fn snapshot(force: bool) -> Vec<Proc> {
    let mut g = SYS.lock();
    if g.is_none() {
        if let Ok(mut s) = System::new() {
            s.refresh_processes(ProcessesToUpdate::All, true);
            *g = Some((s, Instant::now()));
            drop(g);
            std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
            g = SYS.lock();
        }
    }
    let Some((sys, at)) = g.as_mut() else { return vec![] };
    if force || at.elapsed().as_millis() > 600 {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        *at = Instant::now();
    }
    let ncpu = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
    sys.processes()
        .values()
        .map(|p| Proc {
            pid: p.pid().as_u32(),
            parent: p.parent().map(|x| x.as_u32()),
            name: p.name().to_string_lossy().to_string(),
            path: p.exe().map(|e| e.to_string_lossy().to_string()).unwrap_or_default(),
            mem: p.memory(),
            cpu: p.cpu_usage() / ncpu,
        })
        .filter(|p| p.pid != 0)
        .collect()
}

fn titles() -> HashMap<u32, String> {
    let mut m = HashMap::new();
    for h in wm::app_windows() {
        m.entry(win::window_pid(h)).or_insert_with(|| win::window_title(h));
    }
    m
}

fn rows() -> Vec<Row> {
    let procs = snapshot(false);
    let t = titles();
    let group = APP.config.load().tools.processes.group_by_name;
    if !group {
        return procs
            .into_iter()
            .map(|p| Row {
                id: format!("pid:{}", p.pid),
                title: t.get(&p.pid).cloned().unwrap_or_default(),
                name: p.name,
                pids: vec![p.pid],
                path: p.path,
                mem: p.mem,
                cpu: p.cpu,
            })
            .collect();
    }
    let mut map: HashMap<String, Row> = HashMap::new();
    for p in procs {
        let key = p.name.to_lowercase();
        let e = map.entry(key.clone()).or_insert_with(|| Row {
            id: format!("name:{key}"),
            name: p.name.clone(),
            pids: vec![],
            path: p.path.clone(),
            title: String::new(),
            mem: 0,
            cpu: 0.0,
        });
        e.pids.push(p.pid);
        e.mem += p.mem;
        e.cpu += p.cpu;
        if e.title.is_empty() {
            if let Some(tt) = t.get(&p.pid) {
                e.title = tt.clone();
            }
        }
        if e.path.is_empty() {
            e.path = p.path;
        }
    }
    map.into_values().collect()
}

pub fn query(q: &str, limit: usize) -> (Vec<Item>, Option<String>) {
    let mut rows = rows();
    let total_mem: u64 = rows.iter().map(|r| r.mem).sum();
    let total_cpu: f32 = rows.iter().map(|r| r.cpu).sum();
    let count: usize = rows.iter().map(|r| r.pids.len()).sum();
    let ranked: Vec<(usize, Vec<u32>)> = if q.trim().is_empty() {
        rows.sort_by(|a, b| {
            b.cpu
                .partial_cmp(&a.cpu)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.mem.cmp(&a.mem))
        });
        (0..rows.len().min(limit)).map(|i| (i, vec![])).collect()
    } else {
        fuzzy::rank_multi(&rows, |r| (r.name.as_str(), r.title.as_str()), q, limit)
            .into_iter()
            .map(|h| (h.index, h.indices))
            .collect()
    };
    let protected = protected_names();
    let items = ranked
        .into_iter()
        .map(|(i, hl)| {
            let r = &rows[i];
            let mut accessories = vec![
                acc(format!("{:.1}%", r.cpu), if r.cpu >= 20.0 { "warn" } else { "muted" }),
                acc(human_bytes(r.mem), if r.mem > 2 << 30 { "warn" } else { "default" }),
            ];
            if r.pids.len() == 1 {
                accessories.push(acc(format!("PID {}", r.pids[0]), "muted"));
            }
            if protected.contains(&r.name.to_lowercase()) {
                accessories.push(acc("Protected", "accent"));
            }
            let title = if r.pids.len() > 1 {
                format!("{}  ×{}", r.name, r.pids.len())
            } else {
                r.name.clone()
            };
            Item {
                id: r.id.clone(),
                title,
                subtitle: Some(if r.title.is_empty() { r.path.clone() } else { r.title.clone() }),
                icon_key: if r.path.is_empty() { None } else { Some(r.path.clone()) },
                icon: if r.path.is_empty() { Some("lucide:cpu".into()) } else { None },
                accessories,
                highlight: hl,
                actions: vec![
                    act("kill", "Force Quit", "Enter"),
                    act("killtree", "Kill Process Tree", "Shift+Enter"),
                    act("reveal", "Open File Location", "Ctrl+O"),
                    act("copy", "Copy Path", "Ctrl+C"),
                ],
                ..Default::default()
            }
        })
        .collect();
    let status = format!("{count} processes · CPU {:.0}% · {}", total_cpu.min(100.0), human_bytes(total_mem));
    (items, Some(status))
}

fn protected_names() -> Vec<String> {
    APP.config
        .load()
        .tools
        .processes
        .protected
        .iter()
        .map(|s| s.to_lowercase())
        .collect()
}

fn find(id: &str) -> Option<Row> {
    rows().into_iter().find(|r| r.id == id)
}

fn kill_pids(pids: &[u32]) -> (usize, usize) {
    let me = unsafe { GetCurrentProcessId() };
    let mut ok = 0;
    let mut fail = 0;
    for &pid in pids {
        if pid == me || pid <= 4 {
            fail += 1;
            continue;
        }
        unsafe {
            match OpenProcess(PROCESS_TERMINATE, false, pid) {
                Ok(h) => {
                    if TerminateProcess(h, 1).is_ok() {
                        ok += 1;
                    } else {
                        fail += 1;
                    }
                    let _ = CloseHandle(h);
                }
                Err(_) => fail += 1,
            }
        }
    }
    (ok, fail)
}

fn descendants(root: &[u32]) -> Vec<u32> {
    let procs = snapshot(true);
    let mut out: Vec<u32> = root.to_vec();
    let mut i = 0;
    while i < out.len() {
        let p = out[i];
        for c in procs.iter().filter(|x| x.parent == Some(p)) {
            if !out.contains(&c.pid) {
                out.push(c.pid);
            }
        }
        i += 1;
    }
    // children first
    out.reverse();
    out
}

fn report(name: &str, ok: usize, fail: usize) -> String {
    match (ok, fail) {
        (0, _) => format!("Could not kill {name} (access denied?)"),
        (n, 0) => format!("Killed {name}{}", if n > 1 { format!(" ({n} processes)") } else { String::new() }),
        (n, f) => format!("Killed {n} of {} {name} processes", n + f),
    }
}

pub fn kill_by_name(name: &str) -> String {
    let n = name.to_lowercase();
    if protected_names().contains(&n) {
        return format!("{name} is protected");
    }
    let pids: Vec<u32> = snapshot(true)
        .into_iter()
        .filter(|p| p.name.to_lowercase() == n)
        .map(|p| p.pid)
        .collect();
    let (ok, fail) = kill_pids(&pids);
    report(name, ok, fail)
}

pub fn execute(id: &str, action: &str) -> ExecResult {
    let Some(r) = find(id) else {
        return ExecResult::refresh(Some("Process already exited".into()));
    };
    match action {
        "copy" => super::copy(&r.path),
        "reveal" => {
            if !r.path.is_empty() {
                let _ = launch::reveal(&r.path);
            }
            ExecResult::default()
        }
        "kill" | "killtree" => {
            if protected_names().contains(&r.name.to_lowercase()) {
                return ExecResult::msg(format!("{} is protected (killing it would crash Windows)", r.name));
            }
            let pids = if action == "killtree" {
                descendants(&r.pids)
            } else {
                r.pids.clone()
            };
            let (ok, fail) = kill_pids(&pids);
            std::thread::sleep(std::time::Duration::from_millis(120));
            snapshot(true);
            ExecResult::refresh(Some(report(&r.name, ok, fail)))
        }
        _ => ExecResult::default(),
    }
}
