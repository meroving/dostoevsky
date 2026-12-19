use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::*;
use l10n::tr;
use serde_json::Value;

#[cfg(target_os = "macos")]
pub const TEMPLATE: &str = r#"// Dostoevsky key bindings. Saved changes apply immediately.
// Each section has an optional "context" (Page, TextView, Note, Field, Workspace, Sheet)
// and "bindings": keystrokes → action name. Use null to remove a default binding.
// Action names: see the shortcuts sheet (⌘⇧K) or the Help menu.
[
  {
    "context": "Page",
    "bindings": {
      // "cmd-k": "page::GhostToggle"
    }
  }
]
"#;

#[cfg(not(target_os = "macos"))]
pub const TEMPLATE: &str = r#"// Dostoevsky key bindings. Saved changes apply immediately.
// Each section has an optional "context" (Page, TextView, Note, Field, Workspace, Sheet)
// and "bindings": keystrokes → action name. Use null to remove a default binding.
// Action names: see the shortcuts sheet (Ctrl+Shift+K) or the Help menu.
[
  {
    "context": "Page",
    "bindings": {
      // "ctrl-k": "page::GhostToggle"
    }
  }
]
"#;

pub fn path() -> Option<PathBuf> {
    // Tests run on the default bindings only.
    if cfg!(test) {
        return None;
    }
    if let Ok(p) = std::env::var("DOSTOEVSKY_KEYMAP") {
        return Some(PathBuf::from(p));
    }
    directories::BaseDirs::new().map(|b| b.home_dir().join(".config").join("dostoevsky").join("keymap.json"))
}

pub(crate) fn strip_jsonc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_str = false;
    let mut esc = false;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_str {
            out.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                out.push(ch);
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            _ => out.push(ch),
        }
    }
    let mut cleaned = String::with_capacity(out.len());
    let b: Vec<char> = out.chars().collect();
    for (i, ch) in b.iter().enumerate() {
        if *ch == ',' {
            let next = b[i + 1..].iter().find(|c| !c.is_whitespace());
            if matches!(next, Some('}') | Some(']')) {
                continue;
            }
        }
        cleaned.push(*ch);
    }
    cleaned
}

pub struct Parsed {
    pub bindings: Vec<KeyBinding>,
    /// (keystrokes, context) pairs whose default binding is removed.
    pub removed: Vec<(String, Option<String>)>,
    pub errors: Vec<String>,
}

pub fn parse(text: &str, cx: &App) -> Parsed {
    let mut p = Parsed { bindings: Vec::new(), removed: Vec::new(), errors: Vec::new() };
    let json: Value = match serde_json::from_str(&strip_jsonc(text)) {
        Ok(v) => v,
        Err(e) => {
            p.errors.push(format!("keymap.json: {e}"));
            return p;
        }
    };
    let Some(sections) = json.as_array() else {
        p.errors.push(tr!("keymap.json: expected a list of sections").into());
        return p;
    };
    for sec in sections {
        let context = sec.get("context").and_then(Value::as_str).map(String::from);
        let predicate = match &context {
            Some(c) => match KeyBindingContextPredicate::parse(c) {
                Ok(pr) => Some(Rc::new(pr)),
                Err(e) => {
                    p.errors.push(tr!("context “{context}”: {error}", context = c, error = e));
                    continue;
                }
            },
            None => None,
        };
        let Some(bindings) = sec.get("bindings").and_then(Value::as_object) else { continue };
        for (keys, action) in bindings {
            let (name, args) = match action {
                Value::Null => {
                    p.removed.push((keys.clone(), context.clone()));
                    continue;
                }
                Value::String(s) => (s.clone(), None),
                Value::Array(a) if !a.is_empty() => match a[0].as_str() {
                    Some(s) => (s.to_string(), a.get(1).cloned()),
                    None => {
                        p.errors.push(tr!("{keys}: bad action", keys = keys));
                        continue;
                    }
                },
                _ => {
                    p.errors.push(tr!("{keys}: bad action", keys = keys));
                    continue;
                }
            };
            let action = match cx.build_action(&name, args) {
                Ok(a) => a,
                Err(e) => {
                    p.errors.push(format!("{keys}: {e}"));
                    continue;
                }
            };
            match KeyBinding::load(keys, action, predicate.clone(), false, None, cx) {
                Ok(b) => p.bindings.push(b),
                Err(e) => p.errors.push(format!("{keys}: {e}")),
            }
        }
    }
    p
}

