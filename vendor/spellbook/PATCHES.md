# spellbook 0.4.2, patched

A copy of [`spellbook` 0.4.2](https://crates.io/crates/spellbook) (MPL-2.0, `LICENSE`; the
changed file stays MPL-2.0), used through `[patch.crates-io]` in the workspace `Cargo.toml`. It
is the crate as published (`src/`, the manifest without its tests, benches and examples, which
aren't copied) with one change, marked `dostoevsky patch` in `src/suggester.rs`, and a lint
allowed in `src/umbra_slice.rs` (Rust 1.99 warns about its `memcmp` declaration's pointer type,
and a path dependency's warnings show in every build):

| Was | Now | What changes |
|---|---|---|
| `Suggester::add_suggestion_if_correct` turns down a forbidden word and, with `FORBIDWARN`, a `WARN` word | it also turns down a word with the `NOSUGGEST` flag | A misspelling is never answered with a word the dictionary says not to suggest. Ubuntu's `en_US.aff` has `NOSUGGEST !` and marks offensive words with it; right-clicking “Thiss” offered “Shits” (dsky-fbso.24). Hunspell's `SuggestMgr::checkword` skips these words; spellbook's n-gram pass (`ngram.rs`) already did. |

`hunspell::tests::a_nosuggest_word_is_never_guessed` in `crates/app` checks it (`cargo test -p
dostoevsky nosuggest`; it runs on the Mac too).

## Upstream

Not yet sent. The pull request for <https://github.com/helix-editor/spellbook>:

> **Don't suggest words flagged NOSUGGEST from the edit-based suggestions**
>
> `Suggester::add_suggestion_if_correct` rejects forbidden words and (with `FORBIDWARN`) warn
> words, but not words carrying `NOSUGGEST`. Hunspell rejects those in
> `SuggestMgr::checkword` (`if (rv && rv->astr && (TESTAFF(rv->astr, forbiddenword, rv->alen) ||
> TESTAFF(rv->astr, nosuggest, rv->alen) || …)) rv = NULL;`), and spellbook's own n-gram
> suggester already skips them (`ngram.rs`). So with the `en_US` dictionary from Debian/Ubuntu
> (`NOSUGGEST !`, `shit/SM!`), `suggest("Thiss")` gives `Hiss, Thess, T hiss, Shits, This,
> Thins` where `hunspell -d en_US` gives the same list without `Shits`.
>
> The fix is one check after the `forbid_warn` one:
>
> ```rust
> if has_flag!(flags, self.checker.aff.options.no_suggest_flag) {
>     return false;
> }
> ```
>
> plus a test: an `.aff` with `NOSUGGEST !` and a `.dic` with a `!`-flagged word one edit away
> from the misspelling, asserting it isn't among the suggestions.

## Upgrading

When a spellbook release has this check, remove this folder and its `[patch.crates-io]` entry.
To carry the patch onto a newer release instead, copy its `src/`, `Cargo.toml` (drop the
`[[example]]`, `[[test]]`, `[[bench]]` and dev-dependency sections), `LICENSE` and `README.md`
here, apply the change above (keep this file), and run the test.
