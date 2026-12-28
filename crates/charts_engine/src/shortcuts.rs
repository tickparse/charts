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

use ShortcutScope::{Chart, Drawing, Replay};

/// Indexed by `ShortcutAction as usize`; order matches [`ShortcutAction::ALL`].
const SPECS: [Spec; 27] = [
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
];

impl ShortcutAction {
    pub const ALL: [Self; 27] = [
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
}

impl Default for ShortcutTable {
    fn default() -> Self {
        Self {
            platform: ShortcutPlatform::default(),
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

    /// The action a press runs given which scopes are live.
    pub(crate) fn resolve(
        &self,
        chord: KeyChord,
        replay: bool,
        drawing: bool,
    ) -> Option<ShortcutAction> {
        [(Replay, replay), (Drawing, drawing), (Chart, true)]
            .into_iter()
            .filter(|&(_, live)| live)
            .find_map(|(scope, _)| {
                ShortcutAction::ALL.into_iter().find(|&action| {
                    action.scope() == scope
                        && self
                            .chords(action)
                            .iter()
                            .any(|bound| bound.on_platform(self.platform) == chord)
                })
            })
    }

    /// Another action in the same scope already using `chord` on any platform.
    fn conflict(&self, action: ShortcutAction, chord: KeyChord) -> Option<ShortcutAction> {
        let chord = chord.on_platform(ShortcutPlatform::Other);
        ShortcutAction::ALL.into_iter().find(|&other| {
            other != action
                && other.scope() == action.scope()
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

fn texts(chords: &[KeyChord]) -> Vec<String> {
    chords.iter().map(|chord| chord.text()).collect()
}

impl ChartEngine {
    /// Every shortcut action with its live and factory chords.
    pub fn shortcuts(&self) -> Vec<ShortcutEntry> {
        let table = &self.input.shortcuts;
        ShortcutAction::ALL
            .into_iter()
            .map(|action| ShortcutEntry {
                id: action.id(),
                keys: texts(table.chords(action)),
                default_keys: texts(&action.default_chords()),
            })
            .collect()
    }

    /// The live chords of one action.
    pub fn shortcut_chords(&self, action: ShortcutAction) -> &[KeyChord] {
        self.input.shortcuts.chords(action)
    }

    /// Replace an action's chords. Fails with `invalid_options` for an unknown action, bad key
    /// text or more than [`MAX_SHORTCUT_CHORDS`], and with `shortcut_conflict` when another action
    /// in the same scope uses a chord. Nothing changes on failure.
    pub fn set_shortcut(&mut self, id: &str, keys: &[&str]) -> Result<(), ChartError> {
        let action = ShortcutAction::from_id(id).ok_or_else(|| unknown_action(id))?;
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
        for &chord in &chords {
            if let Some(other) = self.input.shortcuts.conflict(action, chord) {
                return Err(ChartError::new(
                    ErrorCode::ShortcutConflict,
                    format!("`{}` is already used by `{}`", chord.text(), other.id()),
                ));
            }
        }
        self.input.shortcuts.chords[action as usize] = chords;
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

    /// Restore every factory chord.
    pub fn reset_shortcuts(&mut self) {
        let platform = self.input.shortcuts.platform;
        self.input.shortcuts = ShortcutTable {
            platform,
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
        assert_eq!(
            chart.scroll_position(),
            -31.0,
            "a press moves exactly one bar"
        );
        chart.input_tick(100.0);
        assert_eq!(chart.scroll_position(), -31.0, "a tap never glides");
        assert!(chart.input_key_up(crate::ChartKey::ArrowLeft));
        assert!(press(&mut chart, ctrl(key("ArrowLeft", "ArrowLeft"))));
        assert_eq!(chart.scroll_position(), -41.0);
        assert!(chart.input_key_up(crate::ChartKey::ArrowLeft));
        assert!(press(&mut chart, ctrl(key("ArrowRight", "ArrowRight"))));
        assert_eq!(chart.scroll_position(), -31.0);
        assert!(chart.input_key_up(crate::ChartKey::ArrowRight));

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
        assert_eq!(chart.scroll_position(), -31.0);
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
}