/// Returns the keymap's problems.
pub fn apply(cx: &mut App) -> Vec<String> {
    let text = path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    apply_text(&text, cx)
}

/// Empty text binds the defaults only.
pub fn apply_text(text: &str, cx: &mut App) -> Vec<String> {
    let parsed = if text.trim().is_empty() {
        Parsed { bindings: Vec::new(), removed: Vec::new(), errors: Vec::new() }
    } else {
        parse(text, cx)
    };
    cx.clear_key_bindings();
    cx.bind_keys(default_bindings(&parsed.removed, cx));
    cx.bind_keys(parsed.bindings);
    parsed.errors
}

/// The defaults, less those keymap.json removes, laid out by the keyboard layout `cx` has.
fn default_bindings(removed: &[(String, Option<String>)], cx: &App) -> Vec<KeyBinding> {
    crate::actions::default_bindings_spec()
        .into_iter()
        .filter(|(keys, ctx, _)| !removed.iter().any(|(k, c)| k == keys && c.as_deref() == *ctx))
        .map(|(keys, ctx, action)| KeyBinding::load(&keys, action, ctx.and_then(|c| KeyBindingContextPredicate::parse(c).ok()).map(Rc::new), true, None, cx))
        .filter_map(Result::ok)
        .collect()
}

pub fn ensure_file() -> Option<PathBuf> {
    let p = path()?;
    if !p.exists() {
        std::fs::create_dir_all(p.parent()?).ok()?;
        std::fs::write(&p, TEMPLATE).ok()?;
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::strip_jsonc;

    /// The layouts macOS moves shortcuts for, as GPUI's Mac platform lists them: (layout id, the
    /// key a shortcut names → the key it moves to).
    #[cfg(target_os = "macos")]
    fn apple_layouts() -> Vec<(String, Vec<(char, char)>)> {
        let src = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../vendor/gpui_platform_macos/src/keyboard.rs"));
        let mut out: Vec<(String, Vec<(char, char)>)> = Vec::new();
        for line in src.lines() {
            if let Some(start) = line.find("\"com.apple.keylayout.") {
                let id = &line[start + 1..];
                out.push((id[..id.find('"').unwrap()].to_string(), Vec::new()));
            }
            let Some((_, pairs)) = out.last_mut() else { continue };
            // ('[', 'ö'), ('\\', '#'), ('\'', '´') …
            let chars: Vec<char> = line.chars().collect();
            let lit = |i: usize| -> Option<(char, usize)> {
                if chars.get(i) != Some(&'\'') {
                    return None;
                }
                match chars.get(i + 1)? {
                    '\\' => Some((*chars.get(i + 2)?, i + 4)),
                    c => Some((*c, i + 3)),
                }
            };
            let mut i = 0;
            while i < chars.len() {
                let pair = (chars[i] == '(').then(|| lit(i + 1)).flatten().filter(|(_, j)| chars.get(*j) == Some(&',')).and_then(|(from, j)| Some((from, lit(j + 2)?)));
                match pair {
                    Some((from, (to, k))) => {
                        pairs.push((from, to));
                        i = k;
                    }
                    None => i += 1,
                }
            }
        }
        out
    }

    #[cfg(target_os = "macos")]
    struct Layout(std::collections::HashMap<char, char>);

    #[cfg(target_os = "macos")]
    impl gpui_kit::PlatformKeyboardMapper for Layout {
        fn map_key_equivalent(&self, mut keystroke: gpui_kit::Keystroke, use_key_equivalents: bool) -> gpui_kit::KeybindingKeystroke {
            let mut key = keystroke.key.chars();
            if let (true, Some(c), None) = (use_key_equivalents, key.next(), key.next()) {
                if let Some(to) = self.0.get(&c) {
                    keystroke.key = to.to_string();
                }
            }
            gpui_kit::KeybindingKeystroke::from_keystroke(keystroke)
        }

        fn get_key_equivalents(&self) -> Option<&std::collections::HashMap<char, char, rustc_hash::FxBuildHasher>> {
            None
        }
    }

    /// (keystrokes, context) → action, for the default bindings as `layout` lays them out.
    #[cfg(target_os = "macos")]
    fn bound(layout: &Layout) -> Vec<(String, String, &'static str)> {
        crate::actions::default_bindings_spec()
            .into_iter()
            .filter_map(|(keys, ctx, action)| {
                let keys = keys
                    .split_whitespace()
                    .map(|k| {
                        let k = gpui_kit::Keystroke::parse_with_os(k, gpui_kit::OperatingSystem::Mac).ok()?;
                        let k = gpui_kit::KeybindingKeystroke::new_with_mapper(k, true, layout);
                        Some(format!("{:?} {}", k.modifiers(), k.key()))
                    })
                    .collect::<Option<Vec<_>>>()?
                    .join(" ");
                Some((keys, format!("{ctx:?}"), action.name()))
            })
            .collect()
    }

    /// dsky-n4o: on a German keyboard [ ] and / need ⌥, so macOS moves ⌘[ to ⌘Ö, ⌘] to ⌘Ä and ⌘/
    /// to ⌘ß; the default bindings move with them.
    #[cfg(target_os = "macos")]
    #[test]
    fn shortcuts_move_with_a_german_keyboard() {
        let layouts = apple_layouts();
        let (_, german) = layouts.iter().find(|(id, _)| id == "com.apple.keylayout.German").expect("GPUI lists German");
        let bound = bound(&Layout(german.iter().copied().collect()));
        let key_of = |action: &str| bound.iter().filter(|(_, _, a)| *a == action).map(|(k, _, _)| k.clone()).collect::<Vec<_>>();
        for (action, key) in [("app::PreviousFile", "ö"), ("app::NextFile", "ä"), ("page::GhostToggle", "ß")] {
            let keys = key_of(action);
            assert!(!keys.is_empty(), "{action} has a default binding");
            assert!(keys.iter().all(|k| k.ends_with(&format!(" {key}"))), "{action} moves to {key}: {keys:?}");
        }
    }

    /// Every layout GPUI knows Apple's moves for: no two default bindings land on the same keys in
    /// the same context with different actions.
    #[cfg(target_os = "macos")]
    #[test]
    fn no_layout_puts_two_shortcuts_on_one_key() {
        let layouts = apple_layouts();
        assert!(layouts.len() > 40, "read the layout tables: {}", layouts.len());
        let us = Layout(Default::default());
        let mut checked = vec![("US".to_string(), bound(&us))];
        checked.extend(layouts.iter().map(|(id, pairs)| (id.clone(), bound(&Layout(pairs.iter().copied().collect())))));
        for (id, bound) in &checked {
            for (i, (keys, ctx, action)) in bound.iter().enumerate() {
                if let Some((_, _, other)) = bound[..i].iter().find(|(k, c, a)| k == keys && c == ctx && a != action) {
                    panic!("{id}: {keys} in {ctx} is both {other} and {action}");
                }
            }
        }
    }

    #[test]
    fn comments_and_trailing_commas() {
        let s = "[ // c\n {\"a\": \"x // not a comment\",}, ]";
        let v: serde_json::Value = serde_json::from_str(&strip_jsonc(s)).unwrap();
        assert_eq!(v[0]["a"], "x // not a comment");
    }
}
