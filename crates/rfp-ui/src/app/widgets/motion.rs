//! Shared Material 3 motion for disclosures and small control state changes.

use std::{cell::Cell, f32::consts::PI, rc::Rc, time::Duration};

use gpui::{App, Div, ElementId, Pixels, Radians, Window, div, prelude::*, px};
use gpui_base::motion::{Spring, spring};
use gpui_component::Icon;

// Material's standard spatial stiffnesses (700 and 1400) expressed as spring
// periods. Critical damping keeps bounded dimensions from overshooting.
const DISCLOSURE: Spring = Spring::new(Duration::from_millis(237));
pub(super) const FAST_SPATIAL: Spring = Spring::new(Duration::from_millis(168));
pub(super) const FAST_EFFECTS: Spring = Spring::new(Duration::from_millis(102));

#[derive(Debug)]
pub(in crate::app) struct Disclosure {
    progress: f32,
    height: Option<Rc<Cell<Pixels>>>,
}

impl Disclosure {
    pub(in crate::app) fn new(
        id: impl Into<ElementId>,
        open: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let id = id.into();
        let target: f32 = if open { 1.0 } else { 0.0 };
        let progress = spring(id.clone(), target, DISCLOSURE, window, cx).clamp(0.0, 1.0);
        let height = (open || progress > 0.0).then(|| {
            window
                .use_keyed_state((id, "height"), cx, |_, _| Rc::new(Cell::new(px(0.0))))
                .read(cx)
                .clone()
        });
        Self { progress, height }
    }

    pub(in crate::app) fn icon(&self) -> Icon {
        Icon::default()
            .path("rfp/chevron-down.svg")
            .rotate(Radians(PI * self.progress))
    }

    pub(in crate::app) fn body<E: IntoElement>(self, content: impl FnOnce() -> E) -> Option<Div> {
        self.height.map(|height| {
            // Measure the full-size child in the normal layout. Only the
            // wrapper height changes while the spring is moving.
            div()
                .flex()
                .flex_col()
                .when(self.progress < 1.0, |body| {
                    body.h(height.get() * self.progress).overflow_hidden()
                })
                .on_children_prepainted(move |children, _, _| height.set(children[0].size.height))
                .child(div().flex_none().child(content()))
        })
    }
}
