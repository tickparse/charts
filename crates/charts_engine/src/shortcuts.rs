//! Engine-owned keyboard shortcut table. Every chart key binding is one entry here: hosts pass raw
//! key events and the engine resolves them to a [`ShortcutAction`] through the live table, so a
//! remap, a disabled action or a platform change applies to every host unchanged.

use crate::{ChartEngine, ChartError, ErrorCode};

/// Most chords one action can hold.
pub const MAX_SHORTCUT_CHORDS: usize = 6;

/// Which physical key the `Mod` modifier means: Cmd on Mac, Ctrl everywhere else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShortcutPlatform {
    Mac,
    #[default]
    Other,
}

/// When an action's chords are live. Actions in different scopes may share a chord; the active
/// scope with the highest priority (replay, then selected drawing, then chart) wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutScope {
    /// Always live while the chart has focus.
    Chart,
    /// Live while a selected, unlocked, visible drawing can be nudged.
    Drawing,
    /// Live while bar replay is active.
    Replay,
    /// Host-performed commands (clipboard, workspace splits). Unbound until the host enables them
    /// with [`ChartEngine::set_host_shortcuts`]; a press queues a [`crate::ChartInputEvent`].
    Host,
}

/// A chart command a key chord can trigger. [`ShortcutAction::id`] is the stable public name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    ViewMoveLeft,
    ViewMoveLeft10,
    ViewMoveRight,
    ViewMoveRight10,
    ViewPageBack,
    ViewPageForward,
    ViewZoomIn,
    ViewZoomOut,
    ViewFirstBar,
    ViewLatestBar,
    ViewReset,
    HistoryUndo,
    HistoryRedo,
    DrawingMoveLeft,
    DrawingMoveLeft10,
    DrawingMoveRight,
    DrawingMoveRight10,
    DrawingMoveUp,
    DrawingMoveUp10,
    DrawingMoveDown,
    DrawingMoveDown10,
    DrawingDelete,
    DrawingCancel,
    DrawingFinish,
    ReplayBack,
    ReplayForward,
    ReplayTogglePlay,
    ScaleToggleLog,
    ScaleTogglePercent,
    ScaleToggleInvert,
    DrawingToggleHiddenAll,
    ToolTrendLine,
    ToolHorizontalLine,
    ToolHorizontalRay,
    ToolVerticalLine,
    ToolCrossLine,
    ToolFibonacci,
    ToolRectangle,
    DrawingDuplicate,
    DrawingCopy,
    DrawingPaste,
    GridSplitSideBySide,
    GridSplitStacked,
}

struct Spec {
    id: &'static str,
    scope: ShortcutScope,
    repeat: bool,
    defaults: &'static [&'static str],
}

const fn spec(
    id: &'static str,
    scope: ShortcutScope,
    repeat: bool,
    defaults: &'static [&'static str],
) -> Spec {
    Spec {
        id,
        scope,
        repeat,
        defaults,
    }
}

use ShortcutScope::{Chart, Drawing, Host, Replay};

/// Indexed by `ShortcutAction as usize`; order matches [`ShortcutAction::ALL`].
const SPECS: [Spec; 43] = [
    spec("view.move_left", Chart, true, &["ArrowLeft"]),
    spec(
        "view.move_left_10",
        Chart,
        true,
        &["Mod+ArrowLeft", "Shift+ArrowLeft"],
    ),
    spec("view.move_right", Chart, true, &["ArrowRight"]),
    spec(
        "view.move_right_10",
        Chart,
        true,
        &["Mod+ArrowRight", "Shift+ArrowRight"],
    ),
    spec("view.page_back", Chart, true, &["PageUp"]),
    spec("view.page_forward", Chart, true, &["PageDown"]),
    spec("view.zoom_in", Chart, true, &["+", "Mod+ArrowUp"]),
    spec("view.zoom_out", Chart, true, &["-", "Mod+ArrowDown"]),
    spec("view.first_bar", Chart, false, &["Alt+Shift+ArrowLeft"]),
    spec(
        "view.latest_bar",
        Chart,
        false,
        &["End", "Alt+Shift+ArrowRight"],
    ),
    spec("view.reset", Chart, false, &["Home", "Alt+R"]),
    // The literal Ctrl chords keep Ctrl+Z working on Mac; elsewhere they are the Mod chords.
    spec("history.undo", Chart, true, &["Mod+Z", "Ctrl+Z"]),
    spec(
        "history.redo",
        Chart,
        true,
        &["Mod+Y", "Mod+Shift+Z", "Ctrl+Shift+Z"],
    ),
    spec("drawing.move_left", Drawing, true, &["ArrowLeft"]),
    spec("drawing.move_left_10", Drawing, true, &["Shift+ArrowLeft"]),
    spec("drawing.move_right", Drawing, true, &["ArrowRight"]),
    spec(
        "drawing.move_right_10",
        Drawing,
        true,
        &["Shift+ArrowRight"],
    ),
    spec("drawing.move_up", Drawing, true, &["ArrowUp"]),
    spec("drawing.move_up_10", Drawing, true, &["Shift+ArrowUp"]),
    spec("drawing.move_down", Drawing, true, &["ArrowDown"]),
    spec("drawing.move_down_10", Drawing, true, &["Shift+ArrowDown"]),
    spec("drawing.delete", Chart, false, &["Delete", "Backspace"]),
    // Escape cancels even while the drawing magnet (Mod, or Ctrl on Mac) or straighten (Shift) is
    // held.
    spec(
        "drawing.cancel",
        Chart,
        false,
        &[
            "Escape",
            "Shift+Escape",
            "Mod+Escape",
            "Mod+Shift+Escape",
            "Ctrl+Escape",
            "Ctrl+Shift+Escape",
        ],
    ),
    spec("drawing.finish", Chart, false, &["Enter"]),
    spec("replay.back", Replay, true, &["Shift+ArrowLeft"]),
    spec("replay.forward", Replay, true, &["Shift+ArrowRight"]),
    spec("replay.toggle_play", Replay, false, &["Shift+ArrowDown"]),
    spec("scale.toggle_log", Chart, false, &["Alt+L"]),
    spec("scale.toggle_percent", Chart, false, &["Alt+P"]),
    spec("scale.toggle_invert", Chart, false, &["Alt+I"]),
    // Literal Ctrl: Control+Option+H on Mac, Ctrl+Alt+H elsewhere.
    spec("drawing.toggle_hidden_all", Chart, false, &["Ctrl+Alt+H"]),
    spec("tool.trend_line", Chart, false, &["Alt+T"]),
    spec("tool.horizontal_line", Chart, false, &["Alt+H"]),
    spec("tool.horizontal_ray", Chart, false, &["Alt+J"]),
    spec("tool.vertical_line", Chart, false, &["Alt+V"]),
    spec("tool.cross_line", Chart, false, &["Alt+C"]),
    spec("tool.fibonacci", Chart, false, &["Alt+F"]),
    spec("tool.rectangle", Chart, false, &["Alt+Shift+R"]),
    spec("drawing.duplicate", Chart, false, &["Alt+Shift+C"]),
    spec("drawing.copy", Host, false, &["Mod+C"]),
    spec("drawing.paste", Host, false, &["Mod+V"]),
    spec("grid.split_side_by_side", Host, false, &["Alt+Shift+V"]),
    spec("grid.split_stacked", Host, false, &["Alt+Shift+H"]),
];

