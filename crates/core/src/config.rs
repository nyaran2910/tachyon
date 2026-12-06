//! `config.json` data model. Field names are camelCase in JSON.
//!
//! Sections that are missing entirely fall back to the shipped defaults
//! (`default_config.json`); fields missing inside a section fall back to
//! simple per-field defaults.

use crate::action::ActionSpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub const DEFAULT_CONFIG_JSON: &str = include_str!("default_config.json");

static DEFAULT: LazyLock<Config> = LazyLock::new(|| serde_json::from_str(DEFAULT_CONFIG_JSON).expect("default_config.json must be valid"));

fn d_general() -> General {
    DEFAULT.general.clone()
}
fn d_keyboard() -> Keyboard {
    DEFAULT.keyboard.clone()
}
fn d_mouse() -> Mouse {
    DEFAULT.mouse.clone()
}
fn d_wm() -> WindowManager {
    DEFAULT.window_manager.clone()
}
fn d_vd() -> VirtualDesktops {
    DEFAULT.virtual_desktops.clone()
}
fn d_tools() -> Tools {
    DEFAULT.tools.clone()
}
fn t() -> bool {
    true
}
fn one_f() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    #[serde(default = "cfg_version")]
    pub version: u32,
    #[serde(default = "d_general")]
    pub general: General,
    #[serde(default = "d_keyboard")]
    pub keyboard: Keyboard,
    #[serde(default = "d_mouse")]
    pub mouse: Mouse,
    #[serde(default = "d_wm")]
    pub window_manager: WindowManager,
    #[serde(default = "d_vd")]
    pub virtual_desktops: VirtualDesktops,
    #[serde(default = "d_tools")]
    pub tools: Tools,
}

fn cfg_version() -> u32 {
    1
}

impl Default for Config {
    fn default() -> Self {
        DEFAULT.clone()
    }
}

impl Config {
    /// Parse with JSON-path aware error messages (`keyboard.hotkeys[3].keys: ...`).
    pub fn from_json_str(s: &str) -> Result<Config, ConfigError> {
        let de = &mut serde_json::Deserializer::from_str(s);
        serde_path_to_error::deserialize(de).map_err(|e| {
            let path = e.path().to_string();
            let inner = e.into_inner();
            ConfigError {
                path,
                line: inner.line(),
                column: inner.column(),
                message: inner.to_string(),
            }
        })
    }

    pub fn to_pretty_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn json_schema() -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(Config)).unwrap_or_default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigError {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (line {}, column {}): {}", self.path, self.line, self.column, self.message)
    }
}

// ============================================================================ general

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct General {
    /// Start Tachyon at logon with highest privileges (Task Scheduler).
    pub launch_at_login: bool,
    /// Pressing this toggles all hooks off/on (panic button).
    pub emergency_stop: String,
    /// trace | debug | info | warn | error
    pub log_level: String,
    /// system | light | dark
    pub theme: String,
    /// Show a small on-screen display for desktop switches, gestures, etc.
    pub osd: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            launch_at_login: true,
            emergency_stop: "Ctrl+Alt+Shift+Escape".into(),
            log_level: "info".into(),
            theme: "system".into(),
            osd: true,
        }
    }
}

