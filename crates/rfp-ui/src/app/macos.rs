//! AppKit window integration for macOS, the counterpart of the X11 helpers.
#![allow(
    unsafe_code,
    reason = "AppKit and Quartz are reached through their C and Objective-C interfaces"
)]

pub(super) mod input;

use gpui::{App, KeyBinding, Menu, MenuItem, Window, actions};
use objc2::rc::Retained;
use objc2_app_kit::{NSFloatingWindowLevel, NSNormalWindowLevel, NSView, NSWindow};
use objc2_foundation::NSSize;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The AppKit window behind a GPUI window.
pub(super) fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    // SAFETY: GPUI hands out the content view of a live window; the view
    // outlives this call, and retaining its window keeps that alive too.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    view.window()
}

/// Keeps the window above the windows of other applications, or stops.
pub(super) fn keep_above(window: &NSWindow, enabled: bool) {
    window.setLevel(if enabled {
        NSFloatingWindowLevel
    } else {
        NSNormalWindowLevel
    });
}

/// Fixes the content width, as the compact interface's X11 size hints do, or
/// lets the window resize freely down to `min_width`. Sizes are in points.
pub(super) fn resize_policy(window: &NSWindow, width: f64, min_width: f64, enabled: bool) {
    let min_height = window.contentMinSize().height.max(1.0);
    if enabled {
        window.setContentMinSize(NSSize::new(min_width, min_height));
        window.setContentMaxSize(NSSize::new(f64::MAX, f64::MAX));
    } else {
        window.setContentMinSize(NSSize::new(width, min_height));
        window.setContentMaxSize(NSSize::new(width, f64::MAX));
    }
}

/// Where the close, minimize and zoom buttons sit, centered in the title bar
/// of the given interface: the mixer's bar is 44 px tall, the classic one 33.
pub(crate) fn traffic_lights(modern: bool) -> gpui::Point<gpui::Pixels> {
    if modern {
        gpui::point(gpui::px(14.0), gpui::px(15.0))
    } else {
        gpui::point(gpui::px(9.0), gpui::px(9.0))
    }
}

actions!(rustyfunplayer, [Quit, Hide, HideOthers, ShowAll]);

/// The application menu every Mac app has, with its standard shortcuts.
pub(crate) fn install_app_menu(cx: &mut App) {
    let tr = crate::i18n::tr();
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
    ]);
    cx.set_menus([Menu {
        name: crate::APP_NAME.into(),
        items: vec![
            MenuItem::action(tr.msg_macos_menu_hide(), Hide),
            MenuItem::action(tr.msg_macos_menu_hide_others(), HideOthers),
            MenuItem::action(tr.msg_macos_menu_show_all(), ShowAll),
            MenuItem::separator(),
            MenuItem::action(tr.msg_macos_menu_quit(), Quit),
        ],
        disabled: false,
    }]);
}
