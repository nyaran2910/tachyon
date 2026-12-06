//! Start at logon with highest privileges via Task Scheduler (the Run key
//! cannot start elevated apps). Only managed when running elevated.

use crate::state::APP;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicU8, Ordering};

const TASK: &str = "Tachyon";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// 0 = unknown, 1 = enabled, 2 = disabled (avoid re-running schtasks on every reload)
static LAST: AtomicU8 = AtomicU8::new(0);

fn schtasks(args: &[&str]) -> bool {
    Command::new("schtasks.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn is_registered() -> bool {
    schtasks(&["/Query", "/TN", TASK])
}

fn xml(exe: &str, user: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Start Tachyon at logon</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT3S</Delay></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{exe}"</Command></Exec></Actions>
</Task>"#,
        exe = esc(exe),
        user = esc(user)
    )
}

pub fn sync(enabled: bool) {
    if std::env::var("TACHYON_NO_AUTOSTART").map(|v| v == "1").unwrap_or(false) || !APP.status.lock().elevated {
        return;
    }
    let want = if enabled { 1 } else { 2 };
    if LAST.swap(want, Ordering::SeqCst) == want {
        return;
    }
    std::thread::spawn(move || {
        if enabled {
            let Ok(exe) = std::env::current_exe() else { return };
            let user = format!(
                "{}\\{}",
                std::env::var("USERDOMAIN").unwrap_or_default(),
                std::env::var("USERNAME").unwrap_or_default()
            );
            let path = crate::paths::data_dir().join("tachyon-task.xml");
            // schtasks wants UTF-16 for an encoding="UTF-16" declaration
            let mut bytes = vec![0xFF, 0xFE];
            for u in xml(&exe.to_string_lossy(), &user).encode_utf16() {
                bytes.extend_from_slice(&u.to_le_bytes());
            }
            if std::fs::write(&path, bytes).is_ok() {
                let ok = schtasks(&["/Create", "/F", "/TN", TASK, "/XML", &path.to_string_lossy()]);
                tracing::info!("autostart task registered: {ok}");
                let _ = std::fs::remove_file(path);
            }
        } else if is_registered() {
            let ok = schtasks(&["/Delete", "/F", "/TN", TASK]);
            tracing::info!("autostart task removed: {ok}");
        }
    });
}
