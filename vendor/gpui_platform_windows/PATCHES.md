# gpui_platform_windows 0.3.0, patched

A copy of [`gpui_platform_windows` 0.3.0](https://crates.io/crates/gpui_platform_windows) (Apache-2.0,
`LICENSE-APACHE`), used through `[patch.crates-io]` in the workspace `Cargo.toml`. It is the
crate as published with shortcut keys named by the US layout's keys, because as published Ctrl+, in a
Russian layout is `ctrl-б` and matches nothing. Each change is marked `dostoevsky patch` in
`src/keyboard.rs`.

This is the successor of the patched `gpui-pre-windows` 0.3.9 copy used with gpui-kit 0.8.0. That
copy also patched DirectWrite's glyph runs to be placed where DirectWrite puts them, because as
published Hebrew and Arabic came out mirrored on Windows (dsky-fbso.11). Upstream 0.3.0 now does
that itself, so those changes are not carried over (see the table).

| Was | Now | What changes |
|---|---|---|
| `DrawGlyphRun` places each run's glyphs after the previous run's, left to right in string order, and ignores `baselineOriginX` and the bidi level | upstream 0.3.0 does this now: glyphs start at `baselineOriginX`; in a right-to-left run (odd bidi level) they go leftwards from it, then are stored left to right | Hebrew and Arabic read right to left, and a right-to-left stretch's words are in the right order. The layout holds them as CoreText's does on the Mac (left to right, string indices falling within a right-to-left run), so the caret, selection and clicks behave as there. No patch needed. |
| the line's width is the sum of the advances | upstream 0.3.0 does this now: the right end of the rightmost run | The same for left-to-right text. No patch needed. |
| `LineLayout::runs` in the order DirectWrite drew them | upstream 0.3.0 does this now: `RendererContext::push_run`/`finish_runs` sorts them left to right | Code that walks glyphs by x (`x_for_index`, `closest_index_for_x`) sees them in order. No patch needed. |
| `StringIndexConverter::advance_to_utf16_ix` only moves forward | upstream 0.3.0 does this now: `StringIndexConverter::utf8_ix_for_utf16_ix` maps UTF-16 offsets to UTF-8 ones in any order | A run drawn before an earlier one in the string still gets its own string indices. No patch needed. |
| `get_keystroke_key` names a key by the current layout's character (`MapVirtualKeyW`) | with Ctrl, Alt or Win held, a key whose character there isn't ASCII is named by the US layout's key in its place (`us_keystroke_key`) | Shortcuts work in Russian, Greek, Hebrew and other non-Latin layouts, as on the Mac. Latin layouts (AZERTY, QWERTZ) keep their own letters; text typed without those modifiers is unchanged. Patched in `src/keyboard.rs`. |

`keyboard::tests::us_keys_name_keys_in_any_layout` checks the keyboard change.
`direct_write::tests::right_to_left_text_reads_right_to_left` is kept from the old copy even
though upstream now places the runs: it still covers fallback-font runs and Arabic, which
upstream's `rtl_runs_are_laid_out_in_visual_order` doesn't. Run both with
`cargo test -p gpui_platform_windows -- right_to_left us_keys` (the crate isn't a workspace
member, so `cargo test --workspace` doesn't run it). The crate's own
`keyboard::tests::test_keyboard_mapper` fails when the current keyboard layout isn't US English;
that's upstream's, not this patch's.

## Upgrading GPUI

When `gpui-kit` moves to a newer `gpui_platform_windows`, bring its source into
`vendor/gpui_platform_windows`, apply the changes above to it (keep this file), bump the version in
its `Cargo.toml`, and run the test above. If upstream names keys by the US layout for shortcuts
itself, remove the folder and the `[patch.crates-io]` entry instead.
