# Tech notes: building it on gpui-kit

Companion to the product spec (the PRD, kept by the maintainers; requirement IDs such as `ALT-7` come from it). This is how the requirements map onto Rust and gpui-kit, and where the risks are. It is not a full design doc; each milestone refines it.

> Component names in §4 were checked against docs.rs/gpui-kit 0.8.0 and gpui-kit.com (2026-10-22). The GPUI internals in §3 and §6 (`PathBuilder`, `EntityInputHandler`, `request_animation_frame`, …) follow upstream Zed GPUI, which the app now runs as the crates.io `gpui` 0.3.0 through gpui-kit 1.0.

## 1. Stack

| Concern | Choice |
|---|---|
| UI | `gpui-kit = "=1.0.0"`, which re-exports GPUI (`gpui_kit::*`; its `gpui-pre` feature brings the crates.io `gpui` 0.3.0), `base` and `assets`. Its `component` feature (gpui-component) stays off: nothing uses it, and its `init` lists every font on the system (see "Cold start"). **Pin exact versions** in `Cargo.lock`; upgrade on purpose. |
| Text storage | `ropey` (rope, char-indexed). The page is too big for `String` splicing at 100k words. |
| Markdown | `pulldown-cmark` (block structure, inline spans, source offsets) |
| Serialization | `serde`, `serde_json` (JSON Lines meta) |
| Fuzzy anchoring | `diff-match-patch-rs` or a small in-house Bitap; `strsim` for context scores |
| Sound | `rodio`, with two tones synthesised at startup (sine + 2nd harmonic, exponential decay) |
| File watching | `notify` (FSEvents backend on macOS) |
| Paths and config | `directories` (`~/Library/Application Support/Dostoevsky`, `~/.config/dostoevsky`) |
| Tests | `proptest` (round trip, anchoring), `insta` (serializer snapshots), GPUI `TestAppContext` (actions and flows) |
| Packaging | `cargo-bundle` or a hand-made `.app` + `codesign` + `notarytool`; universal binary via `lipo` |

## 2. Workspace layout

```
crates/
  doc-model/      # pure Rust, no GPUI: tree of runs/groups/variants, edit rules, ghost, overflow, undo  ✅ built
  doc-format/     # parse/serialize FILE-FORMAT v1, re-anchoring  ✅ built
  english/        # word characters, word counting  ✅ built
  l10n/           # the UI's languages: tr!/trn!/trc!, locales/<lang>.json (§12)  ✅ built
  ai/             # v2: OpenAI-compatible client, prompts, anchoring, Keychain, OpenRouter PKCE (§11)  ✅ built
  export/         # the final text as Markdown, plain text, HTML, Word, ePub; styles; zip (§13)  ✅ built
  app/            # gpui-kit binary: windows, PageElement, sidebar, overflow, menus, prefs, sounds, effects
```

`doc-model` and `doc-format` take up most of the test effort and must build with no UI dependency (NFR-8).

### Core model (built: `crates/doc-model`)