impl ShortcutAction {
    pub const ALL: [Self; 43] = [
        Self::ViewMoveLeft,
        Self::ViewMoveLeft10,
        Self::ViewMoveRight,
        Self::ViewMoveRight10,
        Self::ViewPageBack,
        Self::ViewPageForward,
        Self::ViewZoomIn,
        Self::ViewZoomOut,
        Self::ViewFirstBar,
        Self::ViewLatestBar,
        Self::ViewReset,
        Self::HistoryUndo,
        Self::HistoryRedo,
        Self::DrawingMoveLeft,
        Self::DrawingMoveLeft10,
        Self::DrawingMoveRight,
        Self::DrawingMoveRight10,
        Self::DrawingMoveUp,
        Self::DrawingMoveUp10,
        Self::DrawingMoveDown,
        Self::DrawingMoveDown10,
        Self::DrawingDelete,
        Self::DrawingCancel,
        Self::DrawingFinish,
        Self::ReplayBack,
        Self::ReplayForward,
        Self::ReplayTogglePlay,
        Self::ScaleToggleLog,
        Self::ScaleTogglePercent,
        Self::ScaleToggleInvert,
        Self::DrawingToggleHiddenAll,
        Self::ToolTrendLine,
        Self::ToolHorizontalLine,
        Self::ToolHorizontalRay,
        Self::ToolVerticalLine,
        Self::ToolCrossLine,
        Self::ToolFibonacci,
        Self::ToolRectangle,
        Self::DrawingDuplicate,
        Self::DrawingCopy,
        Self::DrawingPaste,
        Self::GridSplitSideBySide,
        Self::GridSplitStacked,
    ];

    fn spec(self) -> &'static Spec {
        &SPECS[self as usize]
    }

    /// Stable public name, such as `view.move_left`.
    pub fn id(self) -> &'static str {
        self.spec().id
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == id)
    }

    pub fn scope(self) -> ShortcutScope {
        self.spec().scope
    }

    /// Whether a held key's auto-repeat runs the action again.
    pub fn repeats(self) -> bool {
        self.spec().repeat
    }

    /// Whether a held key runs the action only on its first press: toggles, tools, hide,
    /// duplicate and host actions.
    pub(crate) fn once_per_press(self) -> bool {
        use ShortcutAction as A;
        match self {
            A::ScaleToggleLog
            | A::ScaleTogglePercent
            | A::ScaleToggleInvert
            | A::DrawingToggleHiddenAll
            | A::ToolTrendLine
            | A::ToolHorizontalLine
            | A::ToolHorizontalRay
            | A::ToolVerticalLine
            | A::ToolCrossLine
            | A::ToolFibonacci
            | A::ToolRectangle
            | A::DrawingDuplicate
            | A::DrawingCopy
            | A::DrawingPaste
            | A::GridSplitSideBySide
            | A::GridSplitStacked => true,
            A::ViewMoveLeft
            | A::ViewMoveLeft10
            | A::ViewMoveRight
            | A::ViewMoveRight10
            | A::ViewPageBack
            | A::ViewPageForward
            | A::ViewZoomIn
            | A::ViewZoomOut
            | A::ViewFirstBar
            | A::ViewLatestBar
            | A::ViewReset
            | A::HistoryUndo
            | A::HistoryRedo
            | A::DrawingMoveLeft
            | A::DrawingMoveLeft10
            | A::DrawingMoveRight
            | A::DrawingMoveRight10
            | A::DrawingMoveUp
            | A::DrawingMoveUp10
            | A::DrawingMoveDown
            | A::DrawingMoveDown10
            | A::DrawingDelete
            | A::DrawingCancel
            | A::DrawingFinish
            | A::ReplayBack
            | A::ReplayForward
            | A::ReplayTogglePlay => false,
        }
    }

    /// Factory chords in their text form.
    pub fn default_keys(self) -> &'static [&'static str] {
        self.spec().defaults
    }

    fn default_chords(self) -> Vec<KeyChord> {
        self.default_keys()
            .iter()
            .map(|text| KeyChord::parse(text).expect("default shortcut chords parse"))
            .collect()
    }
}

/// W3C `KeyboardEvent.key` names a chord may use besides single printable characters.
const NAMED_KEYS: &[&str] = &[
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
    "PageUp",
    "PageDown",
    "Home",
    "End",
    "Enter",
    "Escape",
    "Backspace",
    "Delete",
    "Insert",
    "Tab",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
];

/// Printable ASCII keys other than the zoom pair; letters are stored uppercase.
const PRINTABLE_KEYS: &str = "!\"#$%&'()*,./0123456789:;<>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^`{|}~";

fn key_name(token: &str) -> Option<&'static str> {
    if let Some(name) = NAMED_KEYS
        .iter()
        .find(|name| name.eq_ignore_ascii_case(token))
    {
        return Some(name);
    }
    let mut chars = token.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    match c {
        // `+` and `_` need Shift on common layouts, so each zoom pair is one key.
        '+' | '=' => Some("+"),
        '-' | '_' => Some("-"),
        _ => {
            let c = c.to_ascii_uppercase();
            PRINTABLE_KEYS
                .find(c)
                .map(|index| &PRINTABLE_KEYS[index..index + 1])
        }
    }
}

/// The layout-independent key of a physical `KeyboardEvent.code` letter or digit.
fn code_key(code: &str) -> Option<&'static str> {
    let rest = code
        .strip_prefix("Key")
        .or_else(|| code.strip_prefix("Digit"))?;
    (rest.len() == 1 && rest.as_bytes()[0].is_ascii_alphanumeric())
        .then(|| key_name(rest))
        .flatten()
}

/// One key with an exact modifier set. `primary` is the platform command modifier (`Mod`: Ctrl
/// on Windows/Linux, Cmd on Mac); `control` is the literal Ctrl key, which on Windows/Linux is the
/// same key as `primary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyChord {
    pub key: &'static str,
    pub primary: bool,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
}

/// A raw key press as hosts receive it, in W3C `KeyboardEvent` terms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyInput<'a> {
    pub key: &'a str,
    pub code: &'a str,
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
    pub repeat: bool,
    pub composing: bool,
}

impl KeyInput<'_> {
    /// Whether this event is of the chord key `key`, by layout letter or by physical key. Key
    /// releases use it to find the hold their press started.
    pub fn is_key(&self, key: &str) -> bool {
        key_name(self.key) == Some(key) || code_key(self.code) == Some(key)
    }
}

impl KeyChord {
    /// Parses text such as `Mod+Alt+L`, `Shift+ArrowLeft` or `Ctrl+Alt+H`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (modifiers, key) = match text.strip_suffix('+') {
            Some("") => ("", "+"),
            Some(prefix) => (prefix.strip_suffix('+')?, "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let mut chord = Self {
            key: key_name(key.trim())?,
            primary: false,
            control: false,
            alt: false,
            shift: false,
        };
        if !modifiers.is_empty() {
            for token in modifiers.split('+') {
                let flag = match token.trim().to_ascii_lowercase().as_str() {
                    "mod" => &mut chord.primary,
                    "ctrl" | "control" => &mut chord.control,
                    "alt" | "option" => &mut chord.alt,
                    "shift" => &mut chord.shift,
                    _ => return None,
                };
                if *flag {
                    return None;
                }
                *flag = true;
            }
        }
        Some(chord.canonical())
    }

    /// Canonical text form; [`KeyChord::parse`] reads it back unchanged.
    pub fn text(self) -> String {
        let mut text = String::new();
        for (on, name) in [
            (self.primary, "Mod+"),
            (self.control, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ] {
            if on {
                text.push_str(name);
            }
        }
        text.push_str(self.key);
        text
    }

    /// The chord a key press means, or `None` for presses the chart never handles: IME
    /// composition, a modifier key alone, or the Windows/Super key outside Mac.
    pub fn from_input(input: &KeyInput<'_>, platform: ShortcutPlatform) -> Option<Self> {
        if input.composing || matches!(input.key, "Process" | "Dead") {
            return None;
        }
        // Alt changes the produced character (Alt+L is `¬` on Mac), so Alt chords use the
        // physical key. Otherwise the layout letter wins, with the physical key as a fallback for
        // non-Latin layouts.
        let key = if input.alt {
            code_key(input.code).or_else(|| key_name(input.key))
        } else {
            key_name(input.key).or_else(|| code_key(input.code))
        }?;
        let (primary, control) = match platform {
            ShortcutPlatform::Mac => (input.meta, input.ctrl),
            ShortcutPlatform::Other if input.meta => return None,
            ShortcutPlatform::Other => (input.ctrl, false),
        };
        Some(
            Self {
                key,
                primary,
                control,
                alt: input.alt,
                shift: input.shift,
            }
            .canonical(),
        )
    }

    fn canonical(mut self) -> Self {
        if matches!(self.key, "+" | "-") {
            self.shift = false;
        }
        self
    }

    /// The chord as pressed on `platform`: outside Mac, Ctrl and Mod are one key.
    pub fn on_platform(self, platform: ShortcutPlatform) -> Self {
        match platform {
            ShortcutPlatform::Mac => self,
            ShortcutPlatform::Other => Self {
                primary: self.primary || self.control,
                control: false,
                ..self
            },
        }
    }
}

