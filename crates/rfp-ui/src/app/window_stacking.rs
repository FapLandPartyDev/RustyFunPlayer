use gpui::Window;

#[derive(Debug)]
pub(super) struct WindowStacking {
    pub always_on_top: bool,
    #[cfg(target_os = "linux")]
    x11_window: Option<u32>,
    #[cfg(target_os = "macos")]
    ns_window: Option<objc2::rc::Retained<objc2_app_kit::NSWindow>>,
}

impl WindowStacking {
    pub fn new(window: &Window, always_on_top: bool) -> Self {
        #[cfg(target_os = "linux")]
        let x11_window = super::x11::window_id(window);
        #[cfg(target_os = "linux")]
        if always_on_top && let Some(id) = x11_window {
            window.on_next_frame(move |_, _| {
                if let Err(error) = super::x11::keep_above(id, true) {
                    eprintln!("Cannot restore Always on top: {error}");
                }
            });
        }
        #[cfg(target_os = "macos")]
        let ns_window = super::macos::ns_window(window);
        #[cfg(target_os = "macos")]
        if always_on_top && let Some(ns_window) = &ns_window {
            super::macos::keep_above(ns_window, true);
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = window;
        Self {
            always_on_top,
            #[cfg(target_os = "linux")]
            x11_window,
            #[cfg(target_os = "macos")]
            ns_window,
        }
    }

    pub fn supported(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.x11_window.is_some()
        }
        #[cfg(target_os = "macos")]
        {
            self.ns_window.is_some()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        false
    }

    pub fn set(&mut self, enabled: bool) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        {
            let id = self
                .x11_window
                .ok_or_else(|| crate::i18n::tr().msg_app_window_stacking_desktop())?;
            super::x11::keep_above(id, enabled).map_err(|error| error.to_string())?;
            self.always_on_top = enabled;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            let ns_window = self
                .ns_window
                .as_ref()
                .ok_or_else(|| crate::i18n::tr().msg_app_window_stacking_desktop())?;
            super::macos::keep_above(ns_window, enabled);
            self.always_on_top = enabled;
            Ok(())
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = enabled;
            Err(crate::i18n::tr().msg_app_window_stacking_desktop())
        }
    }
}