The model is decided in ADR-001 and ADR-002 (cuts; the maintainers' decision records), and implemented and tested in `crates/doc-model`. In short:

```rust
Document { state: { page: Container, notes: Vec<Note> }, undo: Vec<State>, redo: Vec<State> }
Container = Vec<Node> + cached display length
Node      = Text(Arc<Run { text }>) | Group(Arc<Group { id, scope, active, variants }>)
          | Cut(Arc<Cut { id, content, shown, look, made, paragraph, batch }>)   // zero-width unless shown
Variant   = { id, by: Me | Ai | Import, content: Container }   // owns nested groups and cuts
Note      = a cut with no spot (no trace, or its place gone)
```

- **The visible page is derived:** walk the tree through each group's active variant. Cycling only changes `active`; nothing moves.
- **The editor uses display offsets:** `replace(range, text)` gives the same result as a splice on a plain string (property-tested). Edge and crossing rules: ADR-001 D4/D5.
- **Undo restores snapshots** of the structurally shared tree (`Arc::make_mut` clones only the edited path). Cycling is undoable, one combined step per run (D3).
- API for the view: `text()`, `text_range()`, `len()`, `visible_groups()`, `group_range(id)`, `ghost_ranges()` (shown cuts), `traces()`, `cuts()`, `group(id)`, `notes()`, `take_changes()` (ADR-001 D10), plus the edit commands. `set_presentation()` says how cuts show (ADR-002 C2). `snapshot()` / `from_snapshot()` is the bridge to `doc-format`. Measured on 96k words: about 0.1 ms per keystroke and 0.1 ms per cycle in release builds (`cargo run --release -p doc-model --example bench_large`).

## 3. The page: a custom GPUI element

gpui-kit offers `Textarea` (plain multi-line input) and `Editor` (a code editor with gutter, folding and `create_decorations_collection` / `RangeDecoration` fills). **Neither covers** hand-drawn underlines, the dot rows, margin rules, per-span hover cycling, ghost opacity, or our block styling. So:

**`PageView` (an `Entity`) + `PageElement` (`impl Element`)**, built on GPUI's text system, the same way Zed's editor does it:

| Step | GPUI pieces |
|---|---|
| Layout | For each visible block: `window.text_system().shape_text(...)` with `TextRun`s (font weight for headings; colour alpha `0.12` for ghost runs; dimmed markers), wrap width = column width → `WrappedLine`s, rewrapped by `wrap.rs` (closing marks stay with their word; with Hyphenation on, a word may be broken where `hyphen.rs` says, from the system dictionary for the text's language; off the Mac TeX's patterns through `hypher`, dsky-fbso.5). Justified (WIN-18), `wrap::justify` moves the glyphs of each row but the last so its spaces fill the column: paint, caret, hit-testing and every mark read x from the same layout, so they follow; the hyphen is a separately shaped `-` painted at the row's end, never text. Paragraph breaks (ED-13): `view::paragraph_gaps` marks the empty line of each `\n\n` after a block (in a run of empty lines, every other one); its `LineBox` is a gap (⅔ of a line between body paragraphs, 0 when Indented, a line around other blocks), skipped by selection rects, split in half by hit-testing and stepped over by ↑/↓, and `TextView::off_gap` keeps the caret out of it. An Indented paragraph's first row is `x_shift`ed by 1.5 em and `wrap::rewrap`/`justify` give it that much less width. Cache per block, keyed by `(block hash, width, font, indent, justified, language, the word being typed)`. Virtualise: only lay out blocks near the viewport. |
| Paint text | `line.paint(origin, line_height, window, cx)` |
| Zen writing | Writing mode only (`TextView::zen_target`, placed by `compute_layout` as a `ZenLit`). What stays bright: the caret's block (Paragraph), its sentence from `prose::sentences` (Sentence), or its wrapped row (Line); a selection lights every block it touches. The rest is `ZEN_DIM` (Distance fade Off), or fades by wrapped rows outward from what stays bright, whatever it is: the next row (or the rest of a bright row) is step one, then a step every four rows, eased between (Near 55/42/30 %, Whole page 42/24/12/6/3 %). Rows are numbered so a caret on an empty paragraph sits one row from each neighbour. Line focus and Distance fade need every line's rows first, so a first pass lays the lines out undimmed (cached). Each line gets (byte, alpha) pieces cut into its `TextRun`s like ghosts; the 200 ms fade lerps them when the light moves (a sentence or paragraph growing as it's typed doesn't). Ghosts, markers, spelling marks and Private mode's mask multiply by it. Defaults (Paragraph, Off) lay out exactly as before. |
| Private mode | Writing mode only (`TextView::private_mask`: the look, and the chars left readable: the run of non-spaces the caret touches, or its sentence from `prose::sentences`). Each `ShapedLine` keeps its runs' colours; `Layout::mask_shapes` walks the glyphs and puts a dot in each advance, a bar over each word (split where the colour changes), or the glyph's ink box (`TextSystem::typographic_bounds`, cached) under a GPU-blurred drop shadow for Blurred ink. `TextView::private_shown` adds the selection while the page has focus (merged with the live chars into disjoint ranges, so nothing is painted twice); those are painted as text, clipped to their rects. Nothing is reshaped, so wrapping, the caret and hit-testing don't change; spelling marks, REVIEW marks and the empty page's prompt aren't drawn. |
| Selection and caret | `window.paint_quad(fill(bounds, color))`; caret blink handled by the view's own timer |
| **Wavy underline** | `PathBuilder::stroke(px(1.15))`, built from a quadratic curve every 8 px with a jitter seeded by `GroupId` (deterministic: no shimmer on redraw), then `window.paint_path(path, pen)` |
| Dots | `paint_quad` with `corner_radii = r` (filled) or a stroked circle path (ring); original ring r=1.75, others r=1.45 |
| Paragraph rule | Vertical wavy path at `column_left − 22 px`, colour `para-bar` at 0.75 |
| Paragraph preview wash | `paint_quad` behind the block, `para-hl`, with a 220 ms fade |
| Hover hit-testing | Keep `Vec<(GroupId, Bounds)>` from layout; `on_mouse_move` sets `hovered_group` and calls `cx.notify()` |
| Text input | `impl EntityInputHandler for PageView` + `window.handle_input(&focus, ElementInputHandler::new(bounds, view), cx)` in paint. This gives IME marked text, dictation, emoji and accent popovers. (Follow GPUI's `input` example and gpui-component's `Input` source.) |
| Hover chip | A separate absolutely-positioned `div` overlay (`deferred(anchored()...)`) rather than painted text, so it uses theme components |

A task's brackets (`- [ ] `, `- [x] `, and the same after `*`, `+` or a number, including a line that ends on the bracket) are never drawn. Layout skips `[ ] ` or `[x] ` so a bullet task's words share a note's edge; its dash is invisible and the mark (• open, × done) sits where it was. An ordered task keeps its number and leaves two spaces after it, and the mark sits in the first of them (`1. • words`). The caret and a click land on the words; ← from there goes to the previous line; a selection that crosses the line includes the marker, and ⌫ at the words drops the brackets and leaves the note. The mark is drawn in Private mode too. A journal counts open tasks from the clean text, cuts left out, on each day and in the foot; the total opens Find on those tasks, nearest day first, and a result shows the mark rather than the brackets.

**M0 spike (do first):** a minimal `PageElement` that edits one paragraph with IME, selection, a wavy underline and ↑/↓ cycling. This settles R1 before anything else is built on it.

## 4. Chrome: gpui-kit components

| UI (PRD) | gpui-kit (`gpui_kit::component::…`) |
|---|---|
| Window and title bar (WIN-1) | `TitleBar` / `TitlebarOptions { appears_transparent: true, traffic_light_position }`. Off the Mac (`title_bar.rs`, dsky-fbso.10) the header ends with the window's buttons: on Windows they carry `WindowControlArea::{Min, Max, Close}` and the header `Drag`, so Windows hit-tests them (snap layouts, drag, double-click) and the app never moves the window; on Linux they are drawn only with client-side decorations (`window.window_decorations()`), with resize strips along the edges. `HeaderEdges` gives the header's two ends to every layout sum. A first window is fitted to the display's work area. |
| Menus off the Mac (dsky-fbso.9) | GPUI draws no menu bar from `set_menus` there, so `menu_bar.rs` draws `actions::menus` (the Mac's definitions, five menus: no app or Window menu, Settings and Exit end File, About ends Help) at the header's left, folding into ≡ when the title would lose its room. The UI font is monospaced, so every menu's box is a sum of characters, known before it's drawn. An item is greyed when its `MenuItem` says so or no element on the path to the focus before the menu opened handles it and it isn't one of `main::register_actions`' app-wide actions. Keys: Alt or F10 alone (a bare-modifier binding, `"alt"`) puts the keys on the bar, Alt+letter opens a menu by its access key (a letter no Alt binding uses), arrows, Enter and Esc in the `MenuBar` context. |
| Root, dialogs, toasts | `Root` (required for overlays), `Dialog` / `AlertDialog` via `window.open_dialog(cx, …)`, `Notification` |
| Alternatives sidebar (ALT-13) | Custom `div` styled with theme tokens, slide-in via GPUI `Animation`; the add field is the kit's `Input`; lists are plain divs (gpui-kit's `Sidebar` looks navigation-oriented; check before reusing it) |
| The Cuts panel (CUT-9; once the Drawer) | Custom panel + a second, simpler `PageElement` instance (no alternatives) for drag-out; or `Textarea` for v1 if drag-out can be layered on top |
| Context menu (CTX-1) | `Menu` (context-menu mode) with `Kbd` shortcut labels via `Kbd::binding_for_action_in` |
| Source view (FILE-7) | `Sheet` or `Dialog` with `Tabs`; content is a read-only `Editor` (code-editor mode suits a source view) |
| Shortcuts sheet (KB-1) | `Dialog` + `Kbd`, generated from the live keymap |
| Preferences (PREF-1) | `Settings` page + `Tabs`; `Toggle`, `Radio` (there's **no segmented control**, so use `Radio` styled as a button row or a small custom component). Check the kit for a slider component; otherwise build a small custom one. |
| Theme (§9) | A custom `Theme` / `ThemeColor` loaded at startup from our tokens; register the bundled fonts (IBM Plex Mono, JetBrains Mono, iA Writer Quattro, Literata; the hands Shantell Sans, Caveat, Bad Script) as app assets. Shantell Sans ships as one static instance (wght 500, INFM 70: GPUI picks weights, not other axes); Bad Script is upstream's thickened by 10 units of its 1000-unit em (`scripts/embolden_font.py`, advances kept so the joins meet; `bad-script-weight`), as its hairlines broke up at 19px; Literata ships as four static instances (wght 400 / 700, roman and italic, opsz pinned at 14) subset to Latin, Greek and Cyrillic with hinting dropped, about 875 KB (`serif-font`). Column width counts an average letter of a prose sample (`view.rs` `average_letter`), not an “m”, so a proportional face also gets the characters per line the row promises; a mono's letter is its “m” exactly; `theme::hand()` / `theme::hand_px()` give the chosen hand and its size against Caveat's |
| Native menus (WIN-11) | `cx.set_menus(vec![Menu { … MenuItem::action("Ghost It", GhostToggle) … }])`, **after** `cx.bind_keys` so shortcuts show |
| Open/Save panels (FILE-1) | `cx.prompt_for_paths(PathPromptOptions{…})`, `cx.prompt_for_new_path(dir, suggested_name)` |

## 5. Actions and keymap

```rust
actions!(page, [CycleNext, CyclePrev, CycleAtCaretNext, CycleAtCaretPrev, BackToOriginal,
                NextGroup, PrevGroup, AlternativesForSelection, SettleOnThis, ToggleLayer, WritingMode, EditingMode,
                GhostToggle, StashToOverflow, ToggleOverflow, InsertOverflowNote,
                ViewSource, CopyFinalMarkdown, ShowShortcuts]);

cx.bind_keys([
    KeyBinding::new("cmd-shift-a", AlternativesForSelection, Some("Page")),
    KeyBinding::new("cmd-/",       GhostToggle,              Some("Page")),
    KeyBinding::new("cmd-shift-x", StashToOverflow,          Some("Page")),
    KeyBinding::new("alt-cmd-down",CycleAtCaretNext,         Some("Page")),
    KeyBinding::new("down",        CycleNext,                Some("Page && hovering_group")),
    // …
]);
```

- The bare ↑/↓ binding is conditional: `PageView` adds the `hovering_group` identifier to its `KeyContext` only while the pointer is over a group **and** the layer is on (PRD ALT-7). Otherwise the arrows fall through to caret movement.
- **Off the Mac** (dsky-fbso.8) the bindings are the Mac's, each keystroke through `actions::off_mac`, context-free: ⌘ → Ctrl; ⌥⌘ → Alt (alternatives, marks, comments; Alt+C/W in find, as VS Code); ⌃⌘ → Alt+Shift (sentences, grow/shrink, Zen, typewriter); ⌥ on arrows and erase keys → Ctrl (words, paragraphs); ⌘ on arrows → Home/End, Ctrl+Home/End; ⌘⌫ → Ctrl+Shift+Backspace. Each system's own: Print Ctrl+P (so the project list is Ctrl+Shift+P), Replace Ctrl+H, View Source Ctrl+U, Full Screen F11, Delete trashes a project's file. Gone: the Emacs ⌃ keys (they'd shadow Ctrl shortcuts), Hide, Minimize, the character palette, and select-by-sentence (Ctrl+Alt+Shift+arrows move GNOME windows between workspaces; the action stays in the menu). Labels read "Ctrl+Shift+A". UI tests type Mac keys; `Ui::keys` translates them and `ui_tests::key_label("⇧⌘A")` gives the label to expect, so one test checks both. A key named in a sentence goes through `os_text::key` as the argument of its `tr!` (`undo = os_text::key("⌘Z")`), as do the footer chips and menus' key slots, so no translated string holds a glyph: off the Mac "⌘Z" reads "Ctrl+Z", "⇥" reads "Tab".
- **Keyboard layouts on the Mac** (dsky-n4o): the default bindings load through GPUI's Mac keyboard mapper (`keymap::layout_mapper`, `use_key_equivalents`), which moves a shortcut whose key the layout types only with ⌥ to where macOS's own menus move it: on a German keyboard ⌘[ / ⌘] / ⌘/ are ⌘Ö / ⌘Ä / ⌘ß, ⌘= is ⌘*. The tables are Apple's, per layout, in `vendor/gpui_platform_macos/src/keyboard.rs`; a layout not listed (US, ABC, Russian, which types shortcuts in its Latin layer) moves nothing. Menus and the shortcuts sheet show the moved keys, since both read the live bindings. Switching layouts rebinds and redraws the menus. keymap.json's bindings mean the keys as written. `keymap::tests` reads every table and checks that no two defaults land on one key.
- User overrides: load `~/.config/dostoevsky/keymap.json` with `KeyBinding::load` (fallible) and report bad entries in a toast instead of panicking.
- Text size: ⌘= / ⌘− / ⌘0 (`TextBigger` / `TextSmaller` / `TextDefaultSize`) step the four sizes Preferences → Page offers, so the keys and the chips move one `prefs.font_size`. macOS reports ⌘⇧= as the key "+" with no shift, so TextBigger binds both `cmd-+` and `cmd-=`: the native menu bar shows a binding's *first* match (⌘+, as Pages and Safari draw Bigger) while the shortcuts sheet's lookup takes the *last* (⌘=) — each by design of those surfaces.
- Note for later ports: some Linux desktops intercept Ctrl+Alt+↑/↓.

## 6. Effects and sound

- **Explosion (ALT-16):** a full-window overlay `canvas()` element. Particles are stepped in `window.request_animation_frame()` until none are left (about 600 ms). A seeded RNG keeps it repeatable for screenshot tests. Reduce Motion (`NSWorkspace.accessibilityDisplayShouldReduceMotion`) → a 150 ms fade instead.
- **Cut Without a Trace's flight (CUT-5):** an overlay `div` with the text, animated with `with_animation` from the selection bounds to the Cuts panel.
- **Tones (ALT-9):** pre-render two `SamplesBuffer`s (880 Hz / 160 ms and 523 Hz / 320 ms, 6 ms attack, exponential decay, volume from prefs) and play them on a long-lived `OutputStream` so there's no startup latency on the first keypress. The stream opens on a thread of its own (see "Cold start"), because `cpal::Stream` can't change threads; a tone asked for before it has opened is skipped.

## 7. Files, autosave, watching

- `DocumentStore` per window: path, last saved hash, dirty flag, autosave debounce (2 s idle) on a GPUI background task (`cx.background_spawn`), with serialization done off the main thread on a snapshot (`Rope` clones are O(1)).
- Atomic write, and a backup ring of 20 in `Backups/<path-hash>/<timestamp>.md`.
- `notify` watcher → on change, compare hashes (ignoring our own writes) → reload or prompt (FILE-5) → `doc_format::parse` re-anchors every record (FILE-FORMAT §5); detached groups come back in `LoadedDoc::kept.detached`. Save with `doc_format::serialize` + `write_atomic` (about 14 ms to serialize and 10 ms to parse 96k words: `cargo run --release -p doc-format --example bench_format`).
- **No save over words nobody has seen.** fseventsd can take tens of seconds to start a watcher, so a save never trusts the watcher alone: `Workspace::may_write_over_file` (in `save_to_current` and `save_on_leave`) reads the file first and, if it isn't the `disk_text` we last read or wrote, asks the FILE-5 question instead of writing. While that question is open (`Workspace::disk_prompt`) nothing is written over the file, so autosave can't put the page over theirs and make *Load Theirs* show words that are no longer on disk. Save As clears `disk_text`: the save panel already asked about replacing what's there.
- Crash recovery: journal unsaved buffers every 5 s to `Recovery/`, offer to restore on launch.
- **Import and Export Settings** (`settings_io.rs`, dsky-gd55, mockup settings-import): the .dmg keeps
  its settings in `~/Library/Application Support/Dostoevsky`, the App Store build in its container,
  and macOS moves the folder in only when the container is first made, so anyone who ran a
  TestFlight build first keeps that old state. Preferences → General has *Import Settings…* and
  *Export Settings…* beside Reset, in every build. Import takes a settings folder or a
  `.dostoevsky-settings` file (a zip of the same paths) through `platform::ask_for_item`, opening
  on the other Mac build's folder (choosing it is the sandbox's permission, so no entitlement),
  else Documents. `Plan::read` checks it all first (a broken `prefs.json` or nothing usable:
  *Couldn’t import these settings*); a native alert names what comes; then the old Preferences go
  to `prefs-before-reset.json`, themes merge (the same file name replaced), the keymap and steers
  replace these, learned words are learned and the Recent list gains theirs. This build's
  `welcome_shown`, `last_seen_version` and AI connections stay (keys are per build). Copy, never
  move: the other folder is untouched. The App Store build's 1.3.1 note points to it (`[appstore]`
  lines in `assets/whats-new`).

## 8. Testing strategy

| Layer | Tests |
|---|---|
| `doc-model` | Unit tests for every edit type versus group and ghost ranges; proptest random edit sequences → invariants hold (ranges valid, `variants[active] == text[range]`, no partial overlaps) |
| `doc-format` | Round-trip proptests; exact-output tests of the example records (instead of insta); anchoring corpus (body edited by scripted outside changes → expected placed/detached); escaping fuzz (`-->`, backslashes) |
| `english` | Table tests for word counting |
| `app` | Headless behaviour tests in `crates/app/src/ui_tests/` (see below); the PRD §7 flows run against the real app with `scripts/run_flows.sh` (a scripted window stays in the background and lets the real pointer pass through, so using the Mac meanwhile can't disturb it); its screenshots are compared with approved renders of the app (`scripts/flows/baselines/<macOS>-<width>px/`, `imgdiff` with a per-pixel tolerance and a maximum share of differing pixels; `UPDATE_BASELINES=1` re-approves). The look itself is checked by eye against the mockups (a maintainers' script, beside them) |
| Perf | `scripts/perf_check.sh` fails when an NFR-1 budget is exceeded. Keystroke and cycle to paint (p99 at 20k words) and opening 100k words run as release UI tests (`ui_tests/perf.rs`, no GPU raster). Cold start launches the release app and measures exec to first frame (median of 3, after one discarded launch). `PERF_SLACK` multiplies every budget for slower machines. On an M1 Pro in Nov 2026, under load: about 5.2 ms, 1.9 ms, 29 ms and 310 ms. The model and format examples (`bench_large`, `bench_format`) remain for profiling. |

### Headless app tests (`crates/app/src/ui_tests/`)

`ui_tests::Ui` opens a real `Workspace` in a GPUI `TestApp` window (1180×860) and drives it like a user: `keys("cmd-shift-a")`, `type_text`, `action(..)`, `select_text`, `hover_group(id)`. It asserts on the model and view: `text()`, `variants(id)`, `active(id)`, `hovered_group()`, `selection()`, `sidebar_open()`. They run in `cargo test` with no window on screen, about 0.1 s per test.