/// One row of [`ChartEngine::shortcuts`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutEntry {
    pub id: &'static str,
    pub keys: Vec<String>,
    pub default_keys: Vec<String>,
}

/// The live table: chords per action, indexed by `ShortcutAction as usize`.
#[derive(Clone, Debug)]
pub(crate) struct ShortcutTable {
    pub(crate) platform: ShortcutPlatform,
    chords: Vec<Vec<KeyChord>>,
    /// Host-scope actions the host performs; every other host action is unbound.
    host_enabled: Vec<ShortcutAction>,
}

impl Default for ShortcutTable {
    fn default() -> Self {
        Self {
            platform: ShortcutPlatform::default(),
            host_enabled: Vec::new(),
            chords: ShortcutAction::ALL
                .into_iter()
                .map(ShortcutAction::default_chords)
                .collect(),
        }
    }
}

impl ShortcutTable {
    pub(crate) fn chords(&self, action: ShortcutAction) -> &[KeyChord] {
        &self.chords[action as usize]
    }

    /// Whether the action's chords are bound: every non-host action, and host actions the host
    /// enabled.
    pub(crate) fn live(&self, action: ShortcutAction) -> bool {
        action.scope() != Host || self.host_enabled.contains(&action)
    }

    /// The action a press runs given which scopes are live.
    pub(crate) fn resolve(
        &self,
        chord: KeyChord,
        replay: bool,
        drawing: bool,
    ) -> Option<ShortcutAction> {
        [
            (Replay, replay),
            (Drawing, drawing),
            (Chart, true),
            (Host, true),
        ]
        .into_iter()
        .filter(|&(_, live)| live)
        .find_map(|(scope, _)| {
            ShortcutAction::ALL.into_iter().find(|&action| {
                action.scope() == scope
                    && self.live(action)
                    && self
                        .chords(action)
                        .iter()
                        .any(|bound| bound.on_platform(self.platform) == chord)
            })
        })
    }

    /// Another action in the same scope already using `chord` on any platform. Chart and host
    /// actions are always live together, so they share one chord space.
    fn conflict(&self, action: ShortcutAction, chord: KeyChord) -> Option<ShortcutAction> {
        let group = |scope| match scope {
            Host => Chart,
            scope => scope,
        };
        let chord = chord.on_platform(ShortcutPlatform::Other);
        ShortcutAction::ALL.into_iter().find(|&other| {
            other != action
                && group(other.scope()) == group(action.scope())
                && self
                    .chords(other)
                    .iter()
                    .any(|bound| bound.on_platform(ShortcutPlatform::Other) == chord)
        })
    }
}

fn unknown_action(id: &str) -> ChartError {
    ChartError::new(
        ErrorCode::InvalidOptions,
        format!("unknown shortcut action `{id}`"),
    )
}

/// Parse an action's key texts, dropping repeats and enforcing [`MAX_SHORTCUT_CHORDS`].
fn parse_chords(id: &str, keys: &[&str]) -> Result<Vec<KeyChord>, ChartError> {
    let mut chords = Vec::with_capacity(keys.len());
    for text in keys {
        let chord = KeyChord::parse(text).ok_or_else(|| {
            ChartError::new(
                ErrorCode::InvalidOptions,
                format!("invalid shortcut key `{text}` for `{id}`"),
            )
        })?;
        if !chords.contains(&chord) {
            chords.push(chord);
        }
    }
    if chords.len() > MAX_SHORTCUT_CHORDS {
        return Err(ChartError::new(
            ErrorCode::InvalidOptions,
            format!("`{id}` takes at most {MAX_SHORTCUT_CHORDS} shortcut keys"),
        ));
    }
    Ok(chords)
}

fn texts(chords: &[KeyChord]) -> Vec<String> {
    chords.iter().map(|chord| chord.text()).collect()
}

impl ChartEngine {
    /// Every shortcut action with its live and factory chords. A host action the host has not
    /// enabled reports no live keys.
    pub fn shortcuts(&self) -> Vec<ShortcutEntry> {
        ShortcutAction::ALL
            .into_iter()
            .map(|action| ShortcutEntry {
                id: action.id(),
                keys: texts(self.shortcut_chords(action)),
                default_keys: texts(&action.default_chords()),
            })
            .collect()
    }

    /// The live chords of one action.
    pub fn shortcut_chords(&self, action: ShortcutAction) -> &[KeyChord] {
        let table = &self.input.shortcuts;
        if table.live(action) {
            table.chords(action)
        } else {
            &[]
        }
    }

