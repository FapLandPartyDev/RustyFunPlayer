//! Restore the main window's last visible position where placement is supported.

use gpui::{Bounds, Pixels, Point, Window, WindowBounds, point, px};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct WindowLocation {
    pub remember: bool,
    origin: Option<[f32; 2]>,
}

impl WindowLocation {
    pub(in crate::app) fn from_saved(remember: bool, origin: Option<[f32; 2]>) -> Self {
        Self {
            remember,
            origin: origin
                .filter(|origin| remember && origin.iter().all(|value| value.is_finite())),
        }
    }

    pub fn restore(
        self,
        centered: Bounds<Pixels>,
        displays: impl IntoIterator<Item = Bounds<Pixels>>,
    ) -> Option<Point<Pixels>> {
        let [x, y] = self.origin.filter(|_| self.remember)?;
        let origin = point(px(x), px(y));
        let display = displays.into_iter().find(|display| {
            origin.x >= display.left()
                && origin.x < display.right()
                && origin.y >= display.top()
                && origin.y < display.bottom()
        })?;
        Some(point(
            origin
                .x
                .min(display.right() - centered.size.width)
                .max(display.left()),
            origin
                .y
                .min(display.bottom() - centered.size.height)
                .max(display.top()),
        ))
    }

    pub fn observe(&mut self, window: &Window) {
        if Self::supported(window)
            && let WindowBounds::Windowed(bounds) = window.window_bounds()
        {
            let x = f32::from(bounds.origin.x);
            let y = f32::from(bounds.origin.y);
            if x.is_finite() && y.is_finite() {
                self.origin = Some([x, y]);
            }
        }
    }

    pub fn saved(mut self) -> Self {
        if !self.remember {
            self.origin = None;
        }
        self
    }

    pub fn supported(window: &Window) -> bool {
        #[cfg(target_os = "linux")]
        {
            super::x11::window_id(window).is_some()
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = window;
            true
        }
    }

    #[cfg(target_os = "linux")]
    pub fn request_x11_restore(window: &Window, origin: Point<Pixels>) {
        let Some(id) = super::x11::window_id(window) else {
            return;
        };
        // A reparenting window manager may override the initial CreateWindow
        // origin. Send the saved client position once the window is mapped.
        let scale = window.scale_factor();
        window.on_next_frame(move |_, _| {
            let x = (f32::from(origin.x) * scale).round() as i32;
            let y = (f32::from(origin.y) * scale).round() as i32;
            if let Err(error) = super::x11::move_window(id, x, y) {
                eprintln!("Cannot restore the X11 window position: {error}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn saved_origin_is_bounded_and_a_missing_monitor_centers_the_window() {
        let centered = Bounds::new(point(px(340.0), px(308.0)), size(px(600.0), px(408.0)));
        let primary = Bounds::new(point(px(0.0), px(0.0)), size(px(1280.0), px(1024.0)));
        let location = WindowLocation {
            remember: true,
            origin: Some([1200.0, 650.0]),
        };
        assert_eq!(
            location.restore(centered, [primary]),
            Some(point(px(680.0), px(616.0)))
        );
        let location = WindowLocation {
            origin: Some([-1200.0, 650.0]),
            ..location
        };
        assert_eq!(location.restore(centered, [primary]), None);
        let location = WindowLocation {
            remember: false,
            ..location
        };
        assert_eq!(location.saved().origin, None);
        assert_eq!(location.restore(centered, [primary]), None);
    }
}