- **Text shaping is real.** The test platform's no-op text system is replaced by `gpui_apple::AppleTextSystem` (a macOS dev-dependency), so layout, hit-testing and key contexts match the app. `current_platform()` can't be used: `MacPlatform` must be created on the main thread, and tests run on worker threads.
- **Pointer moves aim at groups, not pixels.** `hover_group` asks the page's last layout where the group's middle char is (`Layout::point_for`). Each step redraws, so `hovering_group` and other key contexts are current.
- **Under `cfg(test)`, `files::support_dir()` is a per-process temp folder and `keymap::path()` is `None`**, so tests never read or write the user's Application Support folder or keymap and always use the default bindings. No `Sounds` global is set, so playing a tone does nothing.
- **Test-only hooks** (`#[cfg(test)]`) for what a user hears or sees but a model can't show: `sound::PLAYED` records the tones (`take_tones`), and there are accessors for the status toast, running bursts and their mode, sidebar row bounds (`click_variant`) and running a context-menu item by label. Under `cfg(test)`, `platform::reduce_motion()` is false, so tests set the motion with `Prefs::effects`. The hover label is computed in `TextView::hover_chip`, which paint also uses.
- **Traceability.** A test cites the requirements it covers in its `///` comment (`/// ALT-7: …`) or name (`fn alt_7_…`). The maintainers' coverage script lists it per PRD area, and fails if any P0 has no test. Requirements that can only be checked visually are listed in the script's exemptions.
- **Bugs found by these tests** keep their test, marked `#[ignore = "dsky-…: …"]`. `cargo test -p dostoevsky ui_tests -- --ignored` shows which are still open. Remove the `ignore` when the bug is fixed.
- **Layout rules, not pixels** (`ui_tests/layout.rs`): the header is one line at every window size, its centre stays put while the counter changes, the page doesn't move when a panel opens in a wide window and is never covered in a narrow one, and the dots sit with their group (`view::dots_start`, which paint also uses). These hold through a restyle; only a deliberate layout change should touch them.
- **When the look changes on purpose**, run `scripts/run_flows.sh`, check that the `*.diff.png` show only the intended change, then `UPDATE_BASELINES=1 scripts/run_flows.sh` (it refuses when a flow failed) and commit the new baselines with the change. A change that isn't meant to be visible (a refactor, a model change, a GPUI upgrade) should leave every flow screenshot identical; a diff there is a bug.
- **Timers use the test clock.** Autosave and the journal don't run unless a test advances it. Animations (explosion, wash, fades) still use `Instant`.

### Find (`find.rs`, ED-6, PROJ-12)

- **The matching is pure.** `Searchable::of(doc)` takes what can be searched out of a `Document` on the UI thread: the page text, its ghost ranges, the hidden versions of groups on the page (with where the group starts), and the scraps. `find::spots` turns it into `Spot`s in reading order (page matches with each hidden version at its group, then scraps). The same function runs live on the page and in the background over every file (`search_jobs`), so a file's `n`th match means the same thing in the list and after opening it.
- **One card, one place at a time.** `FindBar::spots` are the matches of `place`: the file on the page or, in the whole-book scope, the project's drawer (a place of its own between the chapters and the notes). `files` and `order` come from the background search; `counts()` puts the live count in for the current place. `Workspace::find_move` steps within the place and `find_cross` goes on to the next place with matches (`switch_to`, so leaving a file saves it).
- **Going to a match keeps the keyboard where it was** (`show_matches` restores the focus). A hidden version opens its group with `Sidebar::found` set; a scrap opens the drawer with `Drawer::found`; a ghost sets `TextView::raised_ghost`. `sidebar_by_find` / `drawer_by_find` remember what find opened, and `put_back_what_find_opened` closes it.
- **All in the whole book** (dsky-55uo.1, `Workspace::replace_in_book`): `find::replaceable` is the page's text as shown (no ghost, hidden version or cut), counted per file by the background search (`FileHits::replaceable`) and live on the page, so the button says *All {n} in {files}* and waits (*All…*) while a search runs. Each file with matches is parked if it isn't (`load_chapter`), replaced back to front in one step, and written at once (`save_parked_paths`, the page through `save_to_current`); a parked file whose disk text moved since it was read is skipped and counted. Every part is linked with one link id in `CrossLinks` (`Cross { uids, replace: true }`), the page's an empty `Document::mark_step` when it had no match, so ⌘Z on the page reaches `linked_history`, which undoes every part only when each one is its file's next step, then saves them all again.
- **Edits re-search the page only** (`research`); a query or toggle change searches the project again (`refind(…, true)`), and a newer run makes an older answer stale (`FindBar::run`).

### Projects (`project.rs`, `project_ui.rs`)

