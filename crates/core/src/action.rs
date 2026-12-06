//! The single `Action` type that every trigger (hotkeys, gestures, command palette,
//! tray, macros) resolves to.
//!
//! In JSON an action is either a bare string for argument-less actions
//! (`"window.maximize"`) or an object tagged by `type`
//! (`{ "type": "window.snap", "layout": "leftHalf" }`).

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;

fn is_false(b: &bool) -> bool {
    !*b
}
fn one() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type")]
pub enum Action {
    // ---------------------------------------------------------------- window
    /// Snap the active window to a named layout (see docs for names: leftHalf, topRight, leftThird, topLeftSixth, ...).
    #[serde(rename = "window.snap")]
    WindowSnap {
        layout: String,
        /// Repeat presses cycle 1/2 -> 2/3 -> 1/3 (halves) like Rectangle.
        #[serde(default, skip_serializing_if = "is_false")]
        cycle: bool,
    },
    /// Place the active window on a grid cell. `x`/`y` are 0-based cell indices.
    #[serde(rename = "window.grid")]
    WindowGrid {
        cols: u32,
        rows: u32,
        x: u32,
        y: u32,
        #[serde(default = "one")]
        w: u32,
        #[serde(default = "one")]
        h: u32,
    },
    #[serde(rename = "window.maximize")]
    WindowMaximize,
    #[serde(rename = "window.toggleMaximize")]
    WindowToggleMaximize,
    #[serde(rename = "window.almostMaximize")]
    WindowAlmostMaximize,
    #[serde(rename = "window.minimize")]
    WindowMinimize,
    #[serde(rename = "window.restore")]
    WindowRestore,
    #[serde(rename = "window.close")]
    WindowClose,
    #[serde(rename = "window.center")]
    WindowCenter,
    /// Hide the window completely (it disappears from the taskbar). Restore with `window.unhideAll`.
    #[serde(rename = "window.hide")]
    WindowHide,
    #[serde(rename = "window.unhideAll")]
    WindowUnhideAll,
    #[serde(rename = "window.nextMonitor")]
    WindowNextMonitor,
    #[serde(rename = "window.prevMonitor")]
    WindowPrevMonitor,
    #[serde(rename = "window.toggleTopmost")]
    WindowToggleTopmost,
    #[serde(rename = "window.nudge")]
    WindowNudge { dx: i32, dy: i32 },

    // ---------------------------------------------------------------- virtual desktops
    /// Switch to desktop N (1-based).
    #[serde(rename = "desktop.switch")]
    DesktopSwitch { index: u32 },
    #[serde(rename = "desktop.next")]
    DesktopNext,
    #[serde(rename = "desktop.prev")]
    DesktopPrev,
    /// Move the active window to desktop N (1-based). `follow` switches there too.
    #[serde(rename = "desktop.moveWindow")]
    DesktopMoveWindow {
        index: u32,
        #[serde(default, skip_serializing_if = "is_false")]
        follow: bool,
    },
    #[serde(rename = "desktop.moveWindowNext")]
    DesktopMoveWindowNext {
        #[serde(default, skip_serializing_if = "is_false")]
        follow: bool,
    },
    #[serde(rename = "desktop.moveWindowPrev")]
    DesktopMoveWindowPrev {
        #[serde(default, skip_serializing_if = "is_false")]
        follow: bool,
    },
    /// Toggle "show this window on all desktops".
    #[serde(rename = "desktop.togglePin")]
    DesktopTogglePin,
    #[serde(rename = "desktop.create")]
    DesktopCreate,
    #[serde(rename = "desktop.remove")]
    DesktopRemove,

    // ---------------------------------------------------------------- launchers
    /// Open a launcher: apps, commands, windows, processes, folders, browser, clipboard, snippets, translate.
    #[serde(rename = "tool.open")]
    ToolOpen { tool: String },

    // ---------------------------------------------------------------- input
    /// Send keys. Comma separated sequence: `"Shift+End, Ctrl+X"`.
    #[serde(rename = "keys.send")]
    KeysSend { keys: String },
    /// Type text (Unicode).
    #[serde(rename = "text.type")]
    TextType { text: String },
    #[serde(rename = "macro")]
    Macro { steps: Vec<ActionSpec> },
    #[serde(rename = "delay")]
    Delay { ms: u64 },
    #[serde(rename = "layer.toggle")]
    LayerToggle { layer: String },

    // ---------------------------------------------------------------- programs
    /// Run a program. Runs un-elevated unless `elevated` is true (asks for confirmation once).
    #[serde(rename = "run")]
    Run {
        path: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        elevated: bool,
    },
    /// Open a URL, file or folder with its default handler (un-elevated).
    #[serde(rename = "open")]
    Open { target: String },
    /// Force-kill every process with this executable name.
    #[serde(rename = "process.kill")]
    ProcessKill { name: String },

