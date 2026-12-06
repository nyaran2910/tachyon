//! Starting programs / opening things.
//!
//! Tachyon runs elevated, and children inherit that. To start things as the
//! normal user we ask the desktop Explorer (which runs un-elevated) to do the
//! ShellExecute for us (IShellDispatch2::ShellExecute via the desktop view).

use crate::state::APP;
use crate::win;
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, IDispatch, IServiceProvider};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BSTR, Interface, PCWSTR};

fn elevated() -> bool {
    APP.status.lock().elevated
}

fn shell_execute(verb: &str, file: &str, args: &str, dir: Option<&str>) -> Result<(), String> {
    let v = win::wide(verb);
    let f = win::wide(file);
    let a = win::wide(args);
    let d = dir.map(win::wide);
    let r = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(v.as_ptr()),
            PCWSTR(f.as_ptr()),
            if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) },
            d.as_ref().map(|d| PCWSTR(d.as_ptr())).unwrap_or(PCWSTR::null()),
            SW_SHOWNORMAL,
        )
    };
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecute failed ({}) for {file}", r.0 as isize))
    }
}

/// ShellExecute through the (un-elevated) desktop shell.
fn shell_execute_unelevated(file: &str, args: &str, dir: Option<&str>) -> Result<(), String> {
    let file = file.to_string();
    let args = args.to_string();
    let dir = dir.map(|s| s.to_string());
    win::with_com(move || unsafe {
        let run = || -> windows::core::Result<()> {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let loc = VARIANT::from(CSIDL_DESKTOP as i32);
            let empty = VARIANT::default();
            let mut hwnd = 0i32;
            let disp: IDispatch = windows.FindWindowSW(&loc, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
            let sp: IServiceProvider = disp.cast()?;
            let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser)?;
            let view: IShellView = browser.QueryActiveShellView()?;
            let bg: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
            let folder: IShellFolderViewDual = bg.cast()?;
            let app: IDispatch = folder.Application()?;
            let shell: IShellDispatch2 = app.cast()?;
            shell.ShellExecute(
                &BSTR::from(file.as_str()),
                &VARIANT::from(args.as_str()),
                &VARIANT::from(dir.as_deref().unwrap_or("")),
                &VARIANT::from("open"),
                &VARIANT::from(1i32),
            )
        };
        run().map_err(|e| e.to_string())
    })
    .unwrap_or_else(|| Err("COM thread failed".into()))
}

/// Open a URL, file, folder or `shell:` path as the normal user.
pub fn open(target: &str) -> Result<(), String> {
    let target = crate::paths::expand_env(target);
    if elevated() {
        match shell_execute_unelevated(&target, "", None) {
            Ok(()) => return Ok(()),
            Err(e) => tracing::warn!("un-elevated open failed ({e}); falling back"),
        }
    }
    shell_execute("open", &target, "", None)
}

/// Run a program. `elevated` keeps admin rights (UAC prompt if we are not elevated).
pub fn run(path: &str, args: &[String], cwd: Option<&str>, as_admin: bool) -> Result<(), String> {
    let path = crate::paths::expand_env(path);
    let joined = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ");
    let cwd = cwd.map(crate::paths::expand_env);
    if as_admin {
        return shell_execute("runas", &path, &joined, cwd.as_deref());
    }
    if elevated() {
        match shell_execute_unelevated(&path, &joined, cwd.as_deref()) {
            Ok(()) => return Ok(()),
            Err(e) => tracing::warn!("un-elevated run failed ({e}); falling back"),
        }
    }
    shell_execute("open", &path, &joined, cwd.as_deref())
}

fn quote(a: &str) -> String {
    if a.is_empty() || a.contains([' ', '\t', '"']) {
        format!("\"{}\"", a.replace('"', "\\\""))
    } else {
        a.to_string()
    }
}

/// Launch an entry of shell:AppsFolder (Win32 shortcut or UWP app).
pub fn launch_app(parsing_name: &str, as_admin: bool) -> Result<(), String> {
    let target = format!("shell:AppsFolder\\{parsing_name}");
    if as_admin {
        return shell_execute("runas", &target, "", None);
    }
    open(&target)
}

/// Show a file/folder selected in Explorer.
pub fn reveal(path: &str) -> Result<(), String> {
    run("explorer.exe", &[format!("/select,{path}")], None, false)
}
