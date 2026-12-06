//! Command palette catalog: every built-in action with an English title and
//! search keywords (Japanese keywords too, so `左半分` finds "Left Half").

use crate::action::Action;
use crate::layout;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandDef {
    pub id: String,
    pub title: String,
    pub category: &'static str,
    pub keywords: String,
    #[serde(skip)]
    pub action: Action,
}

fn c(id: &str, title: &str, category: &'static str, keywords: &str, action: Action) -> CommandDef {
    CommandDef {
        id: id.into(),
        title: title.into(),
        category,
        keywords: keywords.into(),
        action,
    }
}

fn ja_layout(name: &str) -> &'static str {
    match name {
        "leftHalf" => "左半分 ひだり",
        "rightHalf" => "右半分 みぎ",
        "topHalf" => "上半分 うえ",
        "bottomHalf" => "下半分 した",
        "centerHalf" => "中央 半分",
        "topLeft" => "左上 4分割",
        "topRight" => "右上 4分割",
        "bottomLeft" => "左下 4分割",
        "bottomRight" => "右下 4分割",
        n if n.contains("Third") => "3分割",
        n if n.contains("Sixth") => "6分割",
        n if n.contains("Eighth") => "8分割",
        n if n.contains("Quarter") => "4分割 縦",
        _ => "",
    }
}

pub fn catalog(desktop_count: u32) -> Vec<CommandDef> {
    let mut v = vec![];
    for (name, title) in layout::NAMED {
        v.push(c(
            &format!("window.snap.{name}"),
            title,
            "Window",
            &format!("snap move resize {name} {}", ja_layout(name)),
            Action::WindowSnap {
                layout: name.to_string(),
                cycle: false,
            },
        ));
    }
    v.extend([
        c(
            "window.maximize",
            "Maximize",
            "Window",
            "fullscreen max 最大化",
            Action::WindowMaximize,
        ),
        c(
            "window.almostMaximize",
            "Almost Maximize",
            "Window",
            "almost 最大化",
            Action::WindowAlmostMaximize,
        ),
        c("window.minimize", "Minimize", "Window", "最小化", Action::WindowMinimize),
        c("window.restore", "Restore", "Window", "元に戻す", Action::WindowRestore),
        c("window.center", "Center", "Window", "中央", Action::WindowCenter),
        c("window.close", "Close Window", "Window", "閉じる", Action::WindowClose),
        c("window.hide", "Hide Window", "Window", "非表示 隠す", Action::WindowHide),
        c(
            "window.unhideAll",
            "Show Hidden Windows",
            "Window",
            "unhide 再表示",
            Action::WindowUnhideAll,
        ),
        c(
            "window.nextMonitor",
            "Move to Next Display",
            "Window",
            "monitor screen 次のモニター",
            Action::WindowNextMonitor,
        ),
        c(
            "window.prevMonitor",
            "Move to Previous Display",
            "Window",
            "monitor screen 前のモニター",
            Action::WindowPrevMonitor,
        ),
        c(
            "window.toggleTopmost",
            "Toggle Always on Top",
            "Window",
            "pin topmost 最前面",
            Action::WindowToggleTopmost,
        ),
    ]);
    let n = desktop_count.clamp(1, 9);
    for i in 1..=n {
        v.push(c(
            &format!("desktop.switch.{i}"),
            &format!("Switch to Desktop {i}"),
            "Desktop",
            &format!("space デスクトップ {i}"),
            Action::DesktopSwitch { index: i },
        ));
    }
    for i in 1..=n {
        v.push(c(
            &format!("desktop.move.{i}"),
            &format!("Move Window to Desktop {i}"),
            "Desktop",
            &format!("send space デスクトップ 移動 {i}"),
            Action::DesktopMoveWindow { index: i, follow: true },
        ));
    }
    v.extend([
        c(
            "desktop.next",
            "Next Desktop",
            "Desktop",
            "space 次のデスクトップ",
            Action::DesktopNext,
        ),
        c(
            "desktop.prev",
            "Previous Desktop",
            "Desktop",
            "space 前のデスクトップ",
            Action::DesktopPrev,
        ),
        c(
            "desktop.togglePin",
            "Show Window on All Desktops",
            "Desktop",
            "pin sticky 全デスクトップ",
            Action::DesktopTogglePin,
        ),
        c(
            "desktop.create",
            "New Desktop",
            "Desktop",
            "create add 新しいデスクトップ",
            Action::DesktopCreate,
        ),
        c(
            "desktop.remove",
            "Close Current Desktop",
            "Desktop",
            "remove delete デスクトップを閉じる",
            Action::DesktopRemove,
        ),
    ]);
    for (tool, title, kw) in [
        ("apps", "Search Applications", "launch app アプリ"),
        ("windows", "Switch Windows", "window switcher ウィンドウ"),
        (
            "processes",
            "Search Processes",
            "task manager kill force quit プロセス タスクマネージャー",
        ),
        ("folders", "Search Folders", "directory explorer フォルダ"),
        ("browser", "Search Bookmarks", "brave bookmark reading list ブックマーク"),
        ("translate", "Translate", "google 翻訳"),
        ("clipboard", "Clipboard History", "paste history クリップボード"),
        ("snippets", "Search Snippets", "text expand スニペット"),
    ] {
        v.push(c(
            &format!("tool.{tool}"),
            title,
            "Launcher",
            kw,
            Action::ToolOpen { tool: tool.into() },
        ));
    }
    v.extend([
        c(
            "app.openSettings",
            "Tachyon Settings",
            "Tachyon",
            "preferences config 設定",
            Action::AppOpenSettings,
        ),
        c(
            "app.reloadConfig",
            "Reload Config",
            "Tachyon",
            "reload 再読み込み",
            Action::AppReloadConfig,
        ),
        c(
            "app.openConfigFolder",
            "Open Config Folder",
            "Tachyon",
            "json 設定フォルダ",
            Action::AppOpenConfigFolder,
        ),
        c(
            "app.toggleHooks",
            "Pause / Resume Keyboard & Mouse Hooks",
            "Tachyon",
            "pause disable 一時停止",
            Action::AppToggleHooks,
        ),
        c("app.quit", "Quit Tachyon", "Tachyon", "exit 終了", Action::AppQuit),
        c("system.lock", "Lock Screen", "System", "lock ロック", Action::SystemLock),
        c("system.sleep", "Sleep", "System", "suspend スリープ", Action::SystemSleep),
        c("system.restart", "Restart", "System", "reboot 再起動", Action::SystemRestart),
        c(
            "system.shutdown",
            "Shut Down",
            "System",
            "power off シャットダウン",
            Action::SystemShutdown,
        ),
        c(
            "system.signOut",
            "Sign Out",
            "System",
            "log off サインアウト",
            Action::SystemSignOut,
        ),
        c(
            "system.emptyRecycleBin",
            "Empty Recycle Bin",
            "System",
            "trash ごみ箱",
            Action::SystemEmptyRecycleBin,
        ),
    ]);
    v
}