    // ---------------------------------------------------------------- clipboard / snippets
    #[serde(rename = "snippet.expand")]
    SnippetExpand { id: String },
    #[serde(rename = "clipboard.pastePlain")]
    ClipboardPastePlain,

    // ---------------------------------------------------------------- app
    #[serde(rename = "app.openSettings")]
    AppOpenSettings,
    #[serde(rename = "app.reloadConfig")]
    AppReloadConfig,
    #[serde(rename = "app.toggleHooks")]
    AppToggleHooks,
    #[serde(rename = "app.openConfigFolder")]
    AppOpenConfigFolder,
    #[serde(rename = "app.quit")]
    AppQuit,

    // ---------------------------------------------------------------- system
    #[serde(rename = "system.lock")]
    SystemLock,
    #[serde(rename = "system.sleep")]
    SystemSleep,
    #[serde(rename = "system.shutdown")]
    SystemShutdown,
    #[serde(rename = "system.restart")]
    SystemRestart,
    #[serde(rename = "system.signOut")]
    SystemSignOut,
    #[serde(rename = "system.emptyRecycleBin")]
    SystemEmptyRecycleBin,

    // ---------------------------------------------------------------- internal (never in config)
    #[serde(skip)]
    #[schemars(skip)]
    Internal(InternalAction),
}

/// Actions produced by the engine itself.
#[derive(Clone, Debug, PartialEq)]
pub enum InternalAction {
    /// Snippet keyword typed: erase `erase` chars and insert the snippet.
    SnippetAutoExpand { id: String, erase: usize },
    /// Emergency stop toggled; `paused` is the new state.
    HooksPaused(bool),
}

/// Names of actions that take no arguments (usable as bare strings).
pub const UNIT_ACTIONS: &[&str] = &[
    "window.maximize",
    "window.toggleMaximize",
    "window.almostMaximize",
    "window.minimize",
    "window.restore",
    "window.close",
    "window.center",
    "window.hide",
    "window.unhideAll",
    "window.nextMonitor",
    "window.prevMonitor",
    "window.toggleTopmost",
    "desktop.next",
    "desktop.prev",
    "desktop.togglePin",
    "desktop.create",
    "desktop.remove",
    "clipboard.pastePlain",
    "app.openSettings",
    "app.reloadConfig",
    "app.toggleHooks",
    "app.openConfigFolder",
    "app.quit",
    "system.lock",
    "system.sleep",
    "system.shutdown",
    "system.restart",
    "system.signOut",
    "system.emptyRecycleBin",
];

/// An action as written in config: bare string or tagged object.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionSpec(pub Action);

impl From<Action> for ActionSpec {
    fn from(a: Action) -> Self {
        ActionSpec(a)
    }
}

impl<'de> Deserialize<'de> for ActionSpec {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        let v = match v {
            serde_json::Value::String(s) => serde_json::json!({ "type": s }),
            other => other,
        };
        Action::deserialize(v).map(ActionSpec).map_err(serde::de::Error::custom)
    }
}

impl Serialize for ActionSpec {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let v = serde_json::to_value(&self.0).map_err(serde::ser::Error::custom)?;
        if let serde_json::Value::Object(map) = &v {
            if map.len() == 1 {
                if let Some(serde_json::Value::String(t)) = map.get("type") {
                    return s.serialize_str(t);
                }
            }
        }
        v.serialize(s)
    }
}

impl JsonSchema for ActionSpec {
    fn schema_name() -> Cow<'static, str> {
        "ActionSpec".into()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let full = generator.subschema_for::<Action>();
        json_schema!({
            "description": "An action: a bare string for argument-less actions, or an object with `type`.",
            "anyOf": [
                { "type": "string", "enum": UNIT_ACTIONS },
                full
            ]
        })
    }
}

impl Action {
    pub fn parse_json(v: serde_json::Value) -> Result<Action, String> {
        serde_json::from_value::<ActionSpec>(v).map(|s| s.0).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_and_object_forms() {
        let a: ActionSpec = serde_json::from_str(r#""window.maximize""#).unwrap();
        assert_eq!(a.0, Action::WindowMaximize);
        let b: ActionSpec = serde_json::from_str(r#"{"type":"desktop.switch","index":3}"#).unwrap();
        assert_eq!(b.0, Action::DesktopSwitch { index: 3 });
        assert_eq!(serde_json::to_string(&a).unwrap(), r#""window.maximize""#);
        let m: ActionSpec = serde_json::from_str(r#"{"type":"macro","steps":["window.center",{"type":"delay","ms":50}]}"#).unwrap();
        match m.0 {
            Action::Macro { steps } => assert_eq!(steps.len(), 2),
            _ => panic!(),
        }
    }
}