    /// Enable exactly these host-scope actions (such as `drawing.copy`); every other host action
    /// becomes unbound, neither processed nor consumed. Fails with `invalid_options`, changing
    /// nothing, for an id that is unknown or not a host action.
    pub fn set_host_shortcuts(&mut self, ids: &[&str]) -> Result<(), ChartError> {
        let mut enabled = Vec::with_capacity(ids.len());
        for id in ids {
            let action = ShortcutAction::from_id(id)
                .filter(|action| action.scope() == Host)
                .ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        format!("`{id}` is not a host shortcut action"),
                    )
                })?;
            if !enabled.contains(&action) {
                enabled.push(action);
            }
        }
        self.input.shortcuts.host_enabled = enabled;
        Ok(())
    }

    /// The host-scope actions the host enabled.
    pub fn host_shortcuts(&self) -> Vec<&'static str> {
        self.input
            .shortcuts
            .host_enabled
            .iter()
            .map(|action| action.id())
            .collect()
    }

    /// Replace an action's chords. Fails with `invalid_options` for an unknown action, bad key
    /// text or more than [`MAX_SHORTCUT_CHORDS`], and with `shortcut_conflict` when another action
    /// in the same scope uses a chord. Nothing changes on failure.
    pub fn set_shortcut(&mut self, id: &str, keys: &[&str]) -> Result<(), ChartError> {
        self.set_shortcuts(&[(id, keys.to_vec())])
    }

    /// Replace the chords of several actions at once. The whole resulting table is validated
    /// like [`Self::set_shortcut`] before anything applies, so two actions can swap chords, and
    /// one bad entry changes nothing. A repeated id takes its last entry.
    pub fn set_shortcuts(&mut self, entries: &[(&str, Vec<&str>)]) -> Result<(), ChartError> {
        let mut table = self.input.shortcuts.clone();
        let mut changed = Vec::with_capacity(entries.len());
        for (id, keys) in entries {
            let action = ShortcutAction::from_id(id).ok_or_else(|| unknown_action(id))?;
            table.chords[action as usize] = parse_chords(id, keys)?;
            if !changed.contains(&action) {
                changed.push(action);
            }
        }
        for &action in &changed {
            for &chord in table.chords(action) {
                if let Some(other) = table.conflict(action, chord) {
                    return Err(ChartError::new(
                        ErrorCode::ShortcutConflict,
                        format!("`{}` is already used by `{}`", chord.text(), other.id()),
                    ));
                }
            }
        }
        self.input.shortcuts = table;
        Ok(())
    }

    /// Remove every chord of an action.
    pub fn disable_shortcut(&mut self, id: &str) -> Result<(), ChartError> {
        self.set_shortcut(id, &[])
    }

    /// Restore an action's factory chords. Fails with `shortcut_conflict`, changing nothing,
    /// when a remapped action now holds one of them.
    pub fn reset_shortcut(&mut self, id: &str) -> Result<(), ChartError> {
        let action = ShortcutAction::from_id(id).ok_or_else(|| unknown_action(id))?;
        self.set_shortcut(id, action.default_keys())
    }

    /// Restore every factory chord. The platform and the enabled host actions are host
    /// capabilities, so they stay.
    pub fn reset_shortcuts(&mut self) {
        let platform = self.input.shortcuts.platform;
        let host_enabled = std::mem::take(&mut self.input.shortcuts.host_enabled);
        self.input.shortcuts = ShortcutTable {
            platform,
            host_enabled,
            ..ShortcutTable::default()
        };
    }

    /// The action bound to a chord in text form on the current platform, if any. A chart-wide
    /// action wins over a drawing action, which wins over a replay action.
    pub fn shortcut_for(&self, chord: &str) -> Option<&'static str> {
        let table = &self.input.shortcuts;
        let chord = KeyChord::parse(chord)?.on_platform(table.platform);
        table
            .resolve(chord, false, false)
            .or_else(|| table.resolve(chord, false, true))
            .or_else(|| table.resolve(chord, true, false))
            .map(ShortcutAction::id)
    }

    /// Which key `Mod` means. Hosts set this once from the platform they run on.
    pub fn set_shortcut_platform(&mut self, platform: ShortcutPlatform) {
        self.input.shortcuts.platform = platform;
    }

    pub fn shortcut_platform(&self) -> ShortcutPlatform {
        self.input.shortcuts.platform
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DrawingKind, DrawingPoint};

    fn chart() -> ChartEngine {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let times: Vec<f64> = (0..60).map(|i| 1_000.0 + i as f64 * 60.0).collect();
        let open = vec![100.0; 60];
        let high = vec![102.0; 60];
        let low = vec![99.0; 60];
        let close = vec![101.0; 60];
        chart
            .set_series_data(0, &times, &open, &high, &low, &close)
            .unwrap();
        chart.recompute_layout_with_measure(true, |_, _| 48.0, |_, _| 48.0);
        chart.fit_content();
        chart.autoscale_visible();
        chart
    }

    fn note(chart: &mut ChartEngine) -> crate::DrawingId {
        chart
            .add_drawing(
                DrawingKind::Text,
                0,
                vec![DrawingPoint {
                    logical: 10.0,
                    price: 100.0,
                }],
                Some(r#"{"text":"note"}"#),
            )
            .unwrap()
    }

    fn key(key: &'static str, code: &'static str) -> KeyInput<'static> {
        KeyInput {
            key,
            code,
            ..KeyInput::default()
        }
    }

    fn ctrl(input: KeyInput<'static>) -> KeyInput<'static> {
        KeyInput {
            ctrl: true,
            ..input
        }
    }

    fn press(chart: &mut ChartEngine, input: KeyInput<'_>) -> bool {
        chart.input_key_event(input, 0.0)
    }

    #[test]
    fn chord_text_round_trips() {
        for text in [
            "Mod+Alt+L",
            "Shift+ArrowLeft",
            "Ctrl+Alt+H",
            "+",
            "Mod++",
            "-",
            "F5",
        ] {
            let chord = KeyChord::parse(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(chord.text(), text);
            assert_eq!(KeyChord::parse(&chord.text()), Some(chord));
        }
        assert_eq!(
            KeyChord::parse("alt+shift+arrowleft").unwrap().text(),
            "Alt+Shift+ArrowLeft"
        );
        for bad in [
            "",
            "Mod+",
            "Hyper+Z",
            "Shift+Shift+Z",
            "ArrowSideways",
            "Mod+Zz",
        ] {
            assert_eq!(KeyChord::parse(bad), None, "{bad}");
        }
        for action in ShortcutAction::ALL {
            assert_eq!(ShortcutAction::from_id(action.id()), Some(action));
        }
    }

    #[test]
    fn configuration_validates_before_applying() {
        let mut chart = chart();
        let before = chart.shortcuts();

        let error = chart
            .set_shortcut("view.reset", &["Alt+R", "Mod+Nope"])
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidOptions);
        let error = chart.set_shortcut("view.nothing", &["Alt+R"]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidOptions);
        let error = chart
            .set_shortcut("view.reset", &["F1", "F2", "F3", "F4", "F5", "F6", "F7"])
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidOptions);
        let error = chart
            .set_shortcut("view.reset", &["F1", "Mod+Z"])
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::ShortcutConflict);
        assert_eq!(error.code().name(), "shortcut_conflict");
        assert!(
            error.message().contains("history.undo"),
            "{}",
            error.message()
        );
        assert_eq!(
            chart.shortcuts(),
            before,
            "a failed change leaves the table unchanged"
        );

        // Scopes may share a chord: the drawing nudge and the chart pan both use ArrowLeft.
        assert_eq!(chart.shortcut_for("ArrowLeft"), Some("view.move_left"));
        assert_eq!(chart.shortcut_for("Ctrl+Z"), Some("history.undo"));
        assert_eq!(chart.shortcut_for("Alt+Q"), None);
        assert_eq!(chart.shortcut_for("not a key"), None);

        chart.set_shortcut("view.reset", &["Alt+Q"]).unwrap();
        assert_eq!(chart.shortcut_for("Alt+Q"), Some("view.reset"));
        assert_eq!(chart.shortcut_for("Home"), None);
        chart.disable_shortcut("history.undo").unwrap();
        assert_eq!(chart.shortcut_for("Mod+Z"), None);
        chart.reset_shortcut("view.reset").unwrap();
        assert_eq!(chart.shortcut_for("Home"), Some("view.reset"));
        assert_eq!(chart.shortcut_for("Alt+Q"), None);
        chart.set_shortcut_platform(ShortcutPlatform::Mac);
        chart.reset_shortcuts();
        assert_eq!(chart.shortcuts(), before);
        assert_eq!(chart.shortcut_platform(), ShortcutPlatform::Mac);
    }

    #[test]
    fn batch_configuration_swaps_chords() {
        let mut chart = chart();
        // One at a time the swap conflicts; as a batch the resulting table is valid.
        assert_eq!(
            chart
                .set_shortcut("view.reset", &["Mod+Z"])
                .unwrap_err()
                .code(),
            ErrorCode::ShortcutConflict
        );
        chart
            .set_shortcuts(&[
                ("view.reset", vec!["Mod+Z"]),
                ("history.undo", vec!["Home"]),
                ("grid.split_side_by_side", vec!["Alt+Shift+H"]),
                ("grid.split_stacked", vec!["Alt+Shift+V"]),
            ])
            .unwrap();
        assert_eq!(chart.shortcut_for("Ctrl+Z"), Some("view.reset"));
        assert_eq!(chart.shortcut_for("Home"), Some("history.undo"));
        let keys = |chart: &ChartEngine, id: &str| {
            let action = ShortcutAction::from_id(id).unwrap();
            texts(chart.input.shortcuts.chords(action))
        };
        assert_eq!(keys(&chart, "grid.split_side_by_side"), ["Alt+Shift+H"]);
        assert_eq!(keys(&chart, "grid.split_stacked"), ["Alt+Shift+V"]);
    }

    #[test]
    fn batch_configuration_is_all_or_nothing() {
        let mut chart = chart();
        let before = chart.shortcuts();
        for (entries, code) in [
            (
                vec![
                    ("view.reset", vec!["Alt+Q"]),
                    ("history.undo", vec!["Mod+Nope"]),
                ],
                ErrorCode::InvalidOptions,
            ),
            (
                vec![
                    ("view.reset", vec!["Alt+Q"]),
                    ("view.nothing", vec!["Alt+W"]),
                ],
                ErrorCode::InvalidOptions,
            ),
            (
                vec![
                    ("view.reset", vec!["Alt+Q"]),
                    (
                        "history.undo",
                        vec!["F1", "F2", "F3", "F4", "F5", "F6", "F7"],
                    ),
                ],
                ErrorCode::InvalidOptions,
            ),
            (
                vec![
                    ("view.reset", vec!["Alt+Q"]),
                    ("history.redo", vec!["Mod+Z"]),
                ],
                ErrorCode::ShortcutConflict,
            ),
        ] {
            let error = chart.set_shortcuts(&entries).unwrap_err();
            assert_eq!(error.code(), code, "{}", error.message());
            assert_eq!(chart.shortcuts(), before, "a failed batch changes nothing");
        }
    }

    #[test]
    fn remapped_and_disabled_actions_drive_input() {
        let mut chart = chart();
        chart.set_bar_spacing(20.0);
        chart.set_shortcut("view.reset", &["Alt+Q"]).unwrap();
        assert!(!press(&mut chart, key("Home", "Home")));
        assert_eq!(chart.bar_spacing(), 20.0);
        let alt_q = KeyInput {
            alt: true,
            ..key("œ", "KeyQ")
        };
        assert!(press(&mut chart, alt_q));
        assert_eq!(chart.bar_spacing(), 6.0);

        let id = note(&mut chart);
        chart.disable_shortcut("history.undo").unwrap();
        assert!(!press(&mut chart, ctrl(key("z", "KeyZ"))));
        assert!(chart.drawing(id).is_some());
    }

    #[test]
    fn mod_is_cmd_on_mac_and_ctrl_elsewhere() {
        let meta_z = KeyInput {
            meta: true,
            ..key("z", "KeyZ")
        };
        let mut other = chart();
        let id = note(&mut other);
        assert!(
            !press(&mut other, meta_z),
            "Win/Super+Z is not undo outside Mac"
        );
        assert!(other.drawing(id).is_some());
        assert!(press(&mut other, ctrl(key("z", "KeyZ"))));
        assert!(other.drawing(id).is_none());

        let mut mac = chart();
        mac.set_shortcut_platform(ShortcutPlatform::Mac);
        let id = note(&mut mac);
        assert!(press(&mut mac, meta_z));
        assert!(mac.drawing(id).is_none());
        let id = note(&mut mac);
        assert!(
            press(&mut mac, ctrl(key("z", "KeyZ"))),
            "literal Ctrl+Z still undoes on Mac"
        );
        assert!(mac.drawing(id).is_none());
        let ctrl_escape = ctrl(key("Escape", "Escape"));
        assert_eq!(
            mac.input.shortcuts.resolve(
                KeyChord::from_input(&ctrl_escape, ShortcutPlatform::Mac).unwrap(),
                false,
                false
            ),
            Some(ShortcutAction::DrawingCancel),
            "Ctrl+Escape cancels on Mac while the magnet is held"
        );
    }

    #[test]
    fn letters_follow_the_layout_and_alt_follows_the_physical_key() {
        let other = ShortcutPlatform::Other;
        let undo = KeyChord::parse("Mod+Z");
        // AZERTY: the Z letter sits on the physical W key.
        assert_eq!(KeyChord::from_input(&ctrl(key("z", "KeyW")), other), undo);
        // Cyrillic: no Latin letter, so the physical key decides.
        assert_eq!(KeyChord::from_input(&ctrl(key("я", "KeyZ")), other), undo);
        let alt_l = KeyInput {
            alt: true,
            ..key("¬", "KeyL")
        };
        assert_eq!(
            KeyChord::from_input(&alt_l, other),
            KeyChord::parse("Alt+L")
        );
        assert_eq!(
            KeyChord::from_input(&key("_", "Minus"), other),
            KeyChord::parse("-")
        );

        let mut chart = chart();
        for input in [ctrl(key("z", "KeyW")), ctrl(key("я", "KeyZ"))] {
            let id = note(&mut chart);
            assert!(press(&mut chart, input), "{input:?}");
            assert!(chart.drawing(id).is_none(), "{input:?}");
        }
    }

    #[test]
    fn composition_and_held_non_repeating_keys_do_nothing() {
        let mut chart = chart();
        let id = note(&mut chart);
        for input in [
            KeyInput {
                composing: true,
                ..ctrl(key("z", "KeyZ"))
            },
            ctrl(key("Process", "KeyZ")),
        ] {
            assert!(!press(&mut chart, input));
        }
        assert!(chart.drawing(id).is_some());

        chart.set_bar_spacing(20.0);
        let held_home = KeyInput {
            repeat: true,
            ..key("Home", "Home")
        };
        assert!(
            press(&mut chart, held_home),
            "a held chart key stays the chart's"
        );
        assert_eq!(chart.bar_spacing(), 20.0, "view.reset does not repeat");
        let held_escape = KeyInput {
            repeat: true,
            ..key("Escape", "Escape")
        };
        assert!(
            !press(&mut chart, held_escape),
            "a held Escape with nothing to cancel is the host's"
        );
    }

    /// `CHART_KEY_BINDINGS` is exactly the `ChartKey`-expressible part of the factory table.
    #[test]
    fn chart_key_bindings_match_the_factory_table() {
        use crate::{CHART_KEY_BINDINGS, ChartKey, ChartKeyBinding, InputModifiers};
        let chart = chart();
        let name = |key: ChartKey, shift: bool| match key {
            ChartKey::ArrowLeft => "ArrowLeft",
            ChartKey::ArrowRight => "ArrowRight",
            ChartKey::ArrowUp => "ArrowUp",
            ChartKey::ArrowDown => "ArrowDown",
            ChartKey::Tab => "Tab",
            ChartKey::PageUp => "PageUp",
            ChartKey::PageDown => "PageDown",
            ChartKey::ZoomIn => "+",
            ChartKey::ZoomOut => "-",
            ChartKey::Home => "Home",
            ChartKey::End => "End",
            ChartKey::Enter => "Enter",
            ChartKey::Backspace => "Backspace",
            ChartKey::Delete => "Delete",
            ChartKey::Escape => "Escape",
            ChartKey::Undo => "Z",
            ChartKey::Redo if shift => "Z",
            ChartKey::Redo => "Y",
        };
        for binding in CHART_KEY_BINDINGS {
            let m = binding.modifiers;
            let chord = KeyChord {
                key: name(binding.key, m.shift),
                primary: m.control,
                control: false,
                alt: m.alt,
                shift: m.shift,
            }
            .canonical();
            assert!(
                chart.shortcut_for(&chord.text()).is_some(),
                "{binding:?} is not in the table"
            );
        }
        let keys = [
            ChartKey::ArrowLeft,
            ChartKey::ArrowRight,
            ChartKey::ArrowUp,
            ChartKey::ArrowDown,
            ChartKey::PageUp,
            ChartKey::PageDown,
            ChartKey::ZoomIn,
            ChartKey::ZoomOut,
            ChartKey::Home,
            ChartKey::End,
            ChartKey::Enter,
            ChartKey::Backspace,
            ChartKey::Delete,
            ChartKey::Escape,
            ChartKey::Undo,
            ChartKey::Redo,
        ];
        for action in ShortcutAction::ALL {
            for chord in action.default_chords() {
                let chord = chord.on_platform(ShortcutPlatform::Other);
                let Some(&key) = keys.iter().find(|&&key| {
                    name(key, chord.shift) == chord.key
                        && (!matches!(key, ChartKey::Undo | ChartKey::Redo)
                            || (key == ChartKey::Undo) == (chord.key == "Z" && !chord.shift))
                }) else {
                    continue;
                };
                let modifiers = InputModifiers {
                    shift: chord.shift,
                    control: chord.primary,
                    alt: chord.alt,
                    meta: false,
                };
                // `+`/`-` ignore Shift, so either Shift state is listed.
                assert!(
                    CHART_KEY_BINDINGS.contains(&ChartKeyBinding { key, modifiers }),
                    "{} of {} is missing from CHART_KEY_BINDINGS",
                    chord.text(),
                    action.id()
                );
            }
        }
    }

    #[test]
    fn navigation_keys_move_by_the_documented_amounts() {
        let mut chart = chart();
        chart.scroll_to_position(-30.0);
        assert!(press(&mut chart, key("ArrowLeft", "ArrowLeft")));
        assert!(chart.input_key_up(crate::ChartKey::ArrowLeft));
        assert_eq!(
            chart.scroll_position(),
            -31.0,
            "a tap moves exactly one bar"
        );
        chart.input_tick(100.0);
        assert_eq!(chart.scroll_position(), -31.0, "a tap never glides");
        assert!(press(&mut chart, ctrl(key("ArrowLeft", "ArrowLeft"))));
        assert!(chart.input_key_up(crate::ChartKey::ArrowLeft));
        assert_eq!(chart.scroll_position(), -41.0);
        assert!(press(&mut chart, ctrl(key("ArrowRight", "ArrowRight"))));
        assert!(chart.input_key_up(crate::ChartKey::ArrowRight));
        assert_eq!(chart.scroll_position(), -31.0);
        chart.input_tick(200.0);
        assert_eq!(chart.scroll_position(), -31.0, "a released tap stays put");

        let spacing = chart.bar_spacing();
        assert!(press(&mut chart, ctrl(key("ArrowUp", "ArrowUp"))));
        assert!(chart.bar_spacing() > spacing);
        let zoomed = chart.bar_spacing();
        assert!(press(&mut chart, ctrl(key("ArrowDown", "ArrowDown"))));
        assert!(chart.bar_spacing() < zoomed);

        chart.set_bar_spacing(20.0);
        chart.scroll_to_latest();
        let alt_shift = |name| KeyInput {
            alt: true,
            shift: true,
            ..key(name, name)
        };
        assert!(press(&mut chart, alt_shift("ArrowLeft")));
        let (from, _) = chart.visible_logical_range().unwrap();
        assert!(
            (-1.0..0.5).contains(&from),
            "first bar at the left edge: {from}"
        );
        assert!(press(&mut chart, alt_shift("ArrowRight")));
        assert!(chart.is_at_latest());

        let id = note(&mut chart);
        chart.set_bar_spacing(20.0);
        let alt_r = KeyInput {
            alt: true,
            ..key("®", "KeyR")
        };
        assert!(press(&mut chart, alt_r));
        assert_eq!(chart.bar_spacing(), 6.0);
        assert!(
            chart.drawing(id).is_some(),
            "resetting the view keeps drawings"
        );

        assert!(press(&mut chart, ctrl(key("z", "KeyZ"))));
        assert!(chart.drawing(id).is_none());
        assert!(press(&mut chart, ctrl(key("y", "KeyY"))));
        assert!(chart.drawing(id).is_some(), "Ctrl+Y redoes");
    }

    #[test]
    fn releasing_a_remapped_pan_key_ends_its_hold() {
        let mut chart = chart();
        chart.set_shortcut("view.move_left", &["A"]).unwrap();
        chart.scroll_to_position(-30.0);
        assert!(press(&mut chart, key("a", "KeyA")));
        assert!(chart.input_key_up_event("a", "KeyA"));
        assert_eq!(
            chart.scroll_position(),
            -31.0,
            "a remapped tap moves one bar"
        );
        assert!(press(&mut chart, key("a", "KeyA")));
        let held = KeyInput {
            repeat: true,
            ..key("a", "KeyA")
        };
        assert!(chart.input_key_event(held, 400.0));
        assert!(
            !chart.input_key_up_event("b", "KeyB"),
            "another key does not end the hold"
        );
        assert!(chart.input_key_up_event("a", "KeyA"));
        let stopped = chart.scroll_position();
        chart.input_tick(800.0);
        assert_eq!(chart.scroll_position(), stopped, "the glide ended");
        assert!(!chart.input_key_up_event("a", "KeyA"));
    }

    /// Alt (and Alt+Shift) chords match the physical key, whatever character the layout makes.
    fn alt(code: &'static str, shift: bool) -> KeyInput<'static> {
        KeyInput {
            alt: true,
            shift,
            ..key("?", code)
        }
    }

    fn held(input: KeyInput<'static>) -> KeyInput<'static> {
        KeyInput {
            repeat: true,
            ..input
        }
    }

    fn with_rsi(chart: &mut ChartEngine) -> crate::SeriesId {
        let rsi = chart.add_indicator_kind(0, crate::IndicatorKind::Rsi { period: 14 }, None)[0];
        assert_eq!(chart.series_entry(rsi).unwrap().pane_index, 1);
        chart.recompute_layout_with_measure(true, |_, _| 48.0, |_, _| 48.0);
        rsi
    }

    fn line(chart: &mut ChartEngine, pane: usize) -> crate::DrawingId {
        let point = |logical| DrawingPoint {
            logical,
            price: 50.0,
        };
        chart
            .add_drawing(
                DrawingKind::TrendLine,
                pane,
                vec![point(5.0), point(15.0)],
                None,
            )
            .unwrap()
    }

    #[test]
    fn scale_toggles_are_exclusive_and_act_on_the_main_series_scale() {
        use crate::PriceScaleMode::{Logarithmic, Normal, Percentage};
        let mut chart = chart();
        let rsi = with_rsi(&mut chart);
        // The pointer last used the RSI pane, which holds no main series.
        let pane = &chart.panes[1];
        let y = pane.top + pane.height / 2.0;
        chart.input_pointer_move(
            crate::PointerInput {
                x: 100.0,
                y,
                ..crate::PointerInput::default()
            },
            false,
        );
        let (main_pane, main) = chart.series_price_scale(0).unwrap();
        let (rsi_pane, rsi_scale) = chart.series_price_scale(rsi).unwrap();
        let mode = |chart: &ChartEngine| chart.price_scale_mode_for(main_pane, main).unwrap();
        for (code, expected) in [
            ("KeyL", Logarithmic),
            ("KeyP", Percentage),
            ("KeyP", Normal),
            ("KeyP", Percentage),
            ("KeyL", Logarithmic),
            ("KeyL", Normal),
        ] {
            assert!(press(&mut chart, alt(code, false)), "{code}");
            assert_eq!(mode(&chart), expected, "{code}");
        }
        assert!(press(&mut chart, alt("KeyL", false)));
        assert!(
            press(&mut chart, held(alt("KeyL", false))),
            "a held toggle stays the chart's"
        );
        assert_eq!(mode(&chart), Logarithmic, "a held toggle runs once");
        assert!(press(&mut chart, alt("KeyI", false)));
        assert_eq!(chart.price_scale_inverted_for(main_pane, main), Some(true));
        assert!(press(&mut chart, alt("KeyI", false)));
        assert_eq!(chart.price_scale_inverted_for(main_pane, main), Some(false));
        assert_eq!(
            chart.price_scale_mode_for(rsi_pane, rsi_scale),
            Some(Normal),
            "the RSI scale is untouched"
        );
        assert_eq!(
            chart.price_scale_inverted_for(rsi_pane, rsi_scale),
            Some(false)
        );
    }

    #[test]
    fn hide_all_is_control_option_h_on_mac_and_ctrl_alt_h_elsewhere() {
        let ctrl_alt_h = KeyInput {
            ctrl: true,
            alt: true,
            ..key("?", "KeyH")
        };
        let cmd_alt_h = KeyInput {
            meta: true,
            alt: true,
            ..key("?", "KeyH")
        };
        let mut other = chart();
        note(&mut other);
        assert!(press(&mut other, ctrl_alt_h));
        assert!(other.drawings_hidden());
        assert!(press(&mut other, held(ctrl_alt_h)));
        assert!(other.drawings_hidden(), "a held hide runs once");
        assert!(press(&mut other, ctrl_alt_h));
        assert!(!other.drawings_hidden());

        let mut mac = chart();
        mac.set_shortcut_platform(ShortcutPlatform::Mac);
        assert!(!press(&mut mac, cmd_alt_h), "Cmd+Option+H is the host's");
        assert!(!mac.drawings_hidden());
        assert!(press(&mut mac, ctrl_alt_h));
        assert!(mac.drawings_hidden());
    }

    #[test]
    fn tool_keys_arm_their_tools_and_can_be_remapped_or_disabled() {
        use DrawingKind as K;
        let mut chart = chart();
        for (code, shift, kind) in [
            ("KeyT", false, K::TrendLine),
            ("KeyH", false, K::HorizontalLine),
            ("KeyJ", false, K::HorizontalRay),
            ("KeyV", false, K::VerticalLine),
            ("KeyC", false, K::CrossLine),
            ("KeyF", false, K::FibonacciRetracement),
            ("KeyR", true, K::Rectangle),
            ("KeyR", true, K::Rectangle),
        ] {
            assert!(press(&mut chart, alt(code, shift)), "{code}");
            assert_eq!(chart.active_drawing_tool(), Some(kind), "{code}");
        }
        chart.set_drawing_tool(None, None, None);
        assert!(press(&mut chart, held(alt("KeyR", true))));
        assert_eq!(
            chart.active_drawing_tool(),
            None,
            "a held tool key runs once"
        );

        chart.disable_shortcut("tool.trend_line").unwrap();
        assert!(!press(&mut chart, alt("KeyT", false)));
        assert_eq!(chart.active_drawing_tool(), None);
        chart.set_shortcut("scale.toggle_log", &["Alt+K"]).unwrap();
        assert!(!press(&mut chart, alt("KeyL", false)));
        assert!(press(&mut chart, alt("KeyK", false)));
        assert_eq!(
            chart.price_scale_mode(0, false),
            Some(crate::PriceScaleMode::Logarithmic)
        );
    }

    #[test]
    fn duplicate_copies_shown_selected_drawings_on_their_panes_as_one_undo_step() {
        let mut chart = chart();
        with_rsi(&mut chart);
        let text = note(&mut chart);
        let locked = line(&mut chart, 0);
        assert!(chart.set_drawing_locked(locked, true));
        let on_rsi = line(&mut chart, 1);
        let hidden = note(&mut chart);
        assert!(chart.drawing_apply_options(hidden, r#"{"visible":false}"#));
        let before = chart.drawings.len();

        // Arrows never move a locked drawing: the chart pans instead.
        chart.set_selected_drawings(&[locked]);
        let points = chart.drawing(locked).unwrap().points.clone();
        assert!(press(&mut chart, key("ArrowLeft", "ArrowLeft")));
        assert_eq!(chart.drawing(locked).unwrap().points, points);

        chart.set_selected_drawings(&[text, locked, on_rsi, hidden]);
        assert!(press(&mut chart, alt("KeyC", true)));
        let copies = chart.selected_drawings().to_vec();
        assert_eq!(copies.len(), 3, "the hidden drawing is not duplicated");
        assert_eq!(chart.drawings.len(), before + 3);
        let copy = |id| chart.drawing(id).unwrap();
        assert_eq!(copies.iter().filter(|&&id| copy(id).locked).count(), 1);
        assert!(copies.iter().all(|&id| copy(id).visible));
        let rsi_copy = copies
            .iter()
            .find(|&&id| copy(id).pane_index == 1)
            .expect("the RSI-pane drawing stays on its pane");
        assert_eq!(copy(*rsi_copy).points[0].logical, 6.0, "one bar right");

        assert!(
            press(&mut chart, held(alt("KeyC", true))),
            "a held duplicate stays the chart's"
        );
        assert_eq!(chart.drawings.len(), before + 3, "and runs once");
        assert!(chart.undo());
        assert_eq!(chart.drawings.len(), before, "one undo step");
        assert!(chart.drawing(on_rsi).is_some());

        chart.set_selected_drawings(&[hidden]);
        assert!(!press(&mut chart, alt("KeyC", true)), "nothing shown");
        assert!(
            !press(&mut chart, held(alt("KeyC", true))),
            "a repeat of a press that did nothing is the host's"
        );
    }

    #[test]
    fn host_actions_are_unbound_until_the_host_enables_them() {
        use crate::ChartInputEvent as E;
        let mut chart = chart();
        let id = note(&mut chart);
        chart.set_selected_drawings(&[id]);
        chart.take_input_events();
        let mod_c = ctrl(key("c", "KeyC"));
        let mod_v = ctrl(key("v", "KeyV"));
        assert!(!press(&mut chart, mod_c));
        assert!(!press(&mut chart, mod_v));
        assert!(!press(&mut chart, alt("KeyV", true)));
        assert!(chart.take_input_events().is_empty());
        assert_eq!(chart.shortcut_for("Mod+C"), None);
        assert!(
            chart
                .shortcut_chords(ShortcutAction::DrawingCopy)
                .is_empty()
        );

        for bad in ["drawing.nope", "view.reset"] {
            let error = chart
                .set_host_shortcuts(&["drawing.copy", bad])
                .unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidOptions, "{bad}");
        }
        assert!(
            chart.host_shortcuts().is_empty(),
            "nothing changes on error"
        );
        let error = chart.set_shortcut("drawing.copy", &["Alt+R"]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::ShortcutConflict);

        let all = [
            "drawing.copy",
            "drawing.paste",
            "grid.split_side_by_side",
            "grid.split_stacked",
        ];
        chart.set_host_shortcuts(&all).unwrap();
        assert_eq!(chart.shortcut_for("Mod+C"), Some("drawing.copy"));
        assert!(press(&mut chart, mod_c));
        let payload = chart.copy_drawings_json(&[id]).unwrap();
        assert_eq!(
            chart.take_input_events(),
            vec![E::DrawingsCopied(payload.into())]
        );
        assert!(press(&mut chart, held(mod_c)));
        assert!(
            chart.take_input_events().is_empty(),
            "a held copy runs once"
        );
        assert!(press(&mut chart, mod_v));
        assert_eq!(chart.take_input_events(), vec![E::PasteRequested]);
        assert!(press(&mut chart, alt("KeyV", true)));
        assert!(press(&mut chart, alt("KeyH", true)));
        assert_eq!(
            chart.take_input_events(),
            vec![
                E::ShortcutAction("grid.split_side_by_side"),
                E::ShortcutAction("grid.split_stacked")
            ]
        );

        chart.set_selected_drawings(&[]);
        assert!(!press(&mut chart, mod_c), "copy needs a selection");
        assert!(!press(&mut chart, held(mod_c)));
        assert!(chart.take_input_events().is_empty());

        chart.reset_shortcuts();
        assert_eq!(chart.host_shortcuts(), all, "reset keeps host capabilities");
        chart.set_host_shortcuts(&[]).unwrap();
        assert!(!press(&mut chart, mod_v));
    }

    #[test]
    fn paste_keeps_panes_falls_back_to_the_main_pane_and_offsets_further() {
        let mut chart = chart();
        with_rsi(&mut chart);
        let text = note(&mut chart);
        let on_rsi = line(&mut chart, 1);
        let payload = chart.copy_drawings_json(&[text, on_rsi]).unwrap();
        let before = chart.drawings.len();
        let placed = |chart: &ChartEngine, ids: &[crate::DrawingId]| {
            ids.iter()
                .map(|&id| {
                    let drawing = chart.drawing(id).unwrap();
                    (drawing.pane_index, drawing.points[0].logical)
                })
                .collect::<Vec<_>>()
        };

        let first = chart.paste_drawings_keeping_panes(&payload).unwrap();
        assert_eq!(placed(&chart, &first), [(0, 11.0), (1, 6.0)]);
        let second = chart.paste_drawings_keeping_panes(&payload).unwrap();
        assert_eq!(placed(&chart, &second), [(0, 12.0), (1, 7.0)]);
        assert_eq!(chart.selected_drawings(), second.as_slice());
        assert!(chart.undo());
        assert_eq!(chart.drawings.len(), before + 2, "one undo step per paste");

        let missing = payload.replace("\"pane_index\":1", "\"pane_index\":7");
        assert_ne!(missing, payload);
        let fallback = chart.paste_drawings_keeping_panes(&missing).unwrap();
        assert_eq!(
            placed(&chart, &fallback),
            [(0, 11.0), (0, 6.0)],
            "a missing pane falls back to the main pane; a new payload restarts the offset"
        );
    }

    #[test]
    fn replay_keys_win_and_new_actions_reveal_no_future_bars() {
        let mut chart = chart();
        chart
            .replay_select_time((1_000 + 30 * 60) * 1_000_000)
            .unwrap();
        let bars = |chart: &ChartEngine| chart.data.merged_times().len();
        let start = bars(&chart);
        assert!(start < 60);
        let id = note(&mut chart);
        chart.set_selected_drawings(&[id]);
        let points = chart.drawing(id).unwrap().points.clone();
        let shift = |name| KeyInput {
            shift: true,
            ..key(name, name)
        };
        assert!(press(&mut chart, shift("ArrowRight")));
        assert_eq!(bars(&chart), start + 1);
        assert!(press(&mut chart, shift("ArrowLeft")));
        assert_eq!(bars(&chart), start);
        assert_eq!(chart.drawing(id).unwrap().points, points, "replay wins");

        for input in [
            alt("KeyL", false),
            alt("KeyP", false),
            alt("KeyI", false),
            alt("KeyC", true),
            alt("KeyT", false),
            KeyInput {
                ctrl: true,
                alt: true,
                ..key("?", "KeyH")
            },
        ] {
            press(&mut chart, input);
            assert_eq!(bars(&chart), start, "{input:?}");
        }
    }

    #[test]
    fn once_per_press_actions_never_repeat() {
        for action in ShortcutAction::ALL {
            if action.once_per_press() {
                assert!(!action.repeats(), "{}", action.id());
            }
        }
    }

    #[test]
    fn shortcuts_report_no_keys_for_disabled_host_actions() {
        let mut chart = chart();
        let entry = |chart: &ChartEngine, id: &str| {
            chart
                .shortcuts()
                .into_iter()
                .find(|entry| entry.id == id)
                .unwrap()
        };
        let copy = entry(&chart, "drawing.copy");
        assert!(copy.keys.is_empty(), "a disabled host action has no keys");
        assert_eq!(copy.default_keys, ["Mod+C"]);
        assert_eq!(entry(&chart, "view.reset").keys, ["Home", "Alt+R"]);
        chart.set_host_shortcuts(&["drawing.copy"]).unwrap();
        assert_eq!(entry(&chart, "drawing.copy").keys, ["Mod+C"]);
        assert!(entry(&chart, "drawing.paste").keys.is_empty());
    }

    #[test]
    fn hide_all_and_scale_keys_queue_events_for_hosts() {
        use crate::ChartInputEvent as E;
        let mut chart = chart();
        note(&mut chart);
        chart.take_input_events();
        let ctrl_alt_h = KeyInput {
            ctrl: true,
            alt: true,
            ..key("?", "KeyH")
        };
        assert!(press(&mut chart, ctrl_alt_h));
        assert_eq!(chart.take_input_events(), [E::DrawingsHiddenChanged(true)]);
        assert!(press(&mut chart, ctrl_alt_h));
        assert_eq!(chart.take_input_events(), [E::DrawingsHiddenChanged(false)]);
        for code in ["KeyL", "KeyP", "KeyI"] {
            assert!(press(&mut chart, alt(code, false)), "{code}");
            assert_eq!(chart.take_input_events(), [E::PriceScaleChanged], "{code}");
        }
    }

    #[test]
    fn pasting_while_drawings_are_hidden_shows_them() {
        let mut chart = chart();
        let id = note(&mut chart);
        let payload = chart.copy_drawings_json(&[id]).unwrap();
        assert!(chart.set_drawings_hidden(true));
        let pasted = chart.paste_drawings_keeping_panes(&payload).unwrap();
        assert!(!chart.drawings_hidden());
        assert_eq!(chart.selected_drawings(), pasted.as_slice());
    }

    #[test]
    fn a_duplicate_without_ids_for_every_copy_changes_nothing() {
        let mut chart = chart();
        let first = note(&mut chart);
        let second = line(&mut chart, 0);
        let hidden = note(&mut chart);
        assert!(chart.drawing_apply_options(hidden, r#"{"visible":false}"#));
        let selection = [first, second, hidden];
        chart.set_selected_drawings(&selection);
        let before = chart.drawings.len();
        // Room for one copy but not two.
        chart.next_drawing_id = crate::DrawingId::MAX - 1;
        assert!(!press(&mut chart, alt("KeyC", true)));
        assert!(chart.duplicate_selected_drawings().is_empty());
        assert_eq!(chart.drawings.len(), before);
        assert_eq!(chart.selected_drawings(), selection.as_slice());
        assert_eq!(chart.next_drawing_id, crate::DrawingId::MAX - 1);
        assert!(chart.clone_selected_drawings(1.0, 0.0).is_empty());
        assert_eq!(chart.drawings.len(), before, "no partial clone");
    }

    #[test]
    fn an_oversize_copy_consumes_the_key_and_reports_the_limit() {
        use crate::ChartInputEvent as E;
        let mut chart = chart();
        chart.set_host_shortcuts(&["drawing.copy"]).unwrap();
        let text = serde_json::json!({ "text": "x".repeat(200) }).to_string();
        let ids = (0..400)
            .map(|i| {
                chart
                    .add_drawing(
                        DrawingKind::Text,
                        0,
                        vec![DrawingPoint {
                            logical: f64::from(i % 50),
                            price: 100.0,
                        }],
                        Some(&text),
                    )
                    .unwrap()
            })
            .collect::<Vec<_>>();
        chart.set_selected_drawings(&ids);
        chart.take_input_events();
        assert!(press(&mut chart, ctrl(key("c", "KeyC"))));
        match chart.take_input_events().as_slice() {
            [E::DrawingsCopyFailed(error)] => {
                assert_eq!(error.code(), ErrorCode::ResourceLimit);
            }
            events => panic!("{events:?}"),
        }
    }
}
