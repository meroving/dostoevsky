# gpui_platform_macos 0.3.0, patched

A copy of [`gpui_platform_macos` 0.3.0](https://crates.io/crates/gpui_platform_macos) (Apache-2.0,
`LICENSE-APACHE`), the macOS platform backend of Zed's GPUI, used through `[patch.crates-io]` in
the workspace `Cargo.toml`. It is the crate as published with its private AppKit API taken out,
because Apple's binary checks reject apps that name private selectors (dsky-a8n.19). Each change
is marked `dostoevsky patch` in `src/window.rs`, `src/display_link.rs` and `src/platform.rs`.

The private selector names below appear only as documentation of what was removed; none is left
in `src/`:

    grep -rn '_opaqueRectForWindowMoveWhenInTitlebar\|_windowRestorationOptions\|_zoomFill\|_windowResize' src

| Was | Now | What changes |
|---|---|---|
| `GPUIView` overrides `_opaqueRectForWindowMoveWhenInTitlebar` | no override | Nothing for Dostoevsky: the override only mattered for windows with `app_owns_titlebar_drag`, which Dostoevsky doesn't set (the header moves and zooms the window itself). For such windows AppKit would drag from the titlebar again. |
| `GPUIWindowStateKeyedUnarchiver` overrides `_windowRestorationOptions`, makes a `NSWindowRestorationOptions` | plain `NSKeyedUnarchiver` subclass | `Window::restore_native_window_state` no longer puts a window back on its Space on macOS 15+. Dostoevsky doesn't call it. |
| titlebar double-click "Fill" sends `_zoomFill:` | `zoom:` | Fill ignores "Tiled windows have margins". Dostoevsky's header calls `zoom_window()` itself. |
| `setWindowsMenu:` for the menu named exactly `Window` | also for `l10n::tr("Window")` | The Window menu keeps macOS's window list when the menus are translated (dsky-44a). Not about private API: `Cargo.toml` adds a path dependency on `../../crates/l10n` for it. |
| `CursorStyle::ResizeUpLeftDownRight` / `ResizeUpRightDownLeft` use `_windowResize…Cursor` | `+[NSCursor frameResizeCursorFromPosition:inDirections:]` (public, macOS 15+), the arrow before | Dostoevsky never asks for these cursors. |

One more change is not about private API. A window draws only on its display link's ticks, and
the link stops while the window is covered. A window once stayed frozen after coming back to the
front: it handled keys, menus and clicks but drew none of it (Preferences seemed not to open)
until it was resized. On macOS 14+ frames come from the view's `CADisplayLink`
(`FrameSource::View`) and `DisplayLinkFrames::wake` already resumes a paused link. Earlier
systems use the `CVDisplayLink` registry (`FrameSource::DisplayLink`), whose waker was `None`:
`MacWindow::frame_waker` now returns one for that path too. It starts the link if the window is
visible and the link isn't running, or has had no tick for 250 ms (`last_step`, set by
`start_display_link` and every `step`, with `WindowFrameSource::is_running`). `GPUI_FRAME_LOG=1`
prints each time it had to.

Also: the now-unread `app_owns_titlebar_drag` field is `#[allow(dead_code)]`. The old
gpui-pre-macos copy also had to allow `[lints.rust.deprecated]` in `Cargo.toml` (from the
registry its warnings were capped; as a path dependency they showed). This crate marks its few
deprecated uses locally with `#[expect(deprecated)]` / `#[allow(deprecated)]`, and its manifest
already allows `unexpected_cfgs`, so no `deprecated` lint entry was added here.

`scripts/check_private_api.sh target/release/dostoevsky` (run from the workspace root) fails if a
private selector is back in the binary; the release workflow runs it on the signed universal app.
Its message still names the older `vendor/gpui-pre-macos` folder, but the check itself is on the
binary.

## Building and testing

The crate is macOS-only (`#![cfg(target_os = "macos")]`), so it cannot be compiled or tested on a
Linux host. On a Mac:

```bash
cargo check -p gpui_platform_macos
cargo clippy -p gpui_platform_macos --all-targets -- -D warnings
cargo run -p dostoevsky
```

Then, by hand:

- double-click the titlebar with System Settings' "Double-click a window's title bar to" set to
  Fill: the window fills (the release check covers the selector);
- switch the app language and check the Window menu still lists the open windows;
- hover a window corner that resizes both ways: the frame-resize cursor on macOS 15+, the arrow
  on older systems;
- cover the window with another app and bring it back: it redraws at once. On pre-14 macOS,
  `GPUI_FRAME_LOG=1 cargo run -p dostoevsky` prints `gpui_platform_macos: woke a window: …`
  whenever the waker had to restart the link.

For a release build: `scripts/check_private_api.sh target/release/dostoevsky`.

## Upgrading GPUI

When `gpui-kit` moves to a newer GPUI, bring its `gpui_platform_macos` source into
`vendor/gpui_platform_macos`, apply the changes above (keep this file), and run
`scripts/check_private_api.sh` on a release build. If upstream has dropped the private calls,
remove the folder and the `[patch.crates-io]` entry instead.
