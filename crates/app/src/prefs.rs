use std::path::PathBuf;

use gpui_kit::{App, Global};
use l10n::tr;
use serde::{Deserialize, Serialize};

use crate::panels::PanelTab;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effects {
    On,
    Subtle,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Autosave {
    Off,
    /// After 2 s idle and when the window loses focus.
    Idle,
    Blur,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alignment {
    #[default]
    Left,
    Justified,
}

/// The file keeps its blank line either way; only the page is drawn differently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParagraphLook {
    #[default]
    Spaced,
    Indented,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CutLook {
    #[default]
    Text,
    Mark,
}

/// How comments show in editing (COM-4). With the Comments tab open they are ticks either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommentLook {
    #[default]
    Notes,
    Ticks,
}

impl CutLook {
    pub fn look(self) -> doc_model::Look {
        match self {
            CutLook::Text => doc_model::Look::Text,
            CutLook::Mark => doc_model::Look::Mark,
        }
    }
}

thread_local! {
    /// Read by `DocModel::present` without the app; per thread, so each test has its own.
    static CUT_LOOK: std::cell::Cell<CutLook> = const { std::cell::Cell::new(CutLook::Text) };
}

pub fn cut_look() -> doc_model::Look {
    CUT_LOOK.with(|c| c.get()).look()
}

/// Documents presented from now on follow it. Returns whether it changed.
pub fn publish(p: &Prefs) -> bool {
    CUT_LOOK.with(|c| c.replace(p.cut_look)) != p.cut_look
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SpellCheck {
    #[default]
    Always,
    Editing,
    Off,
}

/// Prefs saved before the choice have `true` or `false`.
impl<'de> Deserialize<'de> for SpellCheck {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Bool(bool),
            Name(String),
        }
        Ok(match Saved::deserialize(d)? {
            Saved::Bool(true) => SpellCheck::Always,
            Saved::Bool(false) => SpellCheck::Off,
            Saved::Name(n) => match n.as_str() {
                "editing" => SpellCheck::Editing,
                "off" => SpellCheck::Off,
                _ => SpellCheck::Always,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WheelSwitch {
    #[default]
    Always,
    WithOption,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CounterShows {
    #[default]
    WordsChars,
    Words,
    ReadingTime,
}

impl CounterShows {
    pub const ALL: [CounterShows; 3] = [CounterShows::WordsChars, CounterShows::Words, CounterShows::ReadingTime];

    pub fn label(self) -> &'static str {
        match self {
            CounterShows::WordsChars => tr!("words + chars"),
            CounterShows::Words => tr!("words"),
            CounterShows::ReadingTime => tr!("reading time"),
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|c| *c == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// What Zen writing keeps at full ink.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ZenFocus {
    /// The caret's sentence (`prose::sentences`, as ⇧⌘A and the sentence keys).
    Sentence,
    /// The wrapped row the caret is on.
    Line,
    #[default]
    Paragraph,
}

/// How Zen writing dims the rest: flat, or fainter step by step away from what stays bright.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ZenFade {
    #[default]
    Off,
    Near,
    WholePage,
}

/// How Private mode draws the text it hides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HiddenLook {
    /// One dot per character.
    #[default]
    Dots,
    /// One x-height bar per word.
    Bars,
    /// One full-height bar per word.
    Solid,
    /// The text itself, blurred.
    Blur,
}

impl HiddenLook {
    pub const ALL: [HiddenLook; 4] = [HiddenLook::Dots, HiddenLook::Bars, HiddenLook::Solid, HiddenLook::Blur];

    pub fn name(self) -> &'static str {
        match self {
            HiddenLook::Dots => tr!("Dots"),
            HiddenLook::Bars => tr!("Bars"),
            HiddenLook::Solid => tr!("Solid"),
            HiddenLook::Blur => tr!("Blurred ink"),
        }
    }
}

/// The caret's look on the page, in notes and in fields; a field keeps a bar when it's hidden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaretShape {
    #[default]
    Bar,
    /// A line under the next character, one `n` wide.
    Underline,
    Hidden,
}

/// What Private mode leaves readable around the caret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StaysVisible {
    #[default]
    Word,
    Sentence,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Dark,
    Light,
    System,
}

impl Appearance {
    /// Prefs saved before the light theme have no appearance: they keep the dark look.
    fn saved_before_light() -> Self {
        Appearance::Dark
    }
}

/// Prefs saved before themes have none: they keep the palettes they were built with.
fn saved_before_themes() -> String {
    "dostoevsky".into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HandFont {
    Caveat,
    Shantell,
    BadScript,
}

impl HandFont {
    pub const ALL: [HandFont; 3] = [HandFont::BadScript, HandFont::Caveat, HandFont::Shantell];

    pub fn family(self) -> &'static str {
        match self {
            HandFont::Caveat => crate::theme::CAVEAT,
            HandFont::Shantell => crate::theme::SHANTELL,
            HandFont::BadScript => crate::theme::BAD_SCRIPT,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            HandFont::Caveat => "Caveat",
            HandFont::Shantell => "Shantell Sans",
            HandFont::BadScript => "Bad Script",
        }
    }

    /// The code's sizes were set for Caveat (narrow, small x-height); the others fill the same
    /// places a size smaller.
    pub fn scale(self) -> f32 {
        match self {
            HandFont::Caveat => 1.,
            HandFont::Shantell => 0.78,
            HandFont::BadScript => 0.86,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    #[serde(default = "Appearance::saved_before_light")]
    pub appearance: Appearance,
    /// A theme id: a built-in, or a file in `Themes/` (theme.rs).
    #[serde(default = "saved_before_themes")]
    pub theme: String,
    /// Editing's theme (dsky-ade6); `None` is the same as writing's, as prefs saved before it have.
    pub editing_theme: Option<String>,
    /// 1 is opaque.
    pub background_opacity: f32,
    pub font_family: String,
    pub hand_font: HandFont,
    pub hand_headings: bool,
    pub font_size: f32,
    pub column_chars: u32,
    pub line_spacing: f32,
    pub alignment: Alignment,
    pub hyphenation: bool,
    pub paragraphs: ParagraphLook,
    pub smart_punctuation: bool,
    /// Fix two capitals, a lone English i and a sentence's first letter as you type (dsky-9yxn).
    pub fix_capitals: bool,
    /// Swap a word the spell checker is sure is a typo when it ends (dsky-nke1.6); off at first.
    pub correct_typos: bool,
    /// A ⇧ tapped alone grows the selection.
    pub tap_shift: bool,
    pub spell_check: SpellCheck,
    pub caret: CaretShape,
    pub caret_blink: bool,
    pub zen_writing: bool,
    pub zen_focus: ZenFocus,
    pub zen_fade: ZenFade,
    pub typewriter: bool,
    /// Writing mode hides the page's text (paint only; the document is untouched).
    pub private_mode: bool,
    pub hidden_look: HiddenLook,
    pub stays_visible: StaysVisible,
    pub sounds: bool,
    pub volume: f32,
    pub hover_label: bool,
    /// Buttons above a selection the mouse made.
    pub selection_buttons: bool,
    pub wheel: WheelSwitch,
    pub remember_pairings: bool,
    /// The opacity of cuts' faded text.
    pub ghost_opacity: f32,
    pub cut_look: CutLook,
    pub comment_look: CommentLook,
    pub counter_shows: CounterShows,
    pub effects: Effects,
    pub autosave: Autosave,
    pub backups: bool,
    pub default_folder: Option<PathBuf>,
    pub sidebar_width: f32,
    pub overflow_width: f32,
    /// Keys are in the Keychain, not here.
    pub ai: AiPrefs,
    /// A language code (`ru`, `pt-BR`); `None` follows macOS.
    pub language: Option<String>,
    pub welcome_shown: bool,
    /// The newest version run here: a newer one shows its note once (whats_new.rs).
    pub last_seen_version: Option<String>,
    /// Linux: Not Now said to *Add Dostoevsky to your apps*; two and it stops asking (desktop_entry).
    pub linux_add_declined: u8,
    /// Linux: languages the foot line has said have no spelling dictionary (dictionaries.rs).
    pub dictionaries_told: Vec<String>,
    /// The old opt-in daily check's answer (1.0.x): a "no" keeps automatic updates off.
    pub check_updates: Option<bool>,
    /// Automatic updates in the .dmg and .msi builds (updates.rs); `None` follows `check_updates`.
    pub auto_update: Option<bool>,
    /// What each mode had open when it was left, put back when you come back to it.
    pub panels: ModePanels,
    /// Which side each panel tab lives on, in header order: one layout for every window.
    pub panel_tabs: crate::panels::TabLayout,
}

/// The tabs a mode had showing, a side each.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedPanels")]
pub struct Panels {
    pub open: Vec<PanelTab>,
}

/// Before tabs could change sides: the left panel's tab, and whether the right panel was open.
#[derive(Default, Deserialize)]
#[serde(default)]
struct SavedPanels {
    open: Option<Vec<PanelTab>>,
    left: Option<PanelTab>,
    cuts: bool,
}

impl From<SavedPanels> for Panels {
    fn from(s: SavedPanels) -> Self {
        let open = s.open.unwrap_or_else(|| s.left.into_iter().chain(s.cuts.then_some(PanelTab::Cuts)).collect());
        Panels { open }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModePanels {
    pub writing: Panels,
    pub editing: Panels,
}

/// Writing starts with nothing open; editing on Review, which has no other button.
impl Default for ModePanels {
    fn default() -> Self {
        ModePanels { writing: Panels::default(), editing: Panels { open: vec![PanelTab::Review] } }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiPrefs {
    pub enabled: bool,
    pub services: Vec<ai::Service>,
    /// For ⌥⌘A and `??`.
    pub quick: Option<ai::ModelRef>,
    /// For the Lab and trims.
    pub deep: Option<ai::ModelRef>,
    /// Asked once per service off this Mac, before its first request.
    pub allowed: Vec<ai::ServiceKind>,
    pub ideas: usize,
    /// Translate's languages, most recent first (`ai::translate::remember`).
    pub translate_recent: Vec<String>,
}

impl Default for AiPrefs {
    fn default() -> Self {
        // OpenRouter is listed from the start, waiting for Connect.
        AiPrefs { enabled: true, services: vec![ai::Service::new(ai::ServiceKind::OpenRouter)], quick: None, deep: None, allowed: Vec::new(), ideas: 5, translate_recent: Vec::new() }
    }
}

impl AiPrefs {
    pub fn service(&self, kind: ai::ServiceKind) -> Option<&ai::Service> {
        self.services.iter().find(|s| s.kind == kind)
    }

    pub fn slot(&self, slot: ai::cost::Slot) -> Option<&ai::ModelRef> {
        match slot {
            ai::cost::Slot::Quick => self.quick.as_ref(),
            ai::cost::Slot::Deep => self.deep.as_ref(),
        }
    }

    pub const IDEAS: [usize; 4] = [3, 5, 8, 10];

    /// Kept to 1–10 whatever a hand-edited file says.
    pub fn ideas(&self) -> usize {
        self.ideas.clamp(1, 10)
    }

    pub fn set_slot(&mut self, slot: ai::cost::Slot, m: Option<ai::ModelRef>) {
        match slot {
            ai::cost::Slot::Quick => self.quick = m,
            ai::cost::Slot::Deep => self.deep = m,
        }
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            appearance: Appearance::System,
            theme: saved_before_themes(),
            editing_theme: None,
            background_opacity: 1.,
            font_family: crate::theme::PLEX.into(),
            hand_font: HandFont::BadScript,
            hand_headings: true,
            font_size: 19.,
            column_chars: 66,
            line_spacing: 1.8,
            alignment: Alignment::Left,
            hyphenation: false,
            paragraphs: ParagraphLook::Spaced,
            smart_punctuation: true,
            fix_capitals: true,
            correct_typos: false,
            tap_shift: false,
            spell_check: SpellCheck::Always,
            caret: CaretShape::Bar,
            caret_blink: true,
            zen_writing: true,
            zen_focus: ZenFocus::Paragraph,
            zen_fade: ZenFade::Off,
            typewriter: true,
            private_mode: false,
            hidden_look: HiddenLook::Dots,
            stays_visible: StaysVisible::Word,
            sounds: true,
            volume: 0.5,
            hover_label: true,
            selection_buttons: true,
            wheel: WheelSwitch::Always,
            remember_pairings: true,
            ghost_opacity: 0.12,
            cut_look: CutLook::Text,
            comment_look: CommentLook::Notes,
            counter_shows: CounterShows::WordsChars,
            effects: Effects::On,
            autosave: Autosave::Idle,
            backups: true,
            default_folder: None,
            sidebar_width: crate::sidebar::WIDTH,
            overflow_width: crate::overflow::WIDTH,
            ai: AiPrefs::default(),
            language: None,
            welcome_shown: false,
            linux_add_declined: 0,
            dictionaries_told: Vec::new(),
            last_seen_version: None,
            check_updates: None,
            auto_update: None,
            panels: ModePanels::default(),
            panel_tabs: Default::default(),
        }
    }
}

impl Global for Prefs {}

impl Prefs {
    /// Automatic updates: on unless switched off, or the writer said no to 1.0.x's daily check.
    #[cfg_attr(not(feature = "updates"), allow(dead_code))]
    pub fn updates_on(&self) -> bool {
        self.auto_update.unwrap_or(self.check_updates != Some(false))
    }

    pub fn path() -> Option<PathBuf> {
        crate::files::support_dir().map(|d| d.join("prefs.json"))
    }

    /// The page's four sizes, smallest first. ⌘= and ⌘− (View → Text) step the same set
    /// Preferences → Page offers; ⌘0 returns to the default, 19.
    pub const TEXT_SIZES: [f32; 4] = [15., 17., 19., 21.];

    /// The next size up (`dir` positive) or down, stopping at the ends. Returns whether it moved.
    pub fn step_text_size(&mut self, dir: i32) -> bool {
        let next = if dir > 0 {
            Self::TEXT_SIZES.iter().copied().find(|&s| s > self.font_size)
        } else {
            Self::TEXT_SIZES.iter().copied().rev().find(|&s| s < self.font_size)
        };
        match next {
            Some(s) => {
                self.font_size = s;
                true
            }
            None => false,
        }
    }

    pub fn load() -> Prefs {
        Self::path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(json) = serde_json::to_vec_pretty(self) {
                let _ = std::fs::write(p, json);
            }
        }
    }

    pub fn get(cx: &App) -> &Prefs {
        cx.global::<Prefs>()
    }

    /// Reset All Settings (Preferences → General): the defaults, keeping the language (reset, it
    /// would strand anyone not writing the app in their system's language), the AI services
    /// connected and allowed (their keys stay in the Keychain), and what the app remembers
    /// about itself, so the welcome page and What's new don't come back. The model picks go;
    /// `assist::reset_prefs` fills them again from the services.
    pub fn reset(&self) -> Prefs {
        Prefs {
            language: self.language.clone(),
            ai: AiPrefs { services: self.ai.services.clone(), allowed: self.ai.allowed.clone(), ..AiPrefs::default() },
            welcome_shown: self.welcome_shown,
            linux_add_declined: self.linux_add_declined,
            dictionaries_told: self.dictionaries_told.clone(),
            last_seen_version: self.last_seen_version.clone(),
            ..Prefs::default()
        }
    }

    /// The settings as they were before Reset All Settings or Import Settings, beside
    /// `prefs.json`, for support.
    pub fn save_before_reset(&self) {
        if let Some(p) = Self::path().map(|p| p.with_file_name("prefs-before-reset.json")) {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(json) = serde_json::to_vec_pretty(self) {
                let _ = std::fs::write(p, json);
            }
        }
    }

    /// `DOSTOEVSKY_LANG` (screenshot scripts pin English), the one chosen in Settings, or the
    /// first of macOS's that has a catalog.
    pub fn ui_language(&self) -> l10n::Lang {
        std::env::var("DOSTOEVSKY_LANG")
            .ok()
            .as_deref()
            .and_then(l10n::Lang::from_code)
            .or_else(|| self.language.as_deref().and_then(l10n::Lang::from_code))
            .unwrap_or_else(|| l10n::negotiate(&crate::platform::preferred_languages()))
    }

    /// Effects after Reduce Motion.
    pub fn motion(&self) -> Effects {
        if crate::platform::reduce_motion() {
            Effects::Off
        } else {
            self.effects
        }
    }
}

/// Calls `$m!` with every setting a project can have of its own (dsky-w8tl), in Preferences' order.
macro_rules! own_fields {
    ($m:ident) => {
        $m!(font_family, hand_headings, font_size, column_chars, line_spacing, alignment, hyphenation, paragraphs, zen_writing, typewriter, private_mode, smart_punctuation, fix_capitals, correct_typos, spell_check)
    };
}

/// A project's own page and writing settings (dsky-w8tl): each `None` follows Preferences. Kept as
/// `.dostoevsky` lines named as `prefs.json` names them, or in a plain folder's memory.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageOwn {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_headings: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_chars: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alignment: Option<Alignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hyphenation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraphs: Option<ParagraphLook>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zen_writing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typewriter: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_mode: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smart_punctuation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix_capitals: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correct_typos: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spell_check: Option<SpellCheck>,
}

impl PageOwn {
    /// The settings Preferences shows under a project's Writing; the rest are its Page (dsky-xgvl).
    pub const WRITING: [&'static str; 7] = ["zen_writing", "typewriter", "private_mode", "smart_punctuation", "fix_capitals", "correct_typos", "spell_check"];

    pub fn is_empty(&self) -> bool {
        *self == PageOwn::default()
    }

    /// How many of Writing's settings (`writing`), or of Page's, the project has of its own.
    pub fn count(&self, writing: bool) -> usize {
        self.names().iter().filter(|n| Self::WRITING.contains(n) == writing).count()
    }

    /// Writing's settings (`writing`), or Page's, back to following Preferences.
    pub fn clear(&mut self, writing: bool) {
        macro_rules! clear {
            ($($f:ident),*) => { $( if Self::WRITING.contains(&stringify!($f)) == writing { self.$f = None; } )* };
        }
        own_fields!(clear);
    }

    /// `p` with this project's own settings over it.
    pub fn over(&self, p: &Prefs) -> Prefs {
        let mut p = p.clone();
        macro_rules! set {
            ($($f:ident),*) => { $( if let Some(v) = &self.$f { p.$f = v.clone(); } )* };
        }
        own_fields!(set);
        p
    }

    /// As `over`, without a copy when the project has nothing of its own.
    pub fn on<'a>(&self, p: &'a Prefs) -> std::borrow::Cow<'a, Prefs> {
        if self.is_empty() {
            std::borrow::Cow::Borrowed(p)
        } else {
            std::borrow::Cow::Owned(self.over(p))
        }
    }

    /// A change made from a menu or a key in a project window (D3): `before` and `after` are what
    /// the window showed; a setting the project has of its own changes here, any other in `general`.
    pub fn split(&mut self, before: &Prefs, after: &Prefs, general: &mut Prefs) {
        macro_rules! split {
            ($($f:ident),*) => { $(
                if after.$f != before.$f {
                    if self.$f.is_some() { self.$f = Some(after.$f.clone()); } else { general.$f = after.$f.clone(); }
                }
            )* };
        }
        own_fields!(split);
    }

    /// The settings this project has of its own, by their `prefs.json` names.
    pub fn names(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        macro_rules! names {
            ($($f:ident),*) => { $( if self.$f.is_some() { out.push(stringify!($f)); } )* };
        }
        own_fields!(names);
        out
    }

    /// As `.dostoevsky` lines: `(key, value)`.
    pub fn lines(&self) -> Vec<(&'static str, String)> {
        let value = |v: serde_json::Value| match v {
            serde_json::Value::String(s) => s,
            other => other.to_string(),
        };
        match serde_json::to_value(self) {
            Ok(serde_json::Value::Object(map)) => {
                let mut out = Vec::new();
                macro_rules! lines {
                    ($($f:ident),*) => { $( if let Some(v) = map.get(stringify!($f)) { out.push((stringify!($f), value(v.clone()))); } )* };
                }
                own_fields!(lines);
                out
            }
            _ => Vec::new(),
        }
    }

    /// Takes a `.dostoevsky` line; returns whether `key` is one of these. A value this version
    /// can't read is left out, so it follows Preferences.
    pub fn read(&mut self, key: &str, value: &str) -> bool {
        let v = value.trim();
        let flag = || match v {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        };
        let named = |v: &str| serde_json::Value::String(v.to_string());
        match key {
            "font_family" => self.font_family = crate::sheets::PAGE_FONTS.iter().find(|(family, _)| *family == v).map(|(family, _)| family.to_string()),
            "hand_headings" => self.hand_headings = flag(),
            "font_size" => self.font_size = v.parse().ok().filter(|s: &f32| (8. ..=48.).contains(s)),
            "column_chars" => self.column_chars = v.parse().ok().filter(|c: &u32| (20..=200).contains(c)),
            "line_spacing" => self.line_spacing = v.parse().ok().filter(|s: &f32| (1. ..=4.).contains(s)),
            "alignment" => self.alignment = serde_json::from_value(named(v)).ok(),
            "hyphenation" => self.hyphenation = flag(),
            "paragraphs" => self.paragraphs = serde_json::from_value(named(v)).ok(),
            "zen_writing" => self.zen_writing = flag(),
            "typewriter" => self.typewriter = flag(),
            "private_mode" => self.private_mode = flag(),
            "smart_punctuation" => self.smart_punctuation = flag(),
            "fix_capitals" => self.fix_capitals = flag(),
            "correct_typos" => self.correct_typos = flag(),
            "spell_check" => self.spell_check = serde_json::from_value(named(v)).ok().filter(|_| matches!(v, "always" | "editing" | "off")),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Alignment, PageOwn, ParagraphLook, Prefs, SpellCheck};

    #[test]
    fn prefs_saved_before_editing_themes_edit_in_the_writing_theme() {
        let old: Prefs = serde_json::from_str(r#"{"theme": "aurora"}"#).unwrap();
        assert_eq!((old.theme.as_str(), old.editing_theme), ("aurora", None));
    }

    #[test]
    fn prefs_saved_before_themes_keep_the_original_look() {
        let old: Prefs = serde_json::from_str(r#"{"font_size":17.0}"#).unwrap();
        assert_eq!(old.theme, "dostoevsky");
    }

    #[test]
    fn panels_saved_before_tabs_moved_still_read() {
        use crate::panels::PanelTab;
        let read = |json: &str| serde_json::from_str::<Prefs>(json).unwrap().panels;
        let old = read(r#"{"panels": {"writing": {"left": "project", "cuts": true}, "editing": {"left": null, "cuts": false}}}"#);
        assert_eq!(old.writing.open, vec![PanelTab::Project, PanelTab::Cuts]);
        assert!(old.editing.open.is_empty());
        let new = read(r#"{"panels": {"writing": {"open": ["comments"]}}}"#);
        assert_eq!(new.writing.open, vec![PanelTab::Comments]);
        assert_eq!(new.editing.open, vec![PanelTab::Review], "editing's default");
    }

    /// Every field is sorted into reset or kept: a new one fails here until it's placed.
    #[test]
    fn reset_keeps_only_what_isnt_a_setting() {
        use crate::prefs::{Appearance, CaretShape};
        const KEPT: &[&str] = &["language", "welcome_shown", "last_seen_version", "linux_add_declined", "dictionaries_told"];
        const KEPT_AI: &[&str] = &["services", "allowed"];
        #[rustfmt::skip]
        const RESET: &[&str] = &["appearance", "theme", "editing_theme", "background_opacity", "font_family", "hand_font", "hand_headings", "font_size",
            "column_chars", "line_spacing", "alignment", "hyphenation", "paragraphs", "smart_punctuation", "fix_capitals", "correct_typos", "tap_shift", "spell_check",
            "caret", "caret_blink", "zen_writing", "zen_focus", "zen_fade", "typewriter", "private_mode", "hidden_look", "stays_visible",
            "sounds", "volume", "hover_label", "selection_buttons", "wheel", "remember_pairings", "ghost_opacity", "cut_look",
            "comment_look", "counter_shows", "effects", "autosave", "backups", "default_folder", "sidebar_width", "overflow_width", "ai",
            "check_updates", "auto_update", "panels", "panel_tabs"];
        const RESET_AI: &[&str] = &["enabled", "quick", "deep", "ideas", "translate_recent"];
        let keys = |v: &serde_json::Value| {
            let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        let sorted = |a: &[&[&str]]| {
            let mut k: Vec<String> = a.iter().flat_map(|s| s.iter().map(|s| s.to_string())).collect();
            k.sort();
            k
        };
        let json = serde_json::to_value(Prefs::default()).unwrap();
        assert_eq!(keys(&json), sorted(&[KEPT, RESET]), "a field of Prefs isn't sorted into KEPT or RESET");
        assert_eq!(keys(&json["ai"]), sorted(&[KEPT_AI, RESET_AI]), "a field of AiPrefs isn't sorted");

        let mut own = Prefs {
            appearance: Appearance::Light,
            theme: "manuscript".into(),
            editing_theme: Some("aurora".into()),
            font_size: 21.,
            caret: CaretShape::Underline,
            private_mode: true,
            default_folder: Some("/tmp/writing".into()),
            sidebar_width: 400.,
            auto_update: Some(false),
            language: Some("ru".into()),
            welcome_shown: true,
            last_seen_version: Some("1.1.0".into()),
            ..Prefs::default()
        };
        own.ai.enabled = false;
        own.ai.ideas = 8;
        own.ai.quick = Some(ai::ModelRef { service: ai::ServiceKind::OpenRouter, model: "m".into() });
        own.ai.services.push(ai::Service::new(ai::ServiceKind::Ollama));
        own.ai.allowed.push(ai::ServiceKind::Ollama);
        let reset = own.reset();
        let (r, o) = (serde_json::to_value(&reset).unwrap(), serde_json::to_value(&own).unwrap());
        let d = serde_json::to_value(Prefs::default()).unwrap();
        for k in KEPT {
            assert_eq!(r[k], o[k], "{k} is kept");
        }
        for k in KEPT_AI {
            assert_eq!(r["ai"][k], o["ai"][k], "ai.{k} is kept");
        }
        for k in RESET.iter().filter(|k| **k != "ai") {
            assert_eq!(r[k], d[k], "{k} is reset");
        }
        for k in RESET_AI {
            assert_eq!(r["ai"][k], d["ai"][k], "ai.{k} is reset");
        }
        assert_eq!(reset.reset(), reset, "nothing left to reset");
    }

    #[test]
    fn spell_check_reads_the_old_switch() {
        let read = |json: &str| serde_json::from_str::<Prefs>(json).unwrap().spell_check;
        assert_eq!(read(r#"{"spell_check": true}"#), SpellCheck::Always);
        assert_eq!(read(r#"{"spell_check": false}"#), SpellCheck::Off);
        assert_eq!(read(r#"{"spell_check": "editing"}"#), SpellCheck::Editing);
        assert_eq!(read("{}"), SpellCheck::Always);
        let saved = serde_json::to_string(&Prefs { spell_check: SpellCheck::Editing, ..Prefs::default() }).unwrap();
        assert!(saved.contains(r#""spell_check":"editing""#), "{saved}");
    }

    #[test]
    fn a_project_page_reads_back_its_lines() {
        let own = PageOwn {
            font_family: Some(crate::theme::LITERATA.into()),
            font_size: Some(21.),
            line_spacing: Some(2.8),
            alignment: Some(Alignment::Justified),
            hyphenation: Some(false),
            paragraphs: Some(ParagraphLook::Indented),
            private_mode: Some(true),
            spell_check: Some(SpellCheck::Off),
            ..PageOwn::default()
        };
        let mut back = PageOwn::default();
        for (k, v) in own.lines() {
            assert!(back.read(k, &v), "{k} = {v}");
        }
        assert_eq!(back, own);
        assert_eq!(own.names(), ["font_family", "font_size", "line_spacing", "alignment", "hyphenation", "paragraphs", "private_mode", "spell_check"]);
        let mut odd = PageOwn::default();
        for (k, v) in [("font_family", "Comic Sans"), ("font_size", "big"), ("alignment", "centre"), ("spell_check", "sometimes"), ("zen_writing", "yes")] {
            assert!(odd.read(k, v));
        }
        assert!(odd.is_empty(), "values it can't read follow Preferences: {odd:?}");
        assert!(!odd.read("theme", "manuscript"));
    }

    #[test]
    fn a_project_page_lies_over_general() {
        let general = Prefs::default();
        let own = PageOwn { font_size: Some(21.), private_mode: Some(true), ..PageOwn::default() };
        let p = own.over(&general);
        assert_eq!((p.font_size, p.private_mode, p.column_chars), (21., true, general.column_chars));
        assert!(matches!(PageOwn::default().on(&general), std::borrow::Cow::Borrowed(_)));

        // ⌘= in a project window: its own size grows there; a size it follows grows in General (D3).
        let (mut own, mut g) = (own, general.clone());
        let mut after = p.clone();
        after.step_text_size(-1);
        after.typewriter = !after.typewriter;
        own.split(&p, &after, &mut g);
        assert_eq!((own.font_size, g.font_size), (Some(19.), general.font_size));
        assert_eq!((own.typewriter, g.typewriter), (None, !general.typewriter));
    }

    /// Preferences shows a project's own settings as Page and Writing (dsky-xgvl): counted and put
    /// back one section at a time.
    #[test]
    fn a_project_page_counts_and_clears_by_section() {
        let mut own = PageOwn { font_size: Some(15.), alignment: Some(Alignment::Left), private_mode: Some(true), ..PageOwn::default() };
        assert_eq!((own.count(false), own.count(true)), (2, 1));
        own.clear(false);
        assert_eq!(own, PageOwn { private_mode: Some(true), ..PageOwn::default() });
        own.clear(true);
        assert!(own.is_empty());
        // WRITING names real fields.
        let writing = PageOwn { zen_writing: Some(true), typewriter: Some(true), private_mode: Some(true), smart_punctuation: Some(true), fix_capitals: Some(true), correct_typos: Some(true), spell_check: Some(SpellCheck::Off), ..PageOwn::default() };
        assert_eq!(writing.names(), PageOwn::WRITING);
    }
}
