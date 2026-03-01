//! Platform-independent parts of the macOS menu bar item: its template icon
//! and where the popover opens under it.

/// Space between a display's edges and the popover.
pub(super) const INSET: f32 = 8.0;
/// Space between the menu bar and the popover.
const GAP: f32 = 4.0;
/// The popover's distance from a display's top when the item's position is
/// unknown, below the menu bar.
#[cfg_attr(test, allow(dead_code, reason = "only macOS opens the fallback"))]
pub(super) const FALLBACK_TOP: f32 = 32.0;

/// A rectangle in global display coordinates, in points, with the origin at
/// the primary display's top left and y growing downward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    fn contains(&self, x: f64, y: f64) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// The display under the item's center, from displays and their bounds.
pub(super) fn display_under<T>(
    item: Rect,
    displays: impl IntoIterator<Item = (T, Rect)>,
) -> Option<(T, Rect)> {
    let (x, y) = (item.x + item.width / 2.0, item.y + item.height / 2.0);
    displays
        .into_iter()
        .find(|(_, bounds)| bounds.contains(x, y))
}

/// The popover's origin relative to the display's top left: centered under
/// the item and kept inside the display.
pub(super) fn popover_origin(item: Rect, display: Rect, (width, height): (f32, f32)) -> (f32, f32) {
    let center = (item.x + item.width / 2.0 - display.x) as f32;
    let below = (item.y + item.height - display.y) as f32 + GAP;
    let (right, bottom) = (display.width as f32, display.height as f32);
    let x = (center - width / 2.0).clamp(INSET, (right - width - INSET).max(INSET));
    let y = below.min(bottom - height - INSET).max(0.0);
    (x, y)
}

/// The symbolic application icon as a PNG of `size` square pixels. Only its
/// alpha matters: macOS tints template images to match the menu bar.
pub(super) fn template_png(size: u32) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};

    let tree = usvg::Tree::from_data(
        include_bytes!("../../../../../../assets/icon-symbolic.svg"),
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
        .flat_map(|pixel| [0, 0, 0, pixel.alpha()])
        .collect();
    let image = image::RgbaImage::from_raw(size, size, pixels)?;
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 1512.0,
        height: 982.0,
    };
    /// A second display to the main display's left, lower down.
    const LEFT: Rect = Rect {
        x: -1920.0,
        y: 100.0,
        width: 1920.0,
        height: 1080.0,
    };
    const POPOVER: (f32, f32) = (476.0, 620.0);

    fn item(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            width: 30.0,
            height: 24.0,
        }
    }

    #[test]
    fn the_popover_opens_centered_under_the_item() {
        assert_eq!(
            popover_origin(item(1000.0, 0.0), MAIN, POPOVER),
            (777.0, 28.0)
        );
    }

    #[test]
    fn the_popover_stays_inside_the_display() {
        let (x, _) = popover_origin(item(1470.0, 0.0), MAIN, POPOVER);
        assert_eq!(x, 1512.0 - 476.0 - INSET);
        let (x, _) = popover_origin(item(5.0, 0.0), MAIN, POPOVER);
        assert_eq!(x, INSET);
        let short = Rect {
            height: 600.0,
            ..MAIN
        };
        assert_eq!(popover_origin(item(700.0, 0.0), short, POPOVER).1, 0.0);
    }

    #[test]
    fn positions_are_relative_to_the_item_display() {
        let at = item(-500.0, 100.0);
        let Some((name, bounds)) = display_under(at, [("main", MAIN), ("left", LEFT)]) else {
            panic!("the item is on the left display");
        };
        assert_eq!((name, bounds), ("left", LEFT));
        assert_eq!(
            popover_origin(at, bounds, POPOVER),
            (1420.0 - 238.0 + 15.0, 28.0)
        );
        assert!(display_under(item(5000.0, 0.0), [("main", MAIN)]).is_none());
    }

    #[test]
    fn the_template_icon_is_a_png_with_only_alpha() {
        let Some(png) = template_png(32) else {
            panic!("the symbolic icon must render");
        };
        let Ok(image) = image::load_from_memory_with_format(&png, image::ImageFormat::Png) else {
            panic!("the template icon must decode");
        };
        let image = image.to_rgba8();
        assert_eq!(image.dimensions(), (32, 32));
        assert!(image.pixels().all(|pixel| pixel.0[..3] == [0, 0, 0]));
        assert_eq!(image.get_pixel(0, 0).0[3], 0, "transparent corner");
        assert!(image.pixels().any(|pixel| pixel.0[3] == 255), "opaque gear");
    }
}
