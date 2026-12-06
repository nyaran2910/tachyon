//! Process-wide state. Hook callbacks are plain `extern "system"` functions, so
//! shared state lives in one static that is cheap to read from any thread
//! (`ArcSwap` for lock-free config reads inside the keyboard hook).

use arc_swap::ArcSwap;
use crossbeam_channel::{Receiver, Sender, unbounded};
use parking_lot::Mutex;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32};
use std::sync::{LazyLock, OnceLock};
use tachyon_core::Action;
use tachyon_core::config::{Config, ConfigError};
use tachyon_core::engine::{Compiled, Foreground};
use tachyon_core::snippets::Snippet;
use tauri::AppHandle;

/// Work for the dispatcher thread.
#[derive(Debug, Clone)]
pub enum Job {
    Action(Action),
    /// Set IME open status for the focused window.
    ImeSet(bool),
    /// Key event for the settings key tester.
    KeyEvent {
        vk: u16,
        down: bool,
    },
    /// A new top-level window appeared (virtual desktop rules).
    NewWindow(isize),
    /// Show an on-screen message.
    Osd(String),
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub config_error: Option<ConfigError>,
    pub snippets_error: Option<String>,
    pub warnings: Vec<String>,
    pub hooks_paused: bool,
    pub elevated: bool,
    pub virtual_desktops_ok: bool,
    pub virtual_desktops_error: Option<String>,
}

pub struct App {
    pub handle: OnceLock<AppHandle>,
    pub config: ArcSwap<Config>,
    pub compiled: ArcSwap<Compiled>,
    pub snippets: ArcSwap<Vec<Snippet>>,
    pub foreground: ArcSwap<Foreground>,
    /// HKL of the foreground thread (for snippet keyword chars).
    pub foreground_hkl: AtomicIsize,
    /// Last foreground window that is not one of ours.
    pub last_external_hwnd: AtomicIsize,
    pub hooks_paused: AtomicBool,
    pub key_tester: AtomicBool,
    /// Settings is recording a shortcut: swallow key-downs, report them.
    pub key_capture: AtomicBool,
    pub hook_thread_id: AtomicU32,
    pub status: Mutex<Status>,
    pub jobs: (Sender<Job>, Receiver<Job>),
    pub quitting: AtomicBool,
}

pub static APP: LazyLock<App> = LazyLock::new(|| App {
    handle: OnceLock::new(),
    config: ArcSwap::from_pointee(Config::default()),
    compiled: ArcSwap::from_pointee(Compiled::default()),
    snippets: ArcSwap::from_pointee(vec![]),
    foreground: ArcSwap::from_pointee(Foreground::default()),
    foreground_hkl: AtomicIsize::new(0),
    last_external_hwnd: AtomicIsize::new(0),
    hooks_paused: AtomicBool::new(false),
    key_tester: AtomicBool::new(false),
    key_capture: AtomicBool::new(false),
    hook_thread_id: AtomicU32::new(0),
    status: Mutex::new(Status::default()),
    jobs: unbounded(),
    quitting: AtomicBool::new(false),
});

pub fn dispatch(job: Job) {
    let _ = APP.jobs.0.send(job);
}

pub fn run_action(a: Action) {
    dispatch(Job::Action(a));
}

pub fn handle() -> Option<&'static AppHandle> {
    APP.handle.get()
}
