# What's new

The note the first window shows once after an update (`crates/app/src/whats_new.rs`). Each
version with something to say has a folder named for it (`1.2.0/`), with one file per UI language
(`en.md`, `de.md`, `es.md`, `fr.md`, `it.md`, `pt-BR.md`, `ru.md`). The files are compiled into
the app, so a version's folder must have all seven. A patch with nothing to say has no folder and
shows no note.

Each line that starts with `- ` is one line of the note; anything else is ignored. Two to five
lines, each one sentence or two, short enough for the card (110 characters at most). A line that
starts with `[mac]` or `[windows]` shows only on that system, and one with `[appstore]` only in
the App Store build. Every language has the same lines
in the same order, with the same `[mac]` and `[windows]` marks; the tests check that.

```text
- [mac] On German, French and other keyboards, shortcuts sit where macOS's own menus put them.
- Right-click a recent file or folder to remove it from the list. It stays where it is on disk.
```

A new version's folder also goes into `NOTES` in `whats_new.rs`: `note!("1.3.0")`.
