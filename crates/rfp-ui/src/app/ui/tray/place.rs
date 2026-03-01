//! Where the popover opens: beside the panel that was clicked.
//!
//! Panels report the click position with the activation, but several send
//! zeroes, and Wayland clients cannot read the pointer. On Hyprland the
//! compositor's IPC socket supplies the position instead.

use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

/// The pointer relative to the monitor it is on, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pointer {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The screen edge a panel sits on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// The popover's distance from the monitor's top, right, bottom and left
/// edges. Only the two anchored edges apply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placement {
    pub edge: Edge,
    pub margin: (f32, f32, f32, f32),
}

const GAP: f32 = 12.0;
const INSET: f32 = 8.0;

/// Opens beside the nearest edge, centered on the pointer along that edge.
pub(super) fn place(pointer: Pointer, (width, height): (f32, f32)) -> Placement {
    let Pointer {
        x,
        y,
        width: screen_width,
        height: screen_height,
    } = pointer;
    let distances = [
        (x, Edge::Left),
        (screen_width - x, Edge::Right),
        (y, Edge::Top),
        (screen_height - y, Edge::Bottom),
    ];
    let edge = distances
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Edge::Right, |(_, edge)| edge);
    let along = |center: f32, size: f32, extent: f32| {
        (center - size / 2.0).clamp(INSET, (extent - size - INSET).max(INSET))
    };
    let across = |distance: f32, size: f32, extent: f32| {
        (distance + GAP).clamp(INSET, (extent - size - INSET).max(INSET))
    };
    let margin = match edge {
        Edge::Left => (
            along(y, height, screen_height),
            0.0,
            0.0,
            across(x, width, screen_width),
        ),
        Edge::Right => (
            along(y, height, screen_height),
            across(screen_width - x, width, screen_width),
            0.0,
            0.0,
        ),
        Edge::Top => (
            across(y, height, screen_height),
            0.0,
            0.0,
            along(x, width, screen_width),
        ),
        Edge::Bottom => (
            0.0,
            0.0,
            across(screen_height - y, height, screen_height),
            along(x, width, screen_width),
        ),
    };
    Placement { edge, margin }
}

fn hyprland_request(command: &str) -> Option<serde_json::Value> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let signature = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let socket = PathBuf::from(runtime)
        .join("hypr")
        .join(signature)
        .join(".socket.sock");
    let mut stream = UnixStream::connect(socket).ok()?;
    let timeout = Some(Duration::from_millis(150));
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    stream.write_all(command.as_bytes()).ok()?;
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).ok()?;
    serde_json::from_slice(&reply).ok()
}

/// The pointer on Hyprland, relative to the monitor under it.
pub(super) fn hyprland_pointer() -> Option<(Pointer, (f32, f32))> {
    let cursor = hyprland_request("j/cursorpos")?;
    let monitors = hyprland_request("j/monitors")?;
    pointer_on_monitor(&cursor, &monitors)
}

fn pointer_on_monitor(
    cursor: &serde_json::Value,
    monitors: &serde_json::Value,
) -> Option<(Pointer, (f32, f32))> {
    let x = cursor.get("x")?.as_f64()? as f32;
    let y = cursor.get("y")?.as_f64()? as f32;
    monitors.as_array()?.iter().find_map(|monitor| {
        let number = |key: &str| monitor.get(key)?.as_f64().map(|value| value as f32);
        let scale = number("scale").filter(|scale| *scale > 0.0)?;
        let (mut width, mut height) = (number("width")? / scale, number("height")? / scale);
        // Odd transforms rotate the monitor by 90 or 270 degrees.
        if monitor.get("transform")?.as_i64()? % 2 == 1 {
            std::mem::swap(&mut width, &mut height);
        }
        let (left, top) = (number("x")?, number("y")?);
        let inside = (left..left + width).contains(&x) && (top..top + height).contains(&y);
        inside.then_some((
            Pointer {
                x: x - left,
                y: y - top,
                width,
                height,
            },
            (left, top),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f32, f32) = (2560.0, 1440.0);
    const POPOVER: (f32, f32) = (460.0, 700.0);

    fn at(x: f32, y: f32) -> Placement {
        place(
            Pointer {
                x,
                y,
                width: SCREEN.0,
                height: SCREEN.1,
            },
            POPOVER,
        )
    }

    #[test]
    fn compositor_position_preserves_scaled_rotated_monitor_origin() {
        let cursor = serde_json::json!({"x": -500, "y": 300});
        let monitors = serde_json::json!([
            {"x": 0, "y": 0, "width": 2560, "height": 1440, "scale": 1, "transform": 0},
            {"x": -1080, "y": 0, "width": 3840, "height": 2160, "scale": 2, "transform": 1}
        ]);
        assert_eq!(
            pointer_on_monitor(&cursor, &monitors),
            Some((
                Pointer {
                    x: 580.0,
                    y: 300.0,
                    width: 1080.0,
                    height: 1920.0
                },
                (-1080.0, 0.0)
            ))
        );
        assert!(
            pointer_on_monitor(&serde_json::json!({"x": 9999, "y": 9999}), &monitors).is_none()
        );
    }

    #[test]
    fn a_left_panel_opens_to_its_right_centered_on_the_icon() {
        let placement = at(20.0, 600.0);
        assert_eq!(placement.edge, Edge::Left);
        assert_eq!(placement.margin.3, 32.0);
        assert_eq!(placement.margin.0, 250.0);
    }

    #[test]
    fn top_right_and_bottom_panels_open_inward() {
        assert_eq!(at(2000.0, 15.0).edge, Edge::Top);
        assert_eq!(at(2000.0, 15.0).margin.0, 27.0);
        assert_eq!(at(2545.0, 700.0).edge, Edge::Right);
        assert_eq!(at(2545.0, 700.0).margin.1, 27.0);
        let bottom = at(1200.0, 1430.0);
        assert_eq!(bottom.edge, Edge::Bottom);
        assert_eq!(bottom.margin.2, 22.0);
    }

    #[test]
    fn the_popover_stays_on_screen_near_corners() {
        let placement = at(10.0, 1430.0);
        assert_eq!(placement.edge, Edge::Left);
        assert_eq!(placement.margin.0, SCREEN.1 - POPOVER.1 - INSET);
        let top = at(2550.0, 5.0);
        assert!(top.margin.3 + POPOVER.0 <= SCREEN.0 - INSET + 1e-3);
    }
}
