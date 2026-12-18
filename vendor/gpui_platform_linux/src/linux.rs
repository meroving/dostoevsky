mod dispatcher;
mod display_connection;
mod headless;
mod keyboard;
mod platform;
#[cfg(any(feature = "wayland", feature = "x11"))]
mod power;
mod system_notifications;
#[cfg(any(feature = "wayland", feature = "x11"))]
mod text_system;
#[cfg(feature = "wayland")]
mod wayland;
#[cfg(feature = "x11")]
mod x11;

#[cfg(any(feature = "wayland", feature = "x11"))]
mod xdg_desktop_portal;

pub use dispatcher::*;

// dostoevsky patch (dsky-67pw.3): the activation token of another process that asked this one to
// show a window, for the next `activate()`.
static HANDED_ACTIVATION_TOKEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// dostoevsky patch (dsky-67pw.3): hands this process the activation token another process was
/// launched with (`XDG_ACTIVATION_TOKEN`, or `DESKTOP_STARTUP_ID` on X11), when that process asks
/// this one to show a window instead of showing its own. The next window `activate()` uses it: on
/// Wayland it activates the window with that token rather than asking for one of its own, which a
/// compositor refuses to an app that isn't in front; on X11 the startup ID's `_TIME` is the
/// `_NET_ACTIVE_WINDOW` request's timestamp. A token is used once.
pub fn hand_activation_token(token: String) {
    if let Ok(mut handed) = HANDED_ACTIVATION_TOKEN.lock() {
        *handed = Some(token).filter(|t| !t.is_empty());
    }
}

// dostoevsky patch (dsky-67pw.3).
#[allow(dead_code)]
pub(crate) fn take_handed_activation_token() -> Option<String> {
    HANDED_ACTIVATION_TOKEN.lock().ok().and_then(|mut handed| handed.take())
}

// dostoevsky patch (dsky-67pw.3): the X server time in a startup ID (`…_TIME1234`).
#[allow(dead_code)]
pub(crate) fn startup_id_time(id: &str) -> Option<u32> {
    id.rfind("_TIME").and_then(|at| id[at + 5..].parse().ok())
}

pub(crate) use display_connection::{Backend, DisplayConnection, select_backend};
pub(crate) use headless::*;
pub(crate) use keyboard::*;
pub(crate) use platform::*;
#[cfg(any(feature = "wayland", feature = "x11"))]
pub(crate) use text_system::*;
#[cfg(feature = "wayland")]
pub(crate) use wayland::*;
#[cfg(feature = "x11")]
pub(crate) use x11::*;

use std::rc::Rc;

use gpui::WindowingModes;

/// Returns the default platform implementation for the current OS.
///
/// A windowed platform connects to the display server the process environment names, or starts
/// headless when it names none, and can switch between those modes later. A headless platform
/// stays headless.
pub fn current_platform(headless: bool) -> Rc<dyn gpui::Platform> {
    if headless || std::env::var_os("GPUI_HEADLESS").is_some() {
        linux_platform(WindowingModes::HEADLESS)
    } else {
        linux_platform(WindowingModes::all())
    }
}

/// Returns a platform that may switch among `allowed_modes`.
///
/// It starts windowed in the process's own environment, or headless if that names no allowed
/// display server. Set another initial mode with [`gpui::Application::with_windowing`].
pub fn linux_platform(allowed_modes: WindowingModes) -> Rc<dyn gpui::Platform> {
    Rc::new(LinuxPlatform::new(allowed_modes))
}

// dostoevsky patch (dsky-67pw.3).
#[cfg(test)]
mod handed_token_tests {
    #[test]
    fn a_handed_token_is_used_once() {
        super::hand_activation_token("nautilus-2-host-dostoevsky-0_TIME5021".into());
        let id = super::take_handed_activation_token().unwrap();
        assert_eq!(super::startup_id_time(&id), Some(5021));
        assert_eq!(super::take_handed_activation_token(), None);
        assert_eq!(super::startup_id_time("0d7d3f1e-wayland-token"), None);
        super::hand_activation_token(String::new());
        assert_eq!(super::take_handed_activation_token(), None, "an empty one is none");
    }
}
