use gpui::{Pixels, Size, Window, px, size};

pub(crate) const MIN_SIZE: Size<Pixels> = size(px(360.0), px(300.0));

pub(super) fn content_width(window: &Window) -> Pixels {
    let pads = gpui_component::window_paddings(window);
    window.viewport_size().width - pads.left - pads.right
}

pub(crate) fn is_wayland(window: &Window) -> bool {
    #[cfg(target_os = "linux")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        HasWindowHandle::window_handle(window)
            .is_ok_and(|handle| matches!(handle.as_raw(), RawWindowHandle::Wayland(_)))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        false
    }
}

/// The compact dimensions describe the visible frame. Wayland's GPUI
/// viewport also reserves space for the client-drawn shadow.
pub(crate) fn outer_size(window: &Window, visible: Size<Pixels>) -> Size<Pixels> {
    if is_wayland(window) {
        let pads = gpui_component::window_paddings(window);
        return gpui::size(
            visible.width + pads.left + pads.right,
            visible.height + pads.top + pads.bottom,
        );
    }
    visible
}

#[derive(Debug)]
pub(super) struct WindowResize {
    pub enabled: bool,
    pub height: Option<f32>,
    #[cfg(target_os = "linux")]
    x11_id: Option<u32>,
    #[cfg(target_os = "macos")]
    ns_window: Option<objc2::rc::Retained<objc2_app_kit::NSWindow>>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    applied: Option<(i32, bool)>,
}

impl WindowResize {
    pub fn new(window: &Window, enabled: bool, height: Option<f32>) -> Self {
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = window;
        Self {
            enabled,
            height,
            #[cfg(target_os = "linux")]
            x11_id: super::x11::window_id(window),
            #[cfg(target_os = "macos")]
            ns_window: super::macos::ns_window(window),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            applied: None,
        }
    }

    pub fn supported(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.x11_id.is_some()
        }
        #[cfg(target_os = "macos")]
        {
            self.ns_window.is_some()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        false
    }

    pub fn observe(&mut self, window: &Window) {
        if self.enabled && self.supported() && !window.is_fullscreen() && !window.is_maximized() {
            self.height = Some(f32::from(window.viewport_size().height));
        }
    }

    /// Lets the window resize freely, as the modern interface does.
    pub fn release(&mut self, window: &Window) -> Result<(), String> {
        let enabled = std::mem::replace(&mut self.enabled, true);
        // A resizable window's policy does not depend on its width.
        let result = self.apply(window, MIN_SIZE.width);
        self.enabled = enabled;
        result
    }

    pub fn apply(&mut self, window: &Window, width: Pixels) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        if let Some(ns_window) = &self.ns_window {
            let policy = ((f32::from(width) * 64.0).round() as i32, self.enabled);
            if self.applied != Some(policy) {
                super::macos::resize_policy(
                    ns_window,
                    f64::from(f32::from(width)),
                    f64::from(f32::from(MIN_SIZE.width)),
                    self.enabled,
                );
                self.applied = Some(policy);
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(id) = self.x11_id {
            let pixels = (f32::from(width) * window.scale_factor()).round() as i32;
            let policy = (pixels, self.enabled);
            if self.applied != Some(policy) {
                let min_width = (f32::from(MIN_SIZE.width) * window.scale_factor()).round() as i32;
                super::x11::resize_policy(id, pixels, min_width, self.enabled)
                    .map_err(|error| error.to_string())?;
                self.applied = Some(policy);
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = window;
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = width;
        Ok(())
    }
}