- **The type is chosen, then saved** (PROJ-14). `project::open` reads `.dostoevsky` (a few `key = "value"` lines: `kind`, `notes`, and `title`, `author`, `date`, `language`, `theme`, `editing_theme`, `appearance` and the page lines below, which leave the tree alone), or for a plain folder the `kind`/`notes` in its `ProjectMemory`; with neither, `scan_as(root, None)` guesses from the names (`detect`, `guess_notes`) and `Tree::chosen` is false, which makes the window ask once. `apply_settings` is the one way a choice lands: it writes the file (books, journals, or any folder that already has one) and rescans with the new `Settings`. `rescan` keeps a choice that lives only in memory by reusing `tree.settings()`. Choosing never renames; only Move to Notes, Add to the Book and the first-open “move them” do, through `apply_renames`, so they're undoable and backups follow.
- **A journal's new day starts with its date** (PROJ-6). `date` in `.dostoevsky` (`long`, the default when absent; `short`, `iso`, `none`) is read when a page is installed (`quiet_journal_page`, `project::date_heading`): a dated file that doesn't exist yet gets `# <Day::heading>\n\n` immediately, as an undo step of its own, with the caret after it. Typing is the next undo step, so ⌘Z takes the typing first and the date next; normal save and autosave write the new file. The forms are whole-phrase catalog keys, one per month. A day's list row skips a first line that is its own date in any form (`Day::is_heading`). Settings left `date: None` keep what the file says, like title and author.
- **Three kinds of file in a tree:** `main` (chapters or days), `notes` (everything under `notes_dir`) and `loose` (the rest, listed as *not in the book*). `all()` covers the three, so find, word counts and `entry()` see every file; `in_order()` is `main` only, which is what the whole-book text and ⌘[ ⌘] read. A plain folder is only a tree: `scan_as` drops its `notes`, and turning it into a book or journal guesses one again (`notes_guess`), every file is `main`, and each of its folders gets a "+ new file" line; a drop moves a file between its folders and never renumbers. A book's or journal's notes are a second tree with a line in each folder (and one while folded). Dragging across is Move to Notes / Add to the Book: `Workspace::planned_drop` is the one place that says what a drop does, and `set_drop` draws a drop line only where it would change something.
- **The panel is the Drawer, its pieces are scraps, ⌘⇧X is Put in the Drawer (UI words, 2026-11-09).** Code (`overflow.rs`, `StashToOverflow`, `ToggleOverflow`, element ids `overflow*`), FILE-FORMAT (`dostoevsky:overflow`) and `doc.notes()` keep the old names, so users' keymaps and files keep working; “note” on screen means a file in the notes folder.
- **A project's cuts live in `cuts.md`** (`drawer.rs`, PRD CUT-14, ADR-002). `ProjectWindow::drawer` holds a `DocModel` of the cuts of no file (typed scraps from before, cuts of files gone) and `external`, every chapter's cuts as the file keeps them (`doc_format::ExternalCut`). A chapter loads with its own planted back (`format::load_chapter`, `Workspace::load_chapter`; the page opened before its project is re-read in `adopt_page_as_chapter`), and names its file (`Document::set_cut_source`), so in memory a chapter's document holds all its cuts and cutting, putting back or deleting is one step in one document. Writing a chapter (`save_to_current`, `save_on_leave`, `save_parked`) goes through `format::serialize_for_disk`: its cuts go to `cuts.md` first (`store_chapter_cuts`), and the chapter is written only if that worked, so no moment on disk is without them. Journals, backups and the source view keep the whole document (`format::serialize`). An older `drawer.md` is read until the first write, then removed if nothing changed it since (both are read as one if both exist). Renames move a chapter's cuts in `external` and its `cut_source`. Moving one of the cuts of no file onto the page makes one undo step in each document, linked (`Document::link_last_step`); each step carries a `seq` from a process-wide clock (`StepTag`), so `model::joint_history` undoes the later of the two documents' next steps, or both halves of a linked one together. A move between two chapters is linked the same way (`cuts::CrossLinks`). The cuts file saves with the page, has its own recovery journal, counts as an unsaved "other file" when closing with autosave off, and is re-read on outside changes when it has none of its own.
- **The Cuts panel** (`cuts_panel.rs`, `overflow.rs`, `list_panel.rs`; PRD CUT-9, CUT-10). `panel_sections` lists *this page* (the page's document, then the cuts of no file that came from it) or *the whole book* (this file first, then every file in book order: a parked chapter's document, or its `external` cuts if it isn't loaded, then the cuts of no file left over). A `CutRef` says which document holds a cut; using one in a chapter on disk parks that chapter first (`materialize`). The editor is a `TextView` in `Mode::Cut(id)` on the document holding the cut (`Document::replace_in_cut`); cuts of other chapters are edited on their own page. The header counts without building the list (`cuts_count_for_tab`). `list_panel.rs` (scope switch, group header, fold row) is meant for the comments list too.
- **Traces on the page** (`view.rs`, `cuts.rs`; PRD CUT-6…8). *Show cuts as* is `Prefs::cut_look`; `DocModel::present` reads it through a per-thread mirror (`prefs::cut_look`, set by `prefs::publish`), and a change re-presents every window's documents (`represent_cuts`), outside the undo history. The view keeps the marks (`TextView::marks`: points, in editing only) and paints them from `mark_rect`: a 1.5 px accent hairline in the gap, or a short rule in the left margin for whole paragraphs. Hovering one emits `ViewEvent::MarkHover`, and the window shows a peek (`render_peek`) that stays while the pointer is on it; a click on a mark, or a right-click on faded text, opens the trace's menu (`ContextMenu::trace`, `trace_op`). With the caret strictly inside a faded cut, `cut_being_edited` draws it at 60% over a faint wash; typing there edits the cut (ADR-002 C3).
- **`project.rs` has no UI.** It reads a folder into a `Tree` from file names and the saved choice, and plans renames. Everything that can hurt a user's files is here and unit-tested against real folders. `apply` renames all or nothing: every file passes through a private dot name first, so chains (`02 → 03`, `03 → 04`) are safe, and a failure puts everything back.
- **One `Entity<DocModel>` for the window's life.** Changing files swaps the *contents* of the entity (`std::mem::swap`), so the page, find bar, sidebar and drawer keep their subscriptions. The outgoing `DocModel` is parked in `ProjectWindow::parked`, undo history and all, and `TextView::document_swapped` drops everything the view cached. Don't add per-file state to `TextView` or `Workspace` without saving it in `Parked`.
- **Recovery journals are per file in effect.** A file parked with unsaved edits (autosave off) takes the window's journal with it, and the window gets a new one. `pending_recoveries` already handles several journals from one process.
- **Backups are keyed by a hash of the path**, so every rename goes through `files_renamed` → `files::file_moved`, which carries them along.
- **The list only builds rows near the view** (`OVERSCAN`). Rows have fixed heights (`ROW_H`, `HEAD_H`) so spacers stand in for the rest and `scroll_list_to_page` can compute a row's position. Building every row cost 60 ms a keystroke beside 1,200 entries; now it's about 4 ms. If a row's height changes, change the constant. What the list adds up (words, open tasks, which files count) is kept in `ProjectWindow::sums` between frames and dropped by `forget_sums` wherever `tree` or `facts` change (debug builds check it against a fresh count), and `dates::format_in` remembers what it wrote: labelling and adding up every day on each keystroke was most of a frame in a five-year journal. `nfr_1_a_journal_kept_for_years` (`JOURNAL_YEARS`, default 2) times a journal written every day: at ten years a keystroke is about 5 ms.
- **Listing is synchronous, reading is not.** `project::scan` only lists names and dates, and stays quick enough for the main thread. Word counts and first lines come from `count_words` in the background, keyed by modified time. Find across files runs in the background too, and a newer search makes an older answer stale and stops it (`FindBar::newest`). The results list is a `uniform_list` of fixed-height rows (`LIST_ROW_H`), built only in view, and the per-file counts are a hash lookup: a common word in a five-year journal is 1,600 files and thousands of rows, and one search there went from 1.7 s to about 0.1 s.
- **Two watchers.** `external.rs` follows the open file and reloads it; `watch_project` follows the tree and refreshes the list. A parked file isn't watched, so `install` checks the disk when it comes back.

### Panels (`panels.rs`)

- **Tabs live on a side, the writer picks which.** Project, Alternatives, Review, Cuts and Comments are `PanelTab`s; `Prefs::panel_tabs` (`TabLayout`) says which side each is on and in what header order, one layout for every window. A tab's label drags (`TabDrag`) to either header, at the slot under the pointer, or over a closed side, which opens with it; its menu has *Move to Left / Right Panel* and *Reset Panel Layout* (also in View). While a label is carried every place it can go is lit (`render_tab_targets`), from the drag's first move.
- **Each tab keeps its own open state**: Project `panel_open()`, Alternatives `sidebar`, Review `lab.open`, Cuts `drawer` (`cuts_open`), Comments `comments_open`. A side shows its open tab (`shown_tab`); opening a tab closes the others of its side (`make_room_for`), except the Project tab, which stays under it, and Cuts, which stay under Comments when the two share a side, so carried text still lands in them. Panels are drawn by their tab (`render_side`) in a side's `frame`; the side has the width and resize handle (`sidebar_width` left, `overflow_width` right). The panel foot goes with the Project tab.
- **Buttons and keys.** The toolbar's buttons are a side's (`toggle_side`: closes it, or opens the tab it showed last; writing keeps to tabs that don't need editing). ⌘P is the Project tab's side (in a project, the Project tab), ⌃⌘C the Cuts' side. Each mode remembers the tabs it showed (`Panels::open`; older prefs' `left` / `cuts` still read).

### Cold start

Where launch to first frame goes on an M1 Pro, with `DOSTOEVSKY_PERF` timestamps between the steps of `main` (Nov 2026, load average 10 to 20, median of 10 launches):

| Step | ms | Who |
|---|---|---|
| exec to `main` | 8 | dyld |
| `application()` | 70 | AppKit soft-loads ViewBridge; the keyboard layout (upstream) |
| Menu bar | 12 | `setMainMenu` loads WritingToolsUI |
| `NSWindow` created | 45 | AppKit and Metal load |
| Metal renderer | 5 | The shaders do compile from source (`runtime_shaders`), but the system's cache answers in about 1 ms, so a prebuilt metallib would gain nothing |
| Shown | 85 | The open animation's display link reads every display mode from WindowServer (`dsky-4r2`) |
| First draw, then the next frame | 20 | |

Launch must not pay for what the first frame doesn't need. Opening CoreAudio took 85 ms and now happens on its own thread. `Spelling::init_after_launch` starts `NSSpellChecker` 100 ms after the window opens; a timer rather than `on_next_frame`, because GPUI runs those callbacks before it presents the frame they follow. gpui-component's `init` spent 50 ms listing every font on the system, so that feature stays off.

Measure with alternating launches of the two builds (load moves every number here by tens of ms). `/usr/bin/sample` started from `main` gives a call tree of the whole launch, but its debugger notifications inflate each `dlopen` many times over, so use it to see what happens and timestamps to see what it costs.

## 9. Suggested first issues (M0)

1. Workspace + gpui-kit hello window with transparent title bar, theme tokens and bundled fonts.
2. ~~`doc-model`~~ done (ADR-001), including the change-event API for the view (ADR-001 D10).
3. **Spike:** `PageElement` with IME, selection, wavy underline and hover ↑/↓ cycling for one paragraph.
4. ~~`doc-format`: plain Markdown open and save, byte-identical round trip.~~ Done, with the whole of FILE-FORMAT v1.
5. Native menus + keymap wiring + an empty shortcuts sheet.

## 10. As built (v1, 2026-10-22)

Where the implementation differs from the plan above, and why:

| Plan | As built |
|---|---|
| gpui-kit components for the chrome (§4) | The chrome is drawn from GPUI elements with `Root` from `gpui-base`, so the `component` feature is off. |
| `ropey` for page text | The view keeps the page as a `String` plus a per-line index (`app/src/text.rs`). The model already splices structurally; at 20k words a keystroke costs ~0.5 ms (replace + re-index, memoized line styles) and layout ~0.3–1.3 ms, so a rope wasn't needed. |
| Virtualise layout | Every line is shaped once and cached by (text, runs, width, font); only visible lines are painted. First layout of 20k words ≈ 25 ms. |
| Hide heading `# ` | The marker is laid out transparent and the line shifted left by its width, so offsets never change. |
| gpui-kit `Dialog`/`Sheet`/`Menu` | Sheets, menus and the sidebar are plain divs with the theme tokens, to match the mockups exactly. Native `window.prompt` is used for confirmations. |
| `TestAppContext` flow tests | `--features shots` runs JSON-lines scripts against the real app and renders windows offscreen (`Window::render_to_image`); `scripts/run_flows.sh` runs the PRD §7 flows and checks the saved files. Scripts name places by text or group (`{"hover": {"group": 0}}`, `{"select": "friction"}`), never by pixels, and check state along the way with `{"expect": …}`; a failed expectation exits 1 and fails the run (`src/shots.rs` lists the steps). `scripts/e2e_bundle.sh` drives the bundled app the same way (`bundle.sh` with `FEATURES=shots` and its own `BUNDLE_ID`) launched by `open` as Finder would, with the steps inline in `DOSTOEVSKY_SCRIPT=hex:…`, `{"say": …}` markers for the shell and `{"wait_for": …}` instead of sleeps. |
| Separate Overflow `PageElement` | One `TextView` serves the page, a note being edited and single-line fields (`Mode::{Page, Note, Field}`). |
| Rust toolchain | Pinned to 1.100.1 (`rust-toolchain.toml`), the workspace's MSRV: gpui 0.3.0 uses `std::hint::cold_path` (stable in 1.95), and its `std::mem::DropGuard`, unstable on 1.100, is a local copy in `vendor/gpui` (PATCHES.md). |

## 11. AI (v2, epic dsky-vvw)

- **One wire format.** `crates/ai::client` speaks OpenAI Chat Completions to every service (OpenRouter, OpenAI, Google Gemini, Mistral, Groq, Ollama, LM Studio, a custom address), streamed over SSE with ureq + rustls. A preset is a `ServiceKind`: its address, whether it takes a key (and the page where one is made), and its picks (`service::picks`): a Quick, a quickest and a Deep model, each as exact ids such as `gemini-flash-latest`, then patterns like `gemini-#-flash*!lite` (`#` a version, `*` anything, `!` a word left out) that take the newest listed match. The same picks fill empty Quick and Deep slots and are the model menu's suggested rows, with “All … models” (newest first, readable names from `service::pretty_id`) opening one service's whole list; a model in use that isn't suggested stays listed. A service with no picks, or a list none match, falls back to its smallest and largest model by the size in its name. It blocks; the app runs each request on its own thread (`assist::off_thread`) and reads results through a smol channel, so no async runtime starts and launch pays nothing. A server that refuses `response_format` is asked again without it. OpenRouter also gets `reasoning: {effort: "low", exclude: true}` and 2,000 more `max_tokens`: left alone, reasoning models (GLM-5.3, say) can spend the whole budget thinking and end on `length` with no answer, which shows as its own error, not a refusal. Gemini and Groq get `reasoning_effort: "low"` and the same room for the same reason (Gemini 3 Pro and gpt-oss can't stop thinking); a model that refuses the knob (Kimi K2 on Groq) is asked again without it, and a refused schema (Gemini calls it `response_schema`) the same way.
- **Anchoring.** `segment::sentences` numbers the text as the prompt shows it; replies are `{sentence, quote, …}`; `anchor::near_sentence` finds the quote (exact, then ignoring case, curly quotes and spaces; the sentence named or its neighbours). Unanchored items are dropped. Marks and cuts follow their quotes through later edits (`lab::refind`).
- **Ideas** are plain lines, not JSON, so each shows as its newline arrives; `ideas::clean` drops numbering, quotes, preambles and repeats. `Document::add_idea` coalesces a batch into one undo step (`UndoKey::Ideas`). For a word or phrase one line may be `∅` (`ideas::NONE`, `ideas::is_none`): **a version without the words**, `Document::add_cut_idea`. That version is the original's text as one cut (`Variant::without`): while it shows it *is* a cut (faded or a mark, not in the final text, in the Cuts panel as *a version*; `CutInfo::version`), and the page draws only the group's dots (`VisibleGroup::cut`). Put Back shows the original, Delete for Good settles on it with nothing kept, settling leaves an ordinary cut, using it from the panel copies it. Not showing, it is a version only (`CutInfo::listed`). The writer adds one from the original row's menu (`add_cut_version_and_show`).
- **Passes** (dsky-2ne, mockup ai-passes-v2): `Pass::{Mistakes, HardToRead, Tone}`. *Fix mistakes* asks for the smallest stretch and its fix; a fix far bigger than its words is a rewrite and is refused (`plausible_fix`), and an empty fix marks the whole sentence for rebuilding. Fixes become word groups (`Document::fix_words`, one step) and the sentences to rebuild stay as marks: `Lab::seq` steps the list through the groups, then the marks, and versions asked for those join the fixes' `Made`. *Hard to read* shows `lab::long_sentences` (counted here) before it asks, the request running `beside` the marks; the model's tangled sentences join them (`lab::join` in the crate, `join_marks` in the app) without moving the current row. *Suggest versions* (sentence marks) sends one `ideas::request` per mark (one row's, or every open mark's) to the Quick model (`Pass::steer` with the mark's note, six at a time), cleans the lines as ⌘⇧G does and makes the groups with `offer_sentences`. *Suggest alternatives* (Word choice's marks) can't change one word alone: another gender, number or case changes the adjective and the verb beside it, a noun its article, a pronoun further on. Models get a whole sentence right far more often than a splice (asked for quote → text pairs, they quoted too little, lost spaces and doubled words), so `lab::word_versions_request` asks for the marked sentence written out with the change (for an echo the prompt names the earlier word and its sentence, from `echo_first`, and lets the earlier one change instead). `parse_word_versions` takes what changed (common start and end, loosely, backed off to whole words), keeps versions that touch the mark (or the echo's earlier word) and share a third of the sentence's other words, and the app keeps only versions that `reads_clean`: the tagger finds no echo touching the new words that wasn't there, and an echo's word no longer repeats. `one_span` makes the union of the stretches the group's range and fills each version out to it; `offer_words` takes an empty one as the words gone (a cut version). `cargo run -p ai --example word_versions` grades the old one-word ask against this one with a judge model (14 cases in Russian, English and German; in 2026-11 Haiku's versions went from 67% grammatical and 36% good to 97% and 73%). Either way it's one step with the original showing, and the marks that became groups leave the list. A new request cancels the one running. With no model (dsky-55uo.2) the passes run on what the Mac finds: *Fix mistakes* takes `Spelling::misspelled` in the pass's sentences and each word's first `Spelling::guesses` (capitalised as the word was) into the same `apply_mistakes` (`lab::spelling_fixes`), skipping fenced and inline code, addresses and a capitalised word the text has three or more times (a name); AI off keeps all three rows. Spacing joins it with or without a model (dsky-55uo.3, `prose::spacing`, `lab::spacing_fixes` and `with_spacing`, which drops a spacing fix touching another fix): a space before , . (and, outside French, ; : ! ?), none after a comma between letters, two spaces between words, each a word group over the words round it and named for the mistake; two spaces after a full stop, a hand indent, digits, `.deb`, ellipses, code and addresses are left alone. In English, *Hard to read* also marks comma splices (`prose::comma_splice`, `Found::Splice`): a first clause of three words or more with a verb that doesn't open with a subordinator, a preposition or an -ing word, then a subject and its verb after the comma; not dialogue, not a speech tag (`, she said`), not after and, but, so. *Fix mistakes* also finds one thing written two ways, with or without a model (dsky-down, mockup consistency B, `prose::consistency`): a word with ё and with е (not the homographs: все/всё, чем…), quotation marks per level (paired, carried across paragraphs), dashes, `...` beside `…`, French's space before ; : ! ? there and missing, and in languages other than German a name misspelt once (one letter off inside a name used five times or more, and only if the spell checker doesn't know it). Each place gets the text's usual form as its fix; straight quotes, hyphen dashes and a missing French space are never the usual form, only left alone when the writer uses them most. The count is the whole project's when the document is one of its chapters (`book_chapters`: parked chapters from memory, the rest read off the main thread by `tally_chapters`; no tokens, about 0.2 s for 200k words), else the document's; only this document's places are fixed. `twice_fixes` groups the places by (kind, written, usual) into `Made::pairs`; their word groups come out of the same `fix_words` step as the other fixes and are listed in their own section, one row a pair (Settle N on [usual] [written], ↩ and ⌫, no Keep both), the note saying how often the usual form occurs in the book, journal, folder or text.
- **The Review tab** (dsky-nk9, mockup ai-results B; `review.rs`) is the left panel's third tab, in editing only, beside Project and Alternatives; there is no header button and no card over the page. Its first layer lists the passes: a click (or ↑↓) chooses one, only its row's **Run** sends anything; ↩ runs the chosen row, 1–4 run a row directly, ← → set Trim's amount, esc closes the tab. Running shows the second layer, that pass's results as a list: a row's buttons act on that row (mockup review-settle: *Settle on* [“the”] [“teh”] · *Keep both* for a fix, *Settle on* [this] [mine] · *Keep all N* for versions, the words only when they fit beside the verb (`review::fits`), else *the fix* / *this* · *mine*; *Suggest versions*, *Make a comment*, *Dismiss* for a mark, *Keep it* / *Cut it* for a cut) and each section's, under its title, act on all its open rows and carry the count (*Settle all on* [fixes / chosen] = `settle_many`, [mine] = `Document::settle_to(ids, 0)`, *Keep all N*, *Suggest … for all N*, *Dismiss all*); the head keeps only *Cut N words*, *Stop* and *Try again*. Settling is `settle_to(&[g], i)`, one undo step; **Keep** (`Workspace::keep_lab_groups`) changes no text: the group leaves the list and stays in the document with its alternatives, the AI's choice showing. A typo's fix can't be kept (`review_text::typo`: the replaced word is misspelled, or only punctuation or case changed, or a doubled word went), so it has no Keep and *Keep all N* leaves it out. What was dealt with stays in the list, dimmed, with its outcome (`lab::Decided`: settled, mine, kept in amber); when nothing is left open the results go and the tab shows the passes. *‹ Review* goes back keeping them; *Close* drops the list and the marks and leaves the text and its groups as they are. Keys there (`Review` context): ↑↓ (and ⌥⌘[ ] from the page) step, ↩ settles on a fix or keeps versions, ⌫ settles on mine / dismisses, C a comment, K keeps a change (or keeps or cuts a trim's piece), ← → and ⌥← → Trim's amount, esc stops a request, then goes back. **Each pass keeps its own results**: `Lab::front(row, fresh)` parks the pass in front (`Lab::parked`, followed through edits like the front one) and brings another's back; the page draws only the front pass's marks, the tab's count is every pass's open results, and Run on a pass with results starts only that pass's list again.
- **Trims** rank cuts once, hedges and filler first, then repetition; `trim::pick` takes them in rank order to any amount (the slider, 0 to `trim::MAX` = 50%; `trim::LEVELS` are the ticks, and it snaps within a percent of one), skipping kept ones, and takes a cut only if the amount ± 2% can still be reached exactly with the cuts after it (a subset-sum check), so a whole sentence doesn't overshoot −20% into −25%. Measured on OpenRouter with Haiku 5.5: 11 / 20 / 30 / 51% for the four levels. The ticks show the words each level aims to leave, not a pick (cheap while dragging). A cut takes one adjacent space unless a neighbouring cut already has it. *Cut N words* is `Document::cut_many` as one batch. The list of cuts is the walk: every cut that would go and every kept one, in page order (`Trim::list`); a cut whose words were rewritten is `gone`, not kept.
- **Typing doesn't cancel a pass**: its reply is read against the text it was sent, and each mark, cut or fix is found again in the text now (`lab::refind`, nearest occurrence) or dropped; *Suggest* keeps the marks it asked about for the same reason.
- **Keys** are Keychain items (service "Dostoevsky AI", one account per service), read once per run. Off the Mac the same service and accounts go to the Secret Service on Linux (GNOME Keyring, KWallet; `keyring-core` over a pure-Rust D-Bus) and the Credential Manager on Windows; with no keyring running, saving says so and the key lasts until quit. `DOSTOEVSKY_SECRETS=memory` keeps them in memory per thread; the UI tests set it.
- **Connect OpenRouter**: PKCE S256, a listener on 127.0.0.1:<random port> for `/callback?code=…`, then `POST /api/v1/auth/keys`. *paste a code* opens the auth page without a callback and reads the code from the clipboard. *or paste a key* takes a key made on openrouter.ai from the clipboard.
- **Consent** (dsky-a8n.15): before the first request to a service off this Mac, `Workspace::ai_allowed` shows a native alert naming the service (a Custom service by its host) and what it gets; the request runs again on Allow. The yes is kept per service in `prefs.ai.allowed`; removing the service or changing Custom's address forgets it. Ollama and LM Studio never ask; Test connection and model lists send no writing and don't ask either.
- **Tests.** `crates/ai/tests/replies.rs` checks recorded, messy replies against properties. `ui_tests/ai.rs` drives the app against a fake server on 127.0.0.1. `cargo run -p ai --example eval` runs the real prompts against a real model and checks the 1.5 s first-idea budget (NFR-1); it costs money and nothing runs it automatically.

## 12. Languages (dsky-44a)

The UI speaks English, German, Spanish, French, Italian, Brazilian Portuguese and Russian:
Latin and Cyrillic, left to right, so the text engine needed nothing.

- **Rows in other scripts** (`wrap.rs`, dsky-b1fx): the page's wrapper keeps GPUI's word
  characters for Latin and Cyrillic, which list no other script, so it broke Greek, Arabic or
  Devanagari words between any two letters. Letters of every other script, and CJK punctuation,
  break where UAX #14 says (`unicode-linebreak`, as the pdf crate's rows do): Greek, Hebrew,
  Arabic and Hindi at spaces, Chinese and Japanese between characters but never before `。、」）`.
  A run with nowhere to break (Thai, which needs a dictionary) is cut between graphemes, never
  before a vowel mark. Right-to-left paragraphs still wrap in visual order (dsky-95mg).
- **The English is the key.** `tr!("Open…")` returns `&'static str` in the current language
  (English when a catalog lacks the key); `tr!("New {kind}", kind = k)` fills placeholders;
  `trn!("{n} word", "{n} words", n)` picks the plural form (CLDR rules in `Lang::plural_index`:
  Russian has three, French and Portuguese count 0 as singular); `trc!("variant", "Edit")` is
  the same English needing another translation (catalog key `Edit#variant`). Catalogs are
  `crates/l10n/locales/<code>.json`, compiled in, parsed once when a language is first used.
- **Which language:** `DOSTOEVSKY_LANG`, then Settings → General → Language (a combo box), then the first of
  macOS's languages with a catalog (`AppleLanguages`, which also holds the per-app choice in
  System Settings). Switching in Settings redraws every window and the menu bar at once. The
  bundle declares the languages (`CFBundleLocalizations`, empty `.lproj` folders from
  `bundle.sh`) so AppKit's own panels and menu items follow.
