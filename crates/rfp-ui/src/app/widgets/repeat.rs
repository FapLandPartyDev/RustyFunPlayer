//! Press-and-hold timing for numeric steppers.

use std::time::Duration;

use gpui::{App, Task, Window};

pub(in crate::app) fn while_pressed(
    window: &mut Window,
    cx: &mut App,
    mut tick: impl FnMut(&mut Window, &mut App) -> bool + 'static,
) -> Task<()> {
    let timer = cx.background_executor().clone();
    window.spawn(cx, async move |cx| {
        // MahApps supplies the delay. Use a portable 30 Hz repeat rate,
        // corresponding to the fastest WPF keyboard setting.
        timer.timer(Duration::from_millis(500)).await;
        while matches!(cx.update(&mut tick), Ok(true)) {
            timer.timer(Duration::from_millis(33)).await;
        }
    })
}