// ============================================================================ keyboard

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Keyboard {
    pub enabled: bool,
    /// Keyboard drawn in the settings UI: auto | keychron-b1-pro-ansi | keychron-b1-pro-jis | ansi-104 | jis-109
    pub layout: String,
    pub timing: Timing,
    /// Built-in presets by id (macCommand, macEmacs, macOption, macIme).
    pub presets: BTreeMap<String, PresetConfig>,
    /// Single-key remaps: `{ "from": "CapsLock", "to": "Ctrl" }` or tap/hold.
    pub remaps: Vec<Remap>,
    /// Keys pressed together within `timing.chordMs`.
    pub chords: Vec<Chord>,
    pub layers: BTreeMap<String, Layer>,
    /// Key combos that send other keys (`send`) or run an `action`. Checked before presets.
    pub hotkeys: Vec<Hotkey>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            enabled: true,
            layout: "auto".into(),
            timing: Timing::default(),
            presets: BTreeMap::new(),
            remaps: vec![],
            chords: vec![],
            layers: BTreeMap::new(),
            hotkeys: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Timing {
    /// A tap/hold key becomes "hold" after this many ms.
    pub tap_hold_ms: u32,
    /// Max delay between keys of a chord.
    pub chord_ms: u32,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            tap_hold_ms: 200,
            chord_ms: 50,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PresetConfig {
    pub enabled: bool,
    /// Executable names (e.g. `WindowsTerminal.exe`) where this preset is off.
    pub exclude_processes: Vec<String>,
    /// Binding ids of this preset to turn off individually.
    pub disabled: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Remap {
    /// Physical key name (`CapsLock`, `RAlt`, `Muhenkan`...).
    pub from: String,
    /// Plain remap target: a key, `Hyper`, `layer:<name>`, `None` (disable) or a combo (`Ctrl+Escape`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Tap/hold: target when tapped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap: Option<String>,
    /// Tap/hold: target while held.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<When>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Chord {
    pub keys: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<ActionSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<When>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Layer {
    pub remaps: Vec<Remap>,
    pub hotkeys: Vec<Hotkey>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Hotkey {
    /// `Ctrl+Alt+Left`, `Hyper+H`, `Alt+Shift+Z`...
    pub keys: String,
    /// Keys to send instead (comma separated sequence allowed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send: Option<String>,
    /// Action to run instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<ActionSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<When>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Condition on the foreground window. All given fields must match.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct When {
    /// Executable names, case-insensitive (`chrome.exe`). Matches if any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub process: Vec<String>,
    /// Regex on the window title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Regex on the window class.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Negated condition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not: Option<Box<When>>,
}

// ============================================================================ mouse

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Mouse {
    pub enabled: bool,
    /// Per-device profiles. The first matching profile wins; `{"match":{"default":true}}` matches everything.
    pub devices: Vec<DeviceProfile>,
    pub gestures: Gestures,
}

impl Default for Mouse {
    fn default() -> Self {
        Self {
            enabled: true,
            devices: vec![],
            gestures: Gestures::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DeviceProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "match")]
    pub matcher: DeviceMatch,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer: Option<Pointer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll: Option<Scroll>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DeviceMatch {
    /// USB vendor id, hex (`046D`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vid: Option<String>,
    /// USB product id, hex (`C539`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<String>,
    /// Substring of the device path / name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_contains: Option<String>,
    /// Matches any device.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Pointer {
    /// Windows pointer speed 1-20 (10 = Windows default).
    pub speed: u32,
    /// Windows "Enhance pointer precision" (acceleration).
    pub acceleration: bool,
    /// Custom mode: extra multiplier applied by Tachyon (Windows accel is turned off).
    #[serde(default = "one_f")]
    pub multiplier: f64,
    /// Custom acceleration curve: `[[countsPerEvent, multiplier], ...]`, linear interpolation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<[f64; 2]>,
}

impl Default for Pointer {
    fn default() -> Self {
        Self {
            speed: 10,
            acceleration: true,
            multiplier: 1.0,
            curve: vec![],
        }
    }
}

impl Pointer {
    pub fn is_custom(&self) -> bool {
        !self.curve.is_empty() || (self.multiplier - 1.0).abs() > 1e-6
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Scroll {
    /// Natural scrolling (reverse vertical wheel).
    pub reverse: bool,
    pub reverse_horizontal: bool,
    /// Wheel speed multiplier.
    #[serde(default = "one_f")]
    pub speed: f64,
}

impl Default for Scroll {
    fn default() -> Self {
        Self {
            reverse: false,
            reverse_horizontal: false,
            speed: 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Gestures {
    pub enabled: bool,
    /// Hold this while moving the mouse: a modifier (`Shift`, `Ctrl`, `Alt`, `Win`) or `RButton` / `MButton`.
    pub trigger: String,
    pub threshold_px: u32,
    /// Direction -> action. Directions: Up, Down, Left, Right, UpLeft, UpRight, DownLeft, DownRight.
    pub bindings: BTreeMap<String, ActionSpec>,
}

impl Default for Gestures {
    fn default() -> Self {
        Self {
            enabled: false,
            trigger: "Shift".into(),
            threshold_px: 60,
            bindings: BTreeMap::new(),
        }
    }
}

// ============================================================================ window manager

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowManager {
    /// Gap in pixels around snapped windows.
    pub gap: i32,
    /// Fraction used by `window.almostMaximize`.
    pub almost_maximize_ratio: f64,
    /// Show windows hidden with `window.hide` again when Tachyon exits.
    pub restore_hidden_on_exit: bool,
    pub zones: Zones,
    pub drag_anywhere: DragAnywhere,
}

impl Default for WindowManager {
    fn default() -> Self {
        Self {
            gap: 0,
            almost_maximize_ratio: 0.9,
            restore_hidden_on_exit: true,
            zones: Zones::default(),
            drag_anywhere: DragAnywhere::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Zones {
    pub enabled: bool,
    /// Hold while dragging a window to show zones.
    pub activation_key: String,
    /// Hold additionally to span multiple zones.
    pub span_key: String,
    pub layouts: BTreeMap<String, ZoneLayout>,
    /// Monitor name (or `default`) -> layout name.
    pub monitors: BTreeMap<String, String>,
}

impl Default for Zones {
    fn default() -> Self {
        Self {
            enabled: true,
            activation_key: "Shift".into(),
            span_key: "Ctrl".into(),
            layouts: BTreeMap::new(),
            monitors: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ZoneLayout {
    Columns {
        ratios: Vec<f64>,
    },
    Rows {
        ratios: Vec<f64>,
    },
    Grid {
        cols: u32,
        rows: u32,
    },
    /// Fractions of the work area (0..1).
    Custom {
        zones: Vec<ZoneRect>,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct ZoneRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct DragAnywhere {
    pub enabled: bool,
    /// Hold this and drag anywhere in a window to move it.
    pub modifier: String,
    /// With the modifier held, right-drag resizes.
    pub resize_with_right_button: bool,
}

impl Default for DragAnywhere {
    fn default() -> Self {
        Self {
            enabled: true,
            modifier: "Win".into(),
            resize_with_right_button: true,
        }
    }
}

// ============================================================================ virtual desktops

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct VirtualDesktops {
    pub enabled: bool,
    /// Tachyon makes sure at least this many desktops exist.
    pub count: u32,
    pub names: Vec<String>,
    pub hotkeys: DesktopHotkeys,
    /// Desktop hotkeys are ignored while these apps are focused (e.g. browsers use Ctrl+1 for tabs).
    pub exclude_processes: Vec<String>,
    pub wrap_around: bool,
    /// Auto-move / pin windows of an app when they appear.
    pub rules: Vec<DesktopRule>,
}

impl Default for VirtualDesktops {
    fn default() -> Self {
        Self {
            enabled: true,
            count: 6,
            names: vec![],
            hotkeys: DesktopHotkeys::default(),
            exclude_processes: vec![],
            wrap_around: false,
            rules: vec![],
        }
    }
}

/// Templates: `{n}` is replaced with 1..count.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopHotkeys {
    pub switch: String,
    pub move_window: String,
    pub move_and_follow: String,
    pub next: String,
    pub prev: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopRule {
    /// Executable name.
    pub process: String,
    /// 1-based desktop to move new windows to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop: Option<u32>,
    /// Show on all desktops.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pin: bool,
}

// ============================================================================ tools

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Tools {
    pub common: ToolsCommon,
    pub apps: AppsTool,
    pub commands: BasicTool,
    pub windows: WindowsTool,
    pub processes: ProcessesTool,
    pub folders: FoldersTool,
    pub browser: BrowserTool,
    pub translate: TranslateTool,
    pub clipboard: ClipboardTool,
    pub snippets: SnippetsTool,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            common: ToolsCommon::default(),
            apps: AppsTool::default(),
            commands: BasicTool::default(),
            windows: WindowsTool::default(),
            processes: ProcessesTool::default(),
            folders: FoldersTool::default(),
            browser: BrowserTool::default(),
            translate: TranslateTool::default(),
            clipboard: ClipboardTool::default(),
            snippets: SnippetsTool::default(),
        }
    }
}

impl Tools {
    pub fn hotkeys(&self) -> Vec<(&'static str, &str)> {
        vec![
            ("apps", self.apps.hotkey.as_str()),
            ("commands", self.commands.hotkey.as_str()),
            ("windows", self.windows.hotkey.as_str()),
            ("processes", self.processes.hotkey.as_str()),
            ("folders", self.folders.hotkey.as_str()),
            ("browser", self.browser.hotkey.as_str()),
            ("translate", self.translate.hotkey.as_str()),
            ("clipboard", self.clipboard.hotkey.as_str()),
            ("snippets", self.snippets.hotkey.as_str()),
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolsCommon {
    pub max_results: usize,
    pub width: u32,
    pub height: u32,
}

impl Default for ToolsCommon {
    fn default() -> Self {
        Self {
            max_results: 60,
            width: 760,
            height: 480,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BasicTool {
    pub hotkey: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppsTool {
    pub hotkey: String,
    /// Glob-ish patterns (`*uninstall*`) of app names to hide.
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowsTool {
    pub hotkey: String,
    pub current_desktop_only: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ProcessesTool {
    pub hotkey: String,
    /// Group processes with the same executable (Enter kills them all).
    pub group_by_name: bool,
    pub refresh_ms: u64,
    /// Never killed (killing these crashes Windows).
    pub protected: Vec<String>,
}

impl Default for ProcessesTool {
    fn default() -> Self {
        Self {
            hotkey: String::new(),
            group_by_name: true,
            refresh_ms: 1500,
            protected: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct FoldersTool {
    pub hotkey: String,
    pub roots: Vec<FolderRoot>,
    /// Folder names skipped while indexing.
    pub exclude: Vec<String>,
    pub reindex_minutes: u64,
}

impl Default for FoldersTool {
    fn default() -> Self {
        Self {
            hotkey: String::new(),
            roots: vec![],
            exclude: vec![],
            reindex_minutes: 30,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct FolderRoot {
    /// Environment variables like `%USERPROFILE%` are expanded. WSL: `\\wsl.localhost\Ubuntu\home`.
    pub path: String,
    pub max_depth: usize,
    #[serde(default = "t")]
    pub enabled: bool,
}

impl Default for FolderRoot {
    fn default() -> Self {
        Self {
            path: String::new(),
            max_depth: 6,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct BrowserTool {
    pub hotkey: String,
    /// brave | chrome | edge | vivaldi
    pub browser: String,
    pub profile: String,
    /// bookmarks | readingList
    pub sources: Vec<String>,
    /// `{query}` is replaced with the URL-encoded text.
    pub fallback_search_url: String,
}

impl Default for BrowserTool {
    fn default() -> Self {
        Self {
            hotkey: String::new(),
            browser: "brave".into(),
            profile: "Default".into(),
            sources: vec!["bookmarks".into(), "readingList".into()],
            fallback_search_url: "https://search.brave.com/search?q={query}".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct TranslateTool {
    pub hotkey: String,
    /// googleFree (no key) | googleCloud (needs apiKey)
    pub provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// Text is translated into the first language that differs from the source.
    pub priority_languages: Vec<String>,
    /// Prefill with the currently selected text.
    pub use_selected_text: bool,
    pub debounce_ms: u64,
}

impl Default for TranslateTool {
    fn default() -> Self {
        Self {
            hotkey: String::new(),
            provider: "googleFree".into(),
            api_key: None,
            priority_languages: vec!["ja".into(), "en".into()],
            use_selected_text: true,
            debounce_ms: 350,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipboardTool {
    pub hotkey: String,
    pub enabled: bool,
    pub max_items: usize,
    /// text | image | files
    pub types: Vec<String>,
    /// Never record copies made in these apps.
    pub ignore_processes: Vec<String>,
}

impl Default for ClipboardTool {
    fn default() -> Self {
        Self {
            hotkey: String::new(),
            enabled: true,
            max_items: 500,
            types: vec!["text".into(), "image".into(), "files".into()],
            ignore_processes: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct SnippetsTool {
    pub hotkey: String,
    /// Expand a snippet as soon as its keyword is typed anywhere.
    pub auto_expand: bool,
}

impl Default for SnippetsTool {
    fn default() -> Self {
        Self {
            hotkey: String::new(),
            auto_expand: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses_and_roundtrips() {
        let c = Config::default();
        assert!(c.keyboard.presets.contains_key("macCommand"));
        assert_eq!(c.virtual_desktops.count, 6);
        let s = c.to_pretty_json();
        let c2 = Config::from_json_str(&s).unwrap();
        assert_eq!(c2.tools.translate.priority_languages, vec!["ja", "en"]);
    }

    #[test]
    fn missing_sections_use_defaults() {
        let c = Config::from_json_str(r#"{"version":1}"#).unwrap();
        assert_eq!(c.tools.apps.hotkey, "Alt+Space");
    }

    #[test]
    fn errors_have_paths() {
        let e = Config::from_json_str(r#"{"keyboard":{"hotkeys":[{"keys":1}]}}"#).unwrap_err();
        assert!(e.path.contains("keyboard.hotkeys"), "{}", e.path);
    }

    #[test]
    fn schema_generates() {
        let s = Config::json_schema();
        assert!(s.get("properties").is_some());
    }
}