- **Write whole phrases.** A noun slotted into a phrase breaks gender and case, so menus have one
  key per project kind ("New Chapter", "New Day"). `{count}` is a number already grouped
  (`l10n::thousands`, CLDR's separator: 1,284 in English, 1.284 in German, Italian and
  Portuguese, a no-break space in French and Russian, and Spanish groups only from five digits). "one"/"them" choices are plain
  keys picked by `n == 1`, not plurals: Russian's "one" form also serves 21. A word shortened in
  a label takes no full stop, whatever the language's habit in prose: "Вкл"/"Выкл", "{n} гл",
  "Min", "cap", never "Вкл." or "Kap.".
- **Each system's words** (`os_text.rs`): the English itself differs by system, chosen at
  runtime as whole phrases: "Show in Finder" / "Show in File Explorer" / "Show in the file
  manager"; the Trash / the Recycle Bin; "in Keychain" / "in Credential Manager" / "in the
  keyring"; "this Mac" / "this computer"; "Match macOS" / "Match Windows" / "Match the system".
  Each variant is its own key in every catalog (the Mac's strings are unchanged);
  `cfg!(target_os)` picks the branch, so a catalog never names a system. The UI tests expect
  such a label through `os_text` as well, as they do a key through `key_label`.
- **Other systems' own things** (dsky-fbso.7): on Linux a file goes to the freedesktop.org
  Trash the file managers share (`trash.rs`: `files/` and a `.trashinfo` saying where it came
  from; another disk's `.Trash-<uid>`), and ⌘Z moves it back and drops the record. Reduce
  motion follows GNOME's Animations switch (`gsettings`) or KDE's animation speed
  (`kdeglobals`), read every few seconds on a thread of its own. On Windows reduce motion is
  Animation effects off (`SPI_GETCLIENTAREAANIMATION`), which Preferences names as Windows
  does, and the UI's language comes from Windows' display languages
  (`GetUserPreferredUILanguages`), not `LANG`. A file goes to the Recycle Bin through the
  shell's own `IFileOperation` (recycle on delete, no dialogs; `recycle_bin.rs`), whose progress
  sink says where it landed (`C:\$Recycle.Bin\<user>\$R….md`); ⌘Z moves that back and deletes
  its `$I` record, so the Recycle Bin forgets it, and won't replace a file that has since taken
  its place. A file the Recycle Bin can't take (no bin on that drive, too big: Windows would
  delete it for good) is refused there and kept in the app's own `Trash/` folder. The shell
  parses ordinary paths only, so a canonicalised `\\?\C:\…` is written `C:\…` for it. GPUI
  writes plain text only off the Mac, so Copy Final Text puts its HTML there through `arboard`
  (Windows' HTML Format, which Word and browsers paste formatted; X11's `text/html`, which
  Wayland desktops pass on through XWayland) with the Markdown as the text, falling back to
  GPUI's text alone; one `arboard::Clipboard` lives as long as the app, since on X11 the app
  serves what it copied. Look Up (the Mac's dictionary panel) has no counterpart on Windows or
  Linux, so off the Mac the page's menu leaves it out (`platform::HAS_LOOK_UP`).
- **One app process off the Mac** (`instance.rs`, dsky-fbso.20): LaunchServices hands the Mac's
  app a second file; on Windows and Linux every launch is a process. Before GPUI starts, a launch
  tries the running app's endpoint: a named pipe `\\.\pipe\app.dostoevsky.Dostoevsky-<key>` on
  Windows (the default security admits only this user; `FILE_FLAG_FIRST_PIPE_INSTANCE` settles two
  launches at once, and the next instance is made before one is handed out, so the name never
  lapses), a Unix socket `app.dostoevsky.Dostoevsky-<key>.sock` in `XDG_RUNTIME_DIR` on Linux (else
  a 0700 `dostoevsky-<uid>` folder in /tmp; connect and bind under a lock file, a socket nobody
  answers on is a dead app's and is replaced). The key is an FNV-1a of the support folder, so a run
  with its own `DOSTOEVSKY_SUPPORT_DIR` is its own app; a scripted run (`--features shots`) neither
  hands off nor listens, and the tests never run `main`. The message is the launch's paths, made
  whole against its working folder (UTF-16 units on Windows, bytes on Linux, each length-prefixed),
  and a deadline 5 s ahead: the app opens them as the command line's (a missing file opens empty, to
  be saved there), brings the last one's window (or the last window in front) forward and replies;
  no paths brings the app forward, with a window if none is open. A launch whose app doesn't reply
  by then opens them itself, and an app that wakes after the deadline leaves them alone. On Windows
  the launch gives the app the foreground right (`AllowSetForegroundWindow` with the pipe server's
  pid), and the app restores a minimized window and calls `SetForegroundWindow` itself
  (`platform::bring_to_front`): GPUI's `activate_window` presses Alt to be allowed to, and the
  window, once in front, took that Alt for its menu bar's, which showed its keys and swallowed the
  next one. Without the right (a launch from a background process) Windows flashes the taskbar
  button instead. A killed app's pipe goes with its
  handles. On Linux the launch sends the token its launcher gave it (`XDG_ACTIVATION_TOKEN`, else
  `DESKTOP_STARTUP_ID`; message version 2, version 1 still read) and the window comes forward with
  it (dsky-67pw.3): GPUI's own `activate()` asks the compositor for a token of its own, which GNOME
  refuses to an app that isn't in front and only says "Dostoevsky is ready". A patched
  `gpui_platform_linux` (`vendor/gpui_platform_linux`, PATCHES.md) takes the token for the next `activate()`:
  `xdg_activation_v1.activate` on Wayland, the startup ID's `_TIME` as `_NET_ACTIVE_WINDOW`'s
  timestamp on X11.
- **The AppImage joins the desktop** (`desktop_entry.rs`, dsky-fbso.27, mockup linux-desktop): a
  downloaded AppImage runs, but with no desktop entry the launcher doesn't list it, Files can't open
  `.md` with it and the dock shows a gear (it can't match the window's app id). 10 s after a launch
  from an AppImage the desktop doesn't know (no app entry of its own or a package's, no entry another
  tool such as AppImageLauncher or Gear Lever wrote whose `Exec` names the file) the foot line says
  *Add Dostoevsky to your apps · Add · Not Now*; Not Now waits for the next launch, a second retires
  it (`Prefs::linux_add_declined`). Add moves a file sitting in Downloads, Desktop, `/tmp` or the home
  folder to `~/Applications/Dostoevsky.AppImage` (never over another file; a failed rename across
  disks leaves it), tells the updater its new path (`updates::moved_to`), writes
  `$XDG_DATA_HOME/applications/app.dostoevsky.Dostoevsky.desktop` (the packaged entry with `Exec=` and
  `TryExec=` set to the file, marked `X-Dostoevsky-Added`) and the icons, makes the app Markdown's
  default only if `xdg-mime` names none, and refreshes the desktop's caches. Preferences → General →
  *In the app menu* (from an AppImage only) adds or takes away the entry, the icons and a default it
  set, never the file. A later launch from a new place, the old file gone, points the entry there.
- **Spelling off the Mac** (`hunspell.rs`, dsky-fbso.4): the Mac's `NSSpellChecker` checks a
  word in any of the writer's languages, so off the Mac a word is right when any of its
  dictionaries knows it: one Hunspell dictionary per language the writer reads (the UI's, the
  locale's from `LANGUAGE` / `LC_ALL` / `LC_MESSAGES` / `LANG`, English), the nearest country
  first (`en_GB` when asked, else `de_DE`, `en_US`), from the app's `Dictionaries/` folder, then
  `DICPATH` and the system's `hunspell` / `myspell` folders, and last the AppImage's own English
  (`usr/share/dostoevsky/dictionaries`, LibreOffice's `en_US`). `spellbook` (pure Rust) checks and
  guesses; a dictionary is read in the encoding its `.aff` names (`SET KOI8-R`), off the main
  thread. Guesses come from the dictionary whose `TRY` letters the word is written in. Words are
  UAX #29 words, a curly apostrophe read as a straight one; not words with digits, acronyms in
  capitals, nor web and mail addresses. Learn writes `Spelling/learned.txt`; Ignore lasts the
  session. No dictionary found: nothing is underlined. On Linux (`dictionaries.rs`, dsky-67pw.4)
  Preferences → Writing has a *Dictionaries* row: each language the app spells in or a document
  needed, *none* where no dictionary was found, and *Add…*, which copies a `.dic` and the `.aff`
  beside it into `Dictionaries/` and starts spelling again. The first time the page's language
  (`prose::detect`) has none, the foot line says *No dictionary for Russian · Add… · Not Now*,
  once per language ever (`Prefs::dictionaries_told`).
- **Spelling on Windows** (`win_spell.rs`, dsky-fbso.17): Windows ships no Hunspell
  dictionaries, so its own checker spells (`ISpellCheckerFactory`, the one Word and Edge share):
  one `ISpellChecker` for each language the writer reads, picked as the dictionaries are, then
  one for each other language Windows spells in. A word is wrong only where every checker says
  so (not repeated words, which the Mac's spelling doesn't mark either), and only a word the
  Hunspell rules check (no acronyms, digits or addresses). Guesses come from the checker whose
  guesses are written in the word's letters. Learn is `ISpellChecker::Add`, which Windows keeps
  in its user dictionary (`%APPDATA%\Microsoft\Spelling\neutral\default.dic`) for every language
  and every app; Ignore lasts the session. COM objects belong to their thread, so the checkers
  are made and used on the main thread (GPUI's, already initialised for COM). A writer's own
  `.aff` / `.dic` in `Dictionaries/` joins it (`spell::Together`: wrong only when both say so).
- **Word classes off the Mac** (`prose::tag`, dsky-fbso.18): Review's passive marks and echoes
  read words through NaturalLanguage's `NLTagger` (lexical class, lemma) on the Mac. Elsewhere
  there's no model: each language's closed-class words (pronouns, articles, prepositions, the
  forms of *be* / *быть* / *werden* / *ser* and the modals) are looked up, and an open-class word
  is a noun unless its ending and the words before it say participle (English -ed and the
  irregulars, German ge-…-t with separable and inseparable prefixes, Spanish -ado/-ido, Russian
  short participles: a verb prefix and -ан/-ен/-т, after *быть* or in a long neuter or plural
  form) or adverb. Base words are Snowball stems (`rust-stemmers`), so “keep” and “keeping”
  echo; a German participle's base is its infinitive's stem. Words split as `NLTagger` splits
  them (`ca` + `n’t`, `l’` + `écriture`), so an echo's “N words after” counts the same. The
  commonest adverbs are particles there, so they never echo.
- **The document's language** (dsky-25vo): `prose::detect_code` reads any of 41 languages from
  the text (scripts first, then telltale letters such as ґ ї ą ő ø, then the seven's common
  words, then Dutch's), so a Ukrainian or Polish page isn't taken for Russian or German. A
  chosen language beats it: the file's own (`lang` on the `doc` record, FILE-FORMAT §4.5), a
  `lang:` in front matter, the project's `language` line, each set in Statistics.
  `TextView::lang_code` is the one answer; typing maps it to the nearest of the seven
  (`prose::typing_lang`: Ukrainian types like Russian, Polish like German; a lone *i* is
  capitalised only in English), hyphenation and export take the code itself (Word gets a region,
  `uk-UA`; ePub says `und` when it can't tell; HTML leaves `lang` out).
- **Dates come from macOS** (`dates.rs`): NSDateFormatter with a template (`EEEEdMMMMy`,
  `LLLL`…) in the UI's language and the Mac's region, so English on a Mac set to Russia writes
  "23 November", and no catalog holds a month or weekday. Reading a journal day's heading back
  (`dates::says`) takes the date as any shipped language writes it, words in any order,
  punctuation aside, abbreviations as a name's start: a day written under another UI language,
  an older macOS or Dostoevsky 1.0 (whose catalogs spelt dates) still reads as its date. Tests
  pin the region to Britain. Off the Mac (dsky-fbso.15) ICU4X writes the same forms from its own
  CLDR, in the UI's language and the locale's region (`LC_ALL` / `LC_TIME` / `LANG`): each
  form's locale pattern comes from the field set the template asks for (YMDE long for
  `EEEEdMMMMy`, YMD medium for `dMMMy` — or the long one with its month abbreviated where the
  medium is numeric, as German's — YM, M, DE, MD), and every pattern is written through
  `FixedCalendarDateTimeNames::include_for_pattern`: ICU4X 2.4's own formatters leave out the
  number formatter for Russian's month and year and Brazilian Portuguese's month alone. A Mac
  test holds the two against each other word for word, CLDR versions' abbreviations aside.
- **The AI button** (once LAB, the Lab) says AI in each language's word: ИИ, KI, IA. German
  addresses the user with *du*, as Apple's German macOS does.
- **What stays English:** file and folder names the app writes (notes/, Backups, untitled.md),
  prompts sent to a model (they ask for replies in the text's language), log output.
- **Checks.** `crates/l10n/tests/catalogs.rs` reads every `tr!`/`trn!`/`trc!` key from the
  source and fails on a missing, stale or mismatched (placeholders, plural forms) entry;
  `L10N_MISSING=$PWD/target/l10n cargo test -p l10n --test catalogs` writes the missing keys per
  language for a translator. `ui_tests/l10n.rs` renders menus, the page menu and Settings in
  other languages (`l10n::set_for_thread`, so parallel tests stay English). The flow baselines
  and screenshot scripts pin English (`DOSTOEVSKY_LANG=en`); `DOSTOEVSKY_LANG=ru
  scripts/run_flows.sh` shows a language (its text expectations then fail, by design).
- **As you type** (`as_you_type.rs` over `prose::typing`; ED-7, dsky-kabo, dsky-55uo.4,
  dsky-9yxn; mockup `internal/mockups/as-you-type.html`): the typed key lands first, then each fix
  is applied after it as an undo step of its own (`break_undo_group` either side), rightmost first,
  so ⌘Z takes back only the fix and the caret goes back where it was; the spot is then left alone
  (`declined_fix`) until the caret moves on. Two switches, both a project can have of its own:
  *Smart punctuation* (quotes, `--` → —, `...` → …, `->` / `<-` → → / ←, the dialogue dash) and
  *Fix capitals* (THe → The but not CDs or OK, English's lone *i* and its contractions, a sentence's
  first letter after . ? ! or a paragraph's markers but not a list item's, not after an abbreviation,
  a number's stop, an ellipsis or a ? or ! inside a closing quote). Quotes and the dash follow the **text's** language
  (`prose::detect` on 16k characters round the caret, read again when the page's length moves by
  2,000, or by 40 while it can't tell yet), else the UI's: “ ” ‘ ’ in English and Portuguese, „ “ ‚ ‘
  in German, « » with „ “ inside in Russian, « » with “ ” inside in French (padded with U+00A0),
  Spanish and Italian. A paragraph opened with `-- ` (or `— `) gets the dialogue dash in Russian,
  French, Italian and Portuguese (`— `, a no-break space) and Spanish (`—`, touching); a typed `- `
  is always a list's marker, never the dash. Nothing happens in fields, notes, IME composition, `` `code` ``,
  fenced blocks, web or e-mail addresses; text already there is never changed.
- **Correct typos** (`as_you_type::ended_word`, `view.rs` `typo_fix`, `Speller::correction`;
  dsky-nke1.6, mockup `internal/mockups/tidy-edits.html`): a third switch beside the two, off at
  first, a project's own too. When a key ends a word of three letters or more the spell checker
  finds wrong, its sure fix goes in as one more as-you-type fix (its own undo step; ⌘Z gives the
  word back and the spot is left alone). A word given back that way is ignored for the session and
  told to the Mac's checker (`recordResponse`, *reverted*); given back a second time, in any
  document or launch, it's learned (`spell::Spelling::reverted`; words given back once are kept in
  `Spelling/reverted.txt`, the last 500), without a sentence's capital. A learned word's context
  menu has *Unlearn Spelling* (`hasLearnedWord` / `unlearnWord`; Hunspell's `learned.txt`;
  Windows' `default.dic` and `ISpellChecker2::Remove`). Sure means the Mac's own autocorrection
  (`correctionForWordRange`, in the text's language), elsewhere the first guess when it's one slip
  away (`spell::one_slip`: a letter missing, extra or wrong, or two swapped). Never a word with a
  capital inside a sentence (a name) or inside the word, digits, code or addresses, a word
  another fix is changing, or one the page uses elsewhere. No word group is made, so the file
  keeps nothing of it.
- **Tidying after edits** (`prose::tidy`, `view.rs` `delete_tidy` / `paste_text`; dsky-l4t.2,
  mockup `internal/mockups/tidy-edits.html`): deleting a selection or a word (⌥⌫ / ⌥⌦) settles the
  spaces round the spot (one between words, none before , . ) and, outside French, ; : ! ? »,
  none at a line's edge or after an opening bracket; `one, |, three` loses its second comma) and,
  with *Fix capitals*, capitalises a word the deletion left at a sentence's start. A paragraph
  whose text is all deleted goes with its blank line. Pasting several words gives them a space
  where they would touch a word (one word may be an ending, so it doesn't) and a capital at a
  sentence's start; a capital is never lowered. No switch of its own: dragging already tidied.
  The tidying is its own undo step after the edit, and a letter typed at once at a deletion's
  spot takes it back first (`PendingTidy`), so a word deleted to be retyped keeps its spaces.
  Single-character ⌫ and ⌦, code and fenced blocks are left alone; ⌘X and moving a cut with ⌘V
  keep the cut on the page, and the final text and `place_at` already tidy round it.
- **Numbered lists keep counting** (`renumber.rs`, `view.rs` `note_list_edit` /
  `renumber_lists`): when an edit adds, removes or moves items (Return in the middle, deleting
  lines, ⌫ joining, a paste, ⌘X, Put Back, a drop), the lists round it are numbered again from
  their first number, or from the number the first item had if the edit took it. A list is a run of
  `N.` or `N)` items at one indent, through blank lines, deeper lines and lines shown as a cut,
  which don't count, as the final text has none of them. Only a list whose numbers were in order
  before the edit is touched: all `1.`, a gap left on purpose, or a number typed by hand over
  another stays. The view keeps the page as it was before each refresh, so it sees any path to the
  model; `DocModel::edits_since` makes sure every change since was an edit, so undo, redo, a reload
  or a change of how cuts show never renumbers. The digits are written once the action is over
  (`App::defer`), after as-you-type and tidying, as an undo step of their own: ⌘Z takes back only
  the numbering, and a list left out of order is then left alone. Export reads only the first
  number, as CommonMark does, so this is for the page and the file.

## 13. Export (dsky-6kw, mockup export)

- **One name, the final text:** `Document::clean_text_with_notes()` is `clean_text()` plus where
  each place with other versions sits in it (private-use marks ride through the ghost tidying and
  come out as char ranges) and the other versions' text. Only Word's comments use the notes.
- **`crates/export`** (no UI, no platform code): `ir.rs` reads the final Markdown (pulldown-cmark,
  offsets) into blocks and runs with `NoteStart`/`NoteEnd` markers; `style.rs` holds the three
  styles (Page, Manuscript, Book), each style's `Text` (font, size in pt, line spacing, alignment,
  hyphenation, spaced or indented paragraphs) and the papers; `text.rs`, `html.rs`, `docx.rs`,
  `epub.rs` write the formats; `zip.rs` is a small deterministic writer (miniz_oxide, crc32fast)
  with a reader for tests. Word gets real styles (Normal, Heading 1, Quote) and
  `w:autoHyphenation` in the text's language, so Word re-hyphenates after an editor's changes; a
  manuscript's running head is a header with a PAGE field; ePub 3 has nav, ncx, a cover and the
  Text as CSS without font or size (the reader's). `cargo run -p export --example sample` writes
  every format to `target/export-sample/`.
- **PDF (`app/src/pdf.rs`, `crates/pdf`)**: `pdf::compose::compose()` turns blocks into paragraphs
  with looks (no fonts in it, so both engines set the same paragraphs); on the Mac they become an `NSAttributedString` (fixed line height = size × spacing,
  `hyphenationFactor` with `NSLanguage` set to the text's language, so hyphens follow the same
  dictionaries as the page), laid out by TextKit 1 (`NSTextStorage` → `NSLayoutManager` → one
  `NSTextContainer` per page, a chapter per layout manager so each starts a page; a manuscript's
  chapter starts a third down) and drawn into a CoreGraphics PDF context, flipped. Bundled fonts
  are registered with CoreText once (`theme::FONT_FILES`). It runs off the main thread (TextKit
  objects owned by one thread are fine). The preview is that PDF: a page drawn into a BGRA bitmap
  (`rasterize`) shown as a GPUI `RenderImage`; Word's and ePub's previews are PDFs of their type.
  Print hands the PDF to PDFKit's print operation on the window (sandbox: `com.apple.security.print`).
- **PDF off the Mac** (dsky-fbso.3): `crates/pdf` is its own engine, with no system text engine.
  `font.rs` finds a family in the bundled files, then the system's font folders (read in pieces:
  the `name` and `cmap` tables, not the outlines, until a face is used), then a stand-in
  (Liberation Serif for Times New Roman…), then a bundled face of the same kind; a face without
  bold or italic is stroked or leaned, and a face whose licence forbids embedding is skipped.
  `shape.rs` shapes with rustybuzz, split by writing system, a missing character taking the first
  face that has it. `layout.rs` breaks lines (UAX #14, `unicode-linebreak`) and pages by TextKit's
  rules as measured on the Mac — baseline at line height − round(descender), pitch = line height
  + the face's line gap, space before kept at a page's top except at a chapter's start, a line
  ending at a forced break not justified — plus three of a typesetter's: no heading ends a page,
  no paragraph leaves one line alone either side of a page, a paragraph's last word is never
  hyphenated (hyphenation points come from a callback: the app passes `hyphen::breaks` in the book's language, as the page uses). `write.rs`
  writes the file with `pdf-writer`: each face once as a subset (`subsetter`; a variable face at
  its default instance) in a Type0/Identity-H font with a ToUnicode map, so the text selects and
  copies; faces are ordered by what they are, never by address, so the same pages give the same
  bytes. `raster.rs` draws the preview from the laid-out glyphs' outlines with tiny-skia instead
  of reading the PDF back (`Pdf` keeps the layout). Its tests read the files back with a small
  reader of their own (`tests/common/read.rs`); `cargo run -p pdf --example pdf_sample` writes each
  style's PDF and first pages as .bmp to `target/pdf-sample/`.
- **Print off the Mac** (`pdf.rs`, dsky-fbso.16): the PDF goes to a file of its own,
  `<temp>/Dostoevsky Print/<ms>/<title>.pdf` (the title, so a viewer and the print queue show it;
  a job folder older than an hour goes at the next Print, as a viewer has read it by then), on a
  thread of its own. Windows runs the shell's `print` verb on it (`ShellExecuteExW`, no UI); most
  PDF viewers (Edge, browsers) register none, so then the `open` verb shows it in the default
  viewer to be printed from there. Linux asks the print portal (`org.freedesktop.portal.Print`
  through ashpd: PreparePrint's dialog, then Print with the file's descriptor; a cancelled dialog
  is the end of it), else `lp` to the default printer, else the viewer (`xdg-open`); the job
  folder goes once the portal or lp has it. The status line says "Sent to the printer", "Opened
  the PDF: print it from there" or "Couldn't print: …"; the Mac's PDFKit panel is unchanged.
- **Copy Final Text** writes one pasteboard item with `public.html`, `public.rtf` (AppKit's HTML
  reader, then RTF) and the Markdown as `public.utf8-plain-text`; apps take the richest they read.
- **The sheet (`app/src/export_ui.rs`)**: state in `Sheet::Export(ExportForm)`; every change bumps
  a version and lays the preview out again after 120 ms, dropping stale results. What was chosen
  is kept in `Application Support/Export/<hash of the book or file>.json` (Text only where it
  differs from the style's own); a book's title and author go to `.dostoevsky`
  (`project::write_settings` keeps them when Project Settings writes the type). The action names
  `CopyFinalMarkdown` and `ViewSource` stay, so keymaps that bind them keep working.


## 14. Updates (the .dmg, .msi and AppImage builds)

The app updates itself as most desktop apps do: it checks quietly, downloads in the background,
checks what it downloaded, and installs it when the writer restarts or quits. Mockups and the
decisions behind it: `internal/mockups/auto-update.html`.

- **Which builds:** the `updates` cargo feature (`crates/app/src/updates.rs`, `crates/update`).
  `scripts/bundle.sh` turns it on only for a build signed by the project's team (`UPDATES_TEAM`);
  the release workflow builds the `.msi` and the AppImages with it (`UPDATES=1`; nothing to sign
  them by yet, so the workflow is what makes a build the project's). A fork's build, signed by someone else or
  not at all, never asks dostoevsky.app; a fork with its own feed changes `FEED_URL`
  (`crates/update/src/net.rs`), the key and team (`trust.rs`) and `UPDATES_TEAM`. The App Store
  build has no update code at all (App Review 2.4.5); its build script fails if the binary names
  `version.json`. Plain `cargo run` builds don't check. 1.3.0's AppImages were built without it and
  can't update themselves: 1.3.1 is downloaded once more.
- **On by default.** Preferences → General → *Update automatically* (`prefs.auto_update`); unset,
  it follows 1.0.x's opt-in answer (`check_updates`): a writer who said no keeps it off. Off, the
  app checks nothing by itself; *Check for Updates…* (the App menu; Help off the Mac) and *Check
  Now* still check, download and offer Restart.
- **The check:** 10 s after launch, then every 6 hours while it runs (1, 2, 4 h after a failure),
  a GET of `https://dostoevsky.app/version.json` with no cookies or identifiers and a User-Agent of
  `Dostoevsky/<version>`. `DOSTOEVSKY_UPDATES_URL` points it elsewhere. The server counts these
  requests by day and version and records nothing else, no address (the privacy page says so).
- **The feed:** `version.json` v2, written by `internal/scripts/build_site.sh` from the newest
  release: v1's `version`, `url`, `dmg`, `min_macos` (1.0.x reads them and shows Download), plus
  `notes` and one entry per system, `mac`, `windows`, `linux-x86_64` and `linux-aarch64`:
  `{url, size, sha256, sig, min_os}`. The AppImage's architecture is part of its system's name, so
  one architecture's file can't be offered to the other.
- **Trust:** `sig` is Ed25519 over `dostoevsky-update-v1\n<version>\n<system>\n<sha256>\n<size>\n`
  (`crates/update/src/sign.rs`), so a signed file can't be offered as another version or to another
  system. The public key is compiled in (`trust.rs`; several while one is being replaced); the
  secret stays in the maintainer's Keychain (docs/RELEASE.md, "The release key"). Files and the
  feed are https only. On the Mac the staged app must also pass `codesign --verify --deep --strict`
  with the requirement *anchor apple generic, team PLT967TAS9, identifier app.dostoevsky.Dostoevsky*,
  `spctl --assess` (notarized), and say the feed's version. Windows' `.msi` isn't Authenticode-signed
  yet, so the Ed25519 signature is all that vouches for it; the same for the AppImage, which must
  also answer `--version` with the feed's version once staged.
- **Download and stage** (on a thread): to `~/Library/Caches/app.dostoevsky.Dostoevsky/Updates/`
  (Windows: `%LOCALAPPDATA%\Dostoevsky\Updates\`; Linux: `$XDG_CACHE_HOME/dostoevsky/Updates/`)
  through a `.part` file that a later try resumes
  (`Range`). On the Mac the `.dmg` is mounted (`hdiutil attach -nobrowse -readonly`) and its app
  copied with `ditto` to a hidden `.Dostoevsky-X.Y.Z.app` beside the installed one, so the swap stays
  on one volume. Windows keeps the verified `.msi`. Linux copies the AppImage to a hidden
  `.Dostoevsky-X.Y.Z.AppImage` beside the running one (same filesystem), makes it executable and runs
  it with `--version` (`main` answers before anything starts). Then the update is *ready*.
- **What the writer sees:** a line at the foot of the window, never while typing: *Dostoevsky 1.2.0
  is ready · Restart to Update · What's New*; the menu item becomes *Restart to Update to 1.2.0*.
  Progress (*Downloading Dostoevsky 1.2.0… 42%*) and answers show only when the writer asked.
  After the update *Updated to 1.2.0 · What's New* shows for 12 s.
- **Install:** *Restart to Update* quits the way Quit does (autosave saves; an unsaved new document
  asks, and a Cancel leaves the update waiting), after writing `restart.json` (the windows' files
  and project folders, which the next launch reopens if it comes within ten minutes). Any quit the
  writer chose installs too, without reopening; on the Mac a quit macOS makes at logout or shutdown
  doesn't (`quitting_by_choice`: only `main::quit` sets it), and it installs at the next quit. The app
  hands the helper a job and goes: `dostoevsky --apply-update --pid … ` (`crates/update/src/helper.rs`),
  which runs first thing in `main` (no window, no Dock icon, before the single-instance pipe),
  waits for the app's process to end, and:
  - **Mac:** the helper is the running binary itself. It swaps the staged and installed bundles in one
    step (`renamex_np` with `RENAME_SWAP`), checks the installed bundle now says the new version (or
    swaps back), re-registers it with Launch Services, opens it if restarting, and deletes the old one.
  - **Windows:** the helper is a copy of the app in `Updates\helper\` (the installer replaces the
    installed `.exe`). It runs `msiexec /i … /passive` (restarting) or `/qn` (quitting), retries while
    another installation holds Windows Installer, and opens the app again. The `.msi` is per-user
    with `MajorUpgrade`, so no administrator prompt; downloaded by the app, it has no mark of the web.
    A newer version, or another build of the same one (`AllowSameVersionUpgrades`), replaces the
    installed one, and the old version goes inside the install transaction (`afterInstallInitialize`),
    so an install that fails leaves it as it was.
  - **Linux** (dsky-67pw.1): the helper is a copy of the binary in `Updates/helper/` (the AppImage's
    FUSE mount goes when the app quits; the AppImage carries no libraries, so the copy runs as it is).
    It waits for the pid (a zombie counts as gone), `rename`s the staged AppImage over `$APPIMAGE` in
    one step (a running AppImage holds its old file open) and starts it again from the same path,
    so a desktop entry pointing there keeps working.
  Each hand-over counts a try (`updates.json`); two for one version that didn't take, and the app
  shows *Download* for it instead. The helper logs to `Updates/updates.log`.
- **Where it can't install** (`update::place`): a Mac app run from a disk image or a translocated copy
  shows *Move Dostoevsky to Applications to keep it up to date · Move · Not Now* when there's an update
  (Move copies it to `/Applications` and reopens it there); an app it can't write to (installed by an
  administrator), a Windows copy the installer didn't put in `%LOCALAPPDATA%\Programs\Dostoevsky`,
  or on Linux anything but an AppImage (`$APPIMAGE` unset: a build, a distribution's package) or an
  AppImage in a folder the writer can't change, shows *Dostoevsky 1.2.0 is available · Download · Not Now*, which opens the release page.
- **Homebrew:** the cask says `auto_updates true`, so `brew upgrade` leaves a self-updating app alone.
- **AppImage managers** (GitHub issue 6): the release AppImages (`UPDATES=1`) also carry update
  information, `gh-releases-zsync|meroving|dostoevsky|latest|Dostoevsky-*-<arch>.AppImage.zsync`, and
  the release has a `.zsync` beside each AppImage, so AppImageUpdate, AppManager and Gear Lever find
  the newest published release and fetch only the blocks that changed. appimagetool embeds the line
  and writes the `.zsync` with the `zsyncmake` it carries; its `X-AppImage-Version` in the desktop
  entry comes from `VERSION`. That path checks only the `.zsync`'s hashes, fetched over https from
  GitHub, not the release key; the app's own updater goes on as it is, and either may replace the file.
  A manager may save the new version under its new file name and keep the old one, which a desktop
  entry may still name.
- **Kept in** `prefs.json` (`auto_update`, `check_updates`) and `updates.json` (the last check, failures
  in a row, the version last launched, the ready update, tries).
- **Tests:** `cargo test -p update` (feed, signatures, resumed downloads, jobs; on the Mac a real `.dmg`
  staged and swapped); `scripts/e2e_update.sh` on the bundled app: a local feed signed with a
  throwaway key (`DOSTOEVSKY_UPDATE_KEY`, only in `shots` builds, which also allow http), then
  Restart to Update (installed and reopened), Quit (installed, nothing reopened), and a release signed
  with another key (refused). `scripts/e2e_update_linux.sh` does the same with the AppImage in a
  desktop session (the Linux VM), plus another architecture's file (refused), an AppImage in a
  read-only folder and a bare binary (neither downloads).


## 15. Themes (dsky-1vey)

Full reference, file format and VS Code mapping: [THEMES.md](THEMES.md).

- **A theme is a pair** (`theme.rs` `Theme { name, light, dark }`). `prefs.theme` holds its id,
  `prefs.appearance` picks the half. `theme::apply_for` resolves both halves into `Palette`s once
  (thread-local `RESOLVED`), so `palette()` and every token accessor stay cheap; `palette()` now
  returns a `Palette` by value.
- **Three seeds per half** (paper, ink, accent); the rest derives by sRGB mixing (`derived`).
  Fixed roles move toward the ink only below a minimum contrast (`legible`). `Variant::colors`
  overrides single tokens by kebab-case name (`Palette::NAMES/get/set`). The `dostoevsky`
  built-in pins every token to the original `LIGHT`/`DARK`, so old preferences look the same;
  a unit test checks it field by field.
- **Files:** `Themes/<id>.json` under the support dir, read at launch and after the app saves or
  deletes one (`theme::reload`), never on a preference change. `save`/`delete` refuse built-in and
  unsafe ids; `unique_id` slugs a name past built-ins and installed files.
- **UI** (`theme_ui.rs`, dsky-dbbp): Preferences → General holds Appearance and, under it, the
  Theme row: one tile per theme, the light half left of a slant and the dark half right of it,
  painted on a `canvas` (`paint_split`) so each line of the little page changes colour as it
  crosses. A click takes the pair (never the half); double-click edits a theme of the writer's
  own; right-click opens a `ContextMenu` with `Command::Theme(id, ThemeOp)` (built-ins: Edit a
  Copy… only). The last tile, New, opens the editor.
- **Editor** (`Sheet::ThemeEditor`): a sample page in the page font, Light/Dark, and three seeds
  per half, each a colour well and a `#rrggbb` field. Each field's subscription lives in the sheet
  and copies what parses into `draft`. Token overrides are not edited here, but a theme's
  `colors` stay in `draft` and are saved back. Ink or accent under 4.5 : 1 shows "hard to read".
  A copy of a built-in starts from its seeds only.
- **Colour panel:** a well opens `NSColorPanel` (`platform::show_colour_panel`). AppKit's
  target/action isn't wired, so the sheet asks the panel every 120 ms while it is visible and the
  sheet is open (`ThemeEditor::picking` holds the seed and the colour last seen, so a typed hex
  is never overwritten by a panel that didn't move). Closing the sheet closes the panel. Tests
  stand in for the panel with `platform::TEST_COLOUR_PANEL`.
- **Import:** "Import a theme file…" in the editor reads Dostoevsky or VS Code `.json`
  (`theme_import.rs`, no network); the file is saved under a unique id and taken. There is no
  theme search: the app makes no request for themes.
- **Menus:** View → Theme lists built-ins and the writer's themes with the current one ticked,
  then New Theme…. `set_prefs` rebuilds the menus when `theme` changes.
- **A window's look** (PROJ-15, dsky-m2x6, dsky-ade6). `theme::Look { writing, editing, appearance }`
  is what a project chooses, each `None` following General; a window with no project wears
  `Look::default()`. `apply_for` keeps General's side (`prefs.theme`, `prefs.editing_theme`,
  `prefs.appearance`, whether the system is light) in the thread-local `GENERAL`; **a window's draw
  begins with `theme::begin_window(look, editing)`** (`Workspace::render` via `begin_look`,
  `About::render`), which resolves the mode's theme (`theme::resolve`: the project's for that mode,
  else General's, and editing that chose nothing wears writing's) into `RESOLVED` and the window's
  half into `LIGHT_ON`. GPUI draws one window at a time on the main thread, so every colour read in
  that draw (child views, canvases, drags) is the window's own; nothing may keep a colour across
  draws. `theme::pair` memoises a theme's halves until `reload`. A theme that is gone counts as none,
  and its line stays until the project chooses again.
- **Mode switch** (dsky-ade6): `begin_look` notes the mode and halves each frame drew; when the mode
  changes it fades from the halves last shown to the new ones over `MODE_FADE` (180 ms, ease-out,
  `Palette::mix` per token in sRGB), asking for the next frame meanwhile; never with
  `Prefs::motion() == Off`. Colours are part of the page's shaped-line cache key, so each fade frame
  re-lays the visible lines, as Zen's fade does; `ui_tests/perf.rs` holds it to the 8 ms frame
  budget at 20k words.
- **Project settings:** `.dostoevsky` has `theme`, `editing_theme` and `appearance` lines
  (`project::LookLines`; a plain folder keeps the same in `ProjectMemory`), read by `project::look`
  into `ProjectWindow::look` and written by `Workspace::set_project_look`. Preferences → Project has
  an Appearance row (Default first) and the Theme tiles with Default first
  (`theme_ui::project_tiles`), under the same Writing / Editing segment as General's
  (`Workspace::theme_tab_editing`, set to Writing when Preferences opens). General notes
  when the window's project has its own theme for the segment's mode. View → Theme and View →
  Appearance / ⌃⌘L change what the window shows: the project's own theme for the mode / appearance
  while it has one, with Default (an empty id / `AppearanceDefault`) following General again, else
  General's (`select_theme`, `Workspace::set_appearance`); `FrontWindow::look` ticks them.
- **A project's own page** (dsky-w8tl): `.dostoevsky` lines named as `prefs.json` names the fields
  (`font_family`, `hand_headings`, `font_size`, `column_chars`, `line_spacing`, `alignment`,
  `hyphenation`, `paragraphs`, `zen_writing`, `typewriter`, `private_mode`, `smart_punctuation`,
  `fix_capitals`, `spell_check`), held as `prefs::PageOwn` (`LookLines::page`: `None` keeps the file's, `Some`
  replaces them all; `ProjectMemory::page` for a plain folder; a value this version can't read is
  left out). `ProjectWindow::page` reaches the page as `TextView::own` (`Workspace::publish_project`),
  and `TextView::prefs` / `Workspace::page_prefs` lay it over General (`PageOwn::on`) for layout,
  Zen, Private mode, typewriter, smart punctuation, capitals, spelling and Export's Page style; every other setting
  stays General's. In Preferences the project has a group of its own under the sidebar's divider
  (dsky-xgvl): its name heads it as a caption, not an entry, over an indented General (its own page,
  `PrefSection::Project`: type, notes, date, and WINDOW's Appearance and Theme), Page and Writing
  (`ProjectPage`, `ProjectWriting`); the last two repeat the app's sections of those names with Default leading each row (`own_chips`), counting the rows
  it sets (`PageOwn::count`, split by `PageOwn::WRITING`). A row's *follows General* opens the app's
  section; *Use General's Settings* clears only its own section (`PageOwn::clear`); and the app's
  Page and Writing note a row the project overrides ("the idiot: 21", `own_note`), which opens the
  project's section. ⌘= / ⌘− / ⌘0, View → Text and the Zen, Typewriter
  and Private toggles change what the window shows (`Workspace::set_page`, `PageOwn::split`): the
  project's own value when it has one, else General's; `FrontWindow::page` ticks them.
- **A window's own appearance:** the app's appearance is still forced from General
  (`set_window_appearance`, so panels and menus follow it); a project window with an appearance of
  its own also sets its `NSWindow`'s (`platform::set_native_appearance`, deferred out of the draw)
  for its blur and sheets. Its windows' appearance callbacks re-read the app's
  (`cx.window_appearance()`), never the window's. A project that matches macOS in an app pinned to
  dark or light reads `AppleInterfaceStyle` (`platform::macos_is_light`), asked every 3 s while such
  a window is open, since AppKit says nothing then.
