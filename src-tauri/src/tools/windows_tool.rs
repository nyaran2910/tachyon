//! Window switcher across all virtual desktops.

use super::{ExecResult, Item, acc, act};
use crate::state::APP;
use crate::{desktops, popup, win, wm};
use tachyon_core::fuzzy;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, PostMessageW, SC_CLOSE, SC_MINIMIZE, WM_SYSCOMMAND};

struct Win {
    hwnd: isize,
    title: String,
    exe: String,
    path: String,
    desktop: Option<u32>,
    minimized: bool,
}

fn list() -> Vec<Win> {
    let only_current = APP.config.load().tools.windows.current_desktop_only;
    let cur = desktops::current().map(|c| c + 1);
    wm::app_windows()
        .into_iter()
        .filter_map(|h| {
            let pid = win::window_pid(h);
            let path = win::process_path(pid).unwrap_or_default();
            let desktop = desktops::desktop_of(h);
            if only_current && desktop.is_some() && desktop != cur {
                return None;
            }
            Some(Win {
                hwnd: win::hval(h),
                title: win::window_title(h),
                exe: win::file_name(&path),
                path,
                desktop,
                minimized: unsafe { IsIconic(h).as_bool() },
            })
        })
        .collect()
}

pub fn query(q: &str, limit: usize) -> Vec<Item> {
    let wins = list();
    let cur = desktops::current().map(|c| c + 1);
    let hits = fuzzy::rank_multi(&wins, |w| (w.title.as_str(), w.exe.as_str()), q, limit);
    hits.into_iter()
        .map(|h| {
            let w = &wins[h.index];
            let mut accessories = vec![];
            if w.minimized {
                accessories.push(acc("Minimized", "muted"));
            }
            if let Some(d) = w.desktop {
                accessories.push(acc(format!("Desktop {d}"), if Some(d) == cur { "default" } else { "accent" }));
            }
            Item {
                id: w.hwnd.to_string(),
                title: w.title.clone(),
                subtitle: Some(w.exe.clone()),
                icon_key: if w.path.is_empty() { None } else { Some(w.path.clone()) },
                accessories,
                highlight: h.indices,
                actions: vec![
                    act("focus", "Switch to Window", "Enter"),
                    act("close", "Close Window", "Ctrl+W"),
                    act("minimize", "Minimize", "Ctrl+M"),
                ],
                ..Default::default()
            }
        })
        .collect()
}

pub fn execute(id: &str, action: &str) -> ExecResult {
    let Ok(v) = id.parse::<isize>() else { return ExecResult::default() };
    let h = win::hwnd(v);
    match action {
        "close" => unsafe {
            let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
            std::thread::sleep(std::time::Duration::from_millis(150));
            ExecResult::refresh(None)
        },
        "minimize" => unsafe {
            let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
            ExecResult::refresh(None)
        },
        _ => {
            popup::hide(false);
            desktops::switch_to_window(h);
            ExecResult::closed()
        }
    }
}
