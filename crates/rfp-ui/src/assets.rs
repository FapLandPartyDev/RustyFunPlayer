use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

#[derive(Debug)]
pub struct Assets;

/// Private namespace prevents installed Roboto versions from shadowing the
/// embedded faces. Only their SFNT names and checksums have changed.
pub const FONT_FAMILY: &str = "MFP Roboto";

const SVG_ASSETS: &[(&str, &[u8])] = &[
    (
        "rfp/alpha-t-box-outline.svg",
        include_bytes!("../../../assets/icons/alpha-t-box-outline.svg"),
    ),
    (
        "rfp/keyboard-outline.svg",
        include_bytes!("../../../assets/icons/keyboard-outline.svg"),
    ),
    (
        "rfp/microsoft-xbox-controller.svg",
        include_bytes!("../../../assets/icons/microsoft-xbox-controller.svg"),
    ),
    (
        "rfp/mouse.svg",
        include_bytes!("../../../assets/icons/mouse.svg"),
    ),
    (
        "rfp/mouse-move-vertical.svg",
        include_bytes!("../../../assets/icons/mouse-move-vertical.svg"),
    ),
    (
        "rfp/motion.svg",
        include_bytes!("../../../assets/icons/motion.svg"),
    ),
    (
        "rfp/motion-pause-outline.svg",
        include_bytes!("../../../assets/icons/motion-pause-outline.svg"),
    ),
    (
        "rfp/toggle-switch-off-outline.svg",
        include_bytes!("../../../assets/icons/toggle-switch-off-outline.svg"),
    ),
    (
        "rfp/transfer-right.svg",
        include_bytes!("../../../assets/icons/transfer-right.svg"),
    ),
    (
        "rfp/power-plug-off.svg",
        include_bytes!("../../../assets/icons/power-plug-off.svg"),
    ),
    (
        "rfp/magnify-scan.svg",
        include_bytes!("../../../assets/icons/magnify-scan.svg"),
    ),
    (
        "rfp/refresh.svg",
        include_bytes!("../../../assets/icons/refresh.svg"),
    ),
    (
        "rfp/trash-can-outline.svg",
        include_bytes!("../../../assets/icons/trash-can-outline.svg"),
    ),
    // Lucide (ISC), from the vendored GPUI Kit catalog: the mixer interface
    // needs a plugins glyph distinct from the output plug, and a back arrow
    // for pages in its side sheet, and a pencil to rename sources.
    (
        "rfp/pencil.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/pencil.svg"),
    ),
    (
        "rfp/puzzle.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/puzzle.svg"),
    ),
    (
        "rfp/house.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/house.svg"),
    ),
    (
        "rfp/repeat.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/repeat.svg"),
    ),
    (
        "rfp/arrow-left.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/arrow-left.svg"),
    ),
    (
        "rfp/broom.svg",
        include_bytes!("../../../assets/icons/broom.svg"),
    ),
    (
        "rfp/skip-previous.svg",
        include_bytes!("../../../assets/icons/skip-previous.svg"),
    ),
    (
        "rfp/skip-next.svg",
        include_bytes!("../../../assets/icons/skip-next.svg"),
    ),
    (
        "rfp/inbox-arrow-down.svg",
        include_bytes!("../../../assets/icons/inbox-arrow-down.svg"),
    ),
    (
        "rfp/shuffle-variant.svg",
        include_bytes!("../../../assets/icons/shuffle-variant.svg"),
    ),
    (
        "rfp/file-multiple-outline.svg",
        include_bytes!("../../../assets/icons/file-multiple-outline.svg"),
    ),
    (
        "rfp/database-outline.svg",
        include_bytes!("../../../assets/icons/database-outline.svg"),
    ),
    (
        "rfp/github.svg",
        include_bytes!("../../../assets/icons/github.svg"),
    ),
    (
        "rfp/patreon.svg",
        include_bytes!("../../../assets/icons/patreon.svg"),
    ),
    (
        "rfp/file-document.svg",
        include_bytes!("../../../assets/icons/file-document.svg"),
    ),
    (
        "rfp/help-circle-outline.svg",
        include_bytes!("../../../assets/icons/help-circle-outline.svg"),
    ),
    (
        "charts/smart-limit-output.svg",
        include_bytes!("../../../assets/fonts/smart-limit-output.svg"),
    ),
    (
        "rfp/help.svg",
        include_bytes!("../../../assets/icons/help.svg"),
    ),
    (
        "rfp/car-speed-limiter.svg",
        include_bytes!("../../../assets/icons/car-speed-limiter.svg"),
    ),
    (
        "rfp/chart-sankey-variant.svg",
        include_bytes!("../../../assets/icons/chart-sankey-variant.svg"),
    ),
    (
        "rfp/chart-bell-curve.svg",
        include_bytes!("../../../assets/icons/chart-bell-curve.svg"),
    ),
    (
        "rfp/motion-play-outline.svg",
        include_bytes!("../../../assets/icons/motion-play-outline.svg"),
    ),
    (
        "rfp/auto-start.svg",
        include_bytes!("../../../assets/icons/auto-start.svg"),
    ),
    (
        "rfp/home.svg",
        include_bytes!("../../../assets/icons/home.svg"),
    ),
    (
        "rfp/flip-vertical.svg",
        include_bytes!("../../../assets/icons/flip-vertical.svg"),
    ),
    (
        "rfp/circle.svg",
        include_bytes!("../../../assets/icons/circle.svg"),
    ),
    (
        "rfp/play.svg",
        include_bytes!("../../../assets/icons/play.svg"),
    ),
    (
        "rfp/fast-forward.svg",
        include_bytes!("../../../assets/icons/fast-forward.svg"),
    ),
    (
        "rfp/skip-forward.svg",
        include_bytes!("../../../assets/icons/skip-forward.svg"),
    ),
    (
        "rfp/contain.svg",
        include_bytes!("../../../assets/icons/contain.svg"),
    ),
    (
        "rfp/contain-start.svg",
        include_bytes!("../../../assets/icons/contain-start.svg"),
    ),
    (
        "rfp/contain-end.svg",
        include_bytes!("../../../assets/icons/contain-end.svg"),
    ),
    (
        "rfp/sync-reason-list.svg",
        include_bytes!("../../../assets/icons/sync-reason-list.svg"),
    ),
    (
        "rfp/sync-reason-clipboard.svg",
        include_bytes!("../../../assets/icons/sync-reason-clipboard.svg"),
    ),
    (
        "rfp/stop.svg",
        include_bytes!("../../../assets/icons/stop.svg"),
    ),
    (
        "rfp/pause.svg",
        include_bytes!("../../../assets/icons/pause.svg"),
    ),
    (
        "rfp/cog.svg",
        include_bytes!("../../../assets/icons/cog.svg"),
    ),
    (
        "rfp/input.svg",
        include_bytes!("../../../assets/icons/input.svg"),
    ),
    (
        "rfp/delete.svg",
        include_bytes!("../../../assets/icons/delete.svg"),
    ),
    (
        "rfp/arrow-up.svg",
        include_bytes!("../../../assets/icons/arrow-up.svg"),
    ),
    (
        "rfp/arrow-down.svg",
        include_bytes!("../../../assets/icons/arrow-down.svg"),
    ),
    (
        "rfp/power-plug.svg",
        include_bytes!("../../../assets/icons/power-plug.svg"),
    ),
    (
        "rfp/wrench.svg",
        include_bytes!("../../../assets/icons/wrench.svg"),
    ),
    (
        "rfp/exclamation-thick.svg",
        include_bytes!("../../../assets/icons/exclamation-thick.svg"),
    ),
    (
        "rfp/replay.svg",
        include_bytes!("../../../assets/icons/replay.svg"),
    ),
    (
        "rfp/chevron-down.svg",
        include_bytes!("../../../assets/icons/chevron-down.svg"),
    ),
    (
        "rfp/folder-open.svg",
        include_bytes!("../../../assets/icons/folder-open.svg"),
    ),
    (
        "rfp/file-replace-outline.svg",
        include_bytes!("../../../assets/icons/file-replace-outline.svg"),
    ),
    (
        "rfp/link-plus.svg",
        include_bytes!("../../../assets/icons/link-plus.svg"),
    ),
    (
        "rfp/link-variant.svg",
        include_bytes!("../../../assets/icons/link-variant.svg"),
    ),
    (
        "rfp/folder.svg",
        include_bytes!("../../../assets/icons/folder.svg"),
    ),
    (
        "rfp/timer-cog-outline.svg",
        include_bytes!("../../../assets/icons/timer-cog-outline.svg"),
    ),
    (
        "rfp/file.svg",
        include_bytes!("../../../assets/icons/file.svg"),
    ),
    (
        "rfp/close.svg",
        include_bytes!("../../../assets/icons/close.svg"),
    ),
    (
        "rfp/file-download.svg",
        include_bytes!("../../../assets/icons/file-download.svg"),
    ),
    (
        "rfp/plus.svg",
        include_bytes!("../../../assets/icons/plus.svg"),
    ),
    (
        "rfp/reload.svg",
        include_bytes!("../../../assets/icons/reload.svg"),
    ),
    (
        "rfp/lock.svg",
        include_bytes!("../../../assets/icons/lock.svg"),
    ),
    (
        "rfp/lock-open-variant-outline.svg",
        include_bytes!("../../../assets/icons/lock-open-variant-outline.svg"),
    ),
    (
        "rfp/database-search.svg",
        include_bytes!("../../../assets/icons/database-search.svg"),
    ),
    // Lucide glyphs of the output kinds on the mixer's Outputs page.
    (
        "rfp/usb.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/usb.svg"),
    ),
    (
        "rfp/radio-tower.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/radio-tower.svg"),
    ),
    (
        "rfp/network.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/network.svg"),
    ),
    (
        "rfp/globe.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/globe.svg"),
    ),
    (
        "rfp/waypoints.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/waypoints.svg"),
    ),
    (
        "rfp/file-down.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/file-down.svg"),
    ),
    (
        "rfp/vibrate.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/vibrate.svg"),
    ),
    (
        "rfp/hand.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/hand.svg"),
    ),
    // Lucide glyphs of the Doctor settings page.
    (
        "rfp/stethoscope.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/stethoscope.svg"),
    ),
    (
        "rfp/circle-check.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/circle-check.svg"),
    ),
    (
        "rfp/circle-dashed.svg",
        include_bytes!("../../../vendor/gpui-kit-assets/assets/icons/circle-dashed.svg"),
    ),
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        match SVG_ASSETS.iter().find(|(name, _)| *name == path) {
            Some((_, data)) => Ok(Some(Cow::Borrowed(data))),
            None => gpui_component_assets::Assets.load(path),
        }
    }

    fn list(&self, prefix: &str) -> gpui::Result<Vec<SharedString>> {
        let mut paths = gpui_component_assets::Assets.list(prefix)?;
        paths.extend(
            SVG_ASSETS
                .iter()
                .filter(|(name, _)| name.starts_with(prefix))
                .map(|(name, _)| (*name).into()),
        );
        Ok(paths)
    }
}

