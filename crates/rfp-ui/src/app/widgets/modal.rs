//! Dialogs that look and move alike in every window and interface.

use gpui::{App, Window};
use gpui_component::{
    WindowExt,
    dialog::{AlertDialog, Dialog, DialogEntrance},
};

/// Opens dialogs with the application's shared presentation: each one fades
/// in while settling the last few pixels into place, and leaves the same
/// way. The modern interface draws every dialog as a Material 3 dialog.
///
/// A builder may still choose another entrance; it is applied first.
pub(in crate::app) trait Modal {
    fn open_modal<F>(&mut self, cx: &mut App, build: F)
    where
        F: Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static;

    fn open_alert_modal<F>(&mut self, cx: &mut App, build: F)
    where
        F: Fn(AlertDialog, &mut Window, &mut App) -> AlertDialog + 'static;
}

impl Modal for Window {
    fn open_modal<F>(&mut self, cx: &mut App, build: F)
    where
        F: Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static,
    {
        self.open_dialog(cx, move |dialog, window, cx| {
            let dialog = surface(dialog.entrance(DialogEntrance::FadeSlide), cx);
            build(dialog, window, cx)
        });
    }

    fn open_alert_modal<F>(&mut self, cx: &mut App, build: F)
    where
        F: Fn(AlertDialog, &mut Window, &mut App) -> AlertDialog + 'static,
    {
        self.open_alert_dialog(cx, move |dialog, window, cx| {
            let dialog = surface(dialog.entrance(DialogEntrance::FadeSlide), cx);
            build(dialog, window, cx)
        });
    }
}

fn surface<D: gpui::Styled>(dialog: D, cx: &App) -> D {
    if crate::app::ui::Interface::modern(cx) {
        crate::app::ui::plugins::surface(dialog, cx)
    } else {
        dialog
    }
}
