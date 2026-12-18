# gpui_platform_linux 0.3.0, patched

A copy of [`gpui_platform_linux` 0.3.0](https://crates.io/crates/gpui_platform_linux)
(Apache-2.0, `LICENSE-APACHE`), used through `[patch.crates-io]` in the workspace
`Cargo.toml`. It is the crate as published with one addition: a window can come forward with
another process's activation token.

As published, `activate()` asks the compositor for a token of its own, which GNOME and KDE
refuse to an app that isn't in front, so a file opened from Files in the running app
(`crates/app/src/instance.rs` hands it over) left its window behind, with only "Dostoevsky is
ready" shown (dsky-67pw.3). Upstream reads `XDG_ACTIVATION_TOKEN` for the first window, but
has no way to hand a token received from another process to the next `activate()`.

Each change is marked `dostoevsky patch` in `src/gpui_platform_linux.rs`, `src/linux.rs`,
`src/linux/wayland/window.rs` and `src/linux/x11/window.rs`.

| Was | Now | What changes |
|---|---|---|
| — | `hand_activation_token(token)` keeps a token for the next `activate()`, once | The app passes the token the later launch was started with (`XDG_ACTIVATION_TOKEN`, else `DESKTOP_STARTUP_ID`). |
| Wayland `activate()` requests a token with the last mouse press's serial | with a handed token, `xdg_activation_v1.activate(token, surface)` | The window comes forward and takes focus, as the launcher meant. |
| X11 `activate()` sends `_NET_ACTIVE_WINDOW` with `CurrentTime` | with a handed startup ID, its `_TIME` | The window manager's focus stealing prevention sees the launch's time. |

`linux::handed_token_tests` checks the token is used once and the startup ID's time is read:
`cargo test -p gpui_platform_linux handed_token` (the crate isn't a workspace member, so
`cargo test --workspace` doesn't run it; Linux only).

## Upgrading GPUI

When `gpui-kit` moves to a newer `gpui`, bring its `gpui_platform_linux` source into a
folder under `target/`, apply the changes above to this folder (keep this file), bump the
version in its `Cargo.toml`, and run the test above. If upstream takes another process's
activation token itself, remove the folder and the `[patch.crates-io]` entry instead.