/// Original bundled Roboto faces; a minimal NixOS system needs no installed fonts.
/// The interface renders only upright Light through Black weights. Italic and
/// Thin faces are not embedded; see `assets/fonts/README.md`.
pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    const FONTS: &[&[u8]] = &[
        include_bytes!("../../../assets/fonts/Roboto-Black.ttf"),
        include_bytes!("../../../assets/fonts/Roboto-Bold.ttf"),
        include_bytes!("../../../assets/fonts/Roboto-Light.ttf"),
        include_bytes!("../../../assets/fonts/Roboto-Medium.ttf"),
        include_bytes!("../../../assets/fonts/Roboto-Regular.ttf"),
    ];
    FONTS.iter().map(|font| Cow::Borrowed(*font)).collect()
}

/// The application icon rendered at `size` pixels, with straight alpha. X11
/// window managers and status notifier hosts take pixels rather than an icon
/// name; Wayland compositors find the installed icon through the app ID.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn app_icon(size: u32) -> Option<image::RgbaImage> {
    use resvg::{tiny_skia, usvg};

    let tree = usvg::Tree::from_data(
        include_bytes!("../../../assets/icon.svg"),
        &usvg::Options::default(),
    )
    .ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let pixels = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    image::RgbaImage::from_raw(size, size, pixels)
}
