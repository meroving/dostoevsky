//! The offer to join the desktop (dsky-fbso.27, mockup linux-desktop I1): 10 s after a launch from
//! an AppImage the desktop doesn't know, the foot line *Add Dostoevsky to your apps · Add · Not Now*,
//! never over a status or while typing. Not Now asks again at the next launch; a second one retires
//! it (`Prefs::linux_add_declined`). Preferences → General → *In the app menu* adds or removes at any
//! time, and shows only when running from an AppImage.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::*;
use l10n::tr;

use super::{add, added, follow, integrated, refresh, remove, Dirs, XdgMime};
use crate::prefs::Prefs;
use crate::theme::{self, c};

/// When the line comes: with the update check, after the window.
const DELAY: Duration = Duration::from_secs(10);
/// Two Not Nows and it doesn't ask again.
pub const DECLINES: u8 = 2;

struct Offer {
    appimage: PathBuf,
    dirs: Dirs,
    due: bool,
    dismissed: bool,
}

impl Global for Offer {}

#[cfg(test)]
thread_local! {
    /// Tests run "from an AppImage" in a scratch home.
    pub static PRETEND: std::cell::RefCell<Option<(PathBuf, Dirs)>> = const { std::cell::RefCell::new(None) };
}

/// The AppImage this runs from and the desktop's folders; only on Linux.
fn here() -> Option<(PathBuf, Dirs)> {
    #[cfg(test)]
    return PRETEND.with(|p| p.borrow().clone());
    #[allow(unreachable_code)]
    if !cfg!(target_os = "linux") || crate::scripted() {
        return None;
    }
    let p = PathBuf::from(std::env::var_os("APPIMAGE")?);
    (p.is_absolute() && p.is_file()).then_some(())?;
    Some((p, Dirs::system()?))
}

/// At launch: from an AppImage, the line is due 10 s in unless the desktop knows it already or the
/// writer said Not Now twice.
pub fn launched(cx: &mut App) {
    let Some((appimage, dirs)) = here() else { return };
    if follow(&appimage, &dirs) {
        refresh(&dirs);
    }
    cx.set_global(Offer { appimage, dirs, due: false, dismissed: false });
    cx.spawn(async move |cx| {
        cx.background_executor().timer(DELAY).await;
        cx.update(|cx| {
            let asks = Prefs::get(cx).linux_add_declined < DECLINES;
            let Some(o) = cx.try_global::<Offer>() else { return };
            if asks && !integrated(&o.appimage, &o.dirs) {
                cx.global_mut::<Offer>().due = true;
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// Add: moves the file to `~/Applications` if it can, writes the entry, says what it did.
pub fn add_now(cx: &mut App) {
    let Some(o) = cx.try_global::<Offer>() else { return };
    let (appimage, dirs) = (o.appimage.clone(), o.dirs.clone());
    let msg = match add(&appimage, &dirs, &mut XdgMime) {
        Ok(a) => {
            refresh(&dirs);
            let o = cx.global_mut::<Offer>();
            o.dismissed = true;
            o.appimage = a.appimage.clone();
            if a.moved {
                #[cfg(feature = "updates")]
                crate::updates::moved_to(a.appimage.clone(), cx);
                tr!("Added to your apps · moved to {folder}", folder = "~/Applications")
            } else {
                tr!("Added to your apps").to_string()
            }
        }
        Err(e) => {
            eprintln!("dostoevsky: add to the app menu: {e}");
            tr!("Couldn't add Dostoevsky to your apps").to_string()
        }
    };
    status(msg, cx);
    cx.refresh_windows();
}

fn not_now(cx: &mut App) {
    if cx.has_global::<Offer>() {
        cx.global_mut::<Offer>().dismissed = true;
    }
    crate::sheets::set_prefs(cx, |p| p.linux_add_declined = p.linux_add_declined.saturating_add(1));
}

fn status(msg: String, cx: &mut App) {
    let all = crate::workspaces(cx);
    let active = cx.active_window();
    if let Some((_, ws)) = all.iter().find(|(h, _)| Some(*h) == active).or(all.first()).cloned() {
        // As long as an export's line: it says where the file went.
        ws.update(cx, |ws, cx| ws.flash_status_for(msg, 6000, cx));
    }
}

fn link(id: &'static str, label: &'static str, on_click: impl Fn(&mut App) + 'static) -> AnyElement {
    div()
        .id(id)
        .role(Role::Link)
        .aria_label(label)
        .cursor_pointer()
        .text_color(c(theme::accent()))
        .hover(|d| d.underline())
        .child(label)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| on_click(cx))
        .test_support()
        .into_any_element()
}

/// The foot line, when it's due.
pub fn line(cx: &App) -> Option<AnyElement> {
    let o = cx.try_global::<Offer>()?;
    if !o.due || o.dismissed {
        return None;
    }
    Some(
        div()
            .flex()
            .gap(px(12.))
            .child(tr!("Add Dostoevsky to your apps"))
            .child(link("desktop-add", tr!("Add"), add_now))
            .child(link("desktop-not-now", tr!("Not Now"), not_now))
            .into_any_element(),
    )
}

/// Preferences → General's switch: whether the app's own entry is there; `None` when not running
/// from an AppImage (a build, a distribution's package).
pub fn in_menu(cx: &App) -> Option<bool> {
    let o = cx.try_global::<Offer>()?;
    Some(added(&o.dirs))
}

pub fn set_in_menu(cx: &mut App, on: bool) {
    if on {
        return add_now(cx);
    }
    if let Some(o) = cx.try_global::<Offer>() {
        remove(&o.dirs);
        refresh(&o.dirs);
    }
    cx.refresh_windows();
}
