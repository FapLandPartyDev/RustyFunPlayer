/// Loop endpoints retain the original setter order, including non-finite input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MediaLoop {
    start: Option<f64>,
    end: Option<f64>,
    waiting_for_restart: bool,
}

impl MediaLoop {
    pub fn start(&self) -> Option<f64> {
        self.start
    }

    pub fn end(&self) -> Option<f64> {
        self.end
    }

    pub fn positions(&self) -> Option<(f64, f64)> {
        self.start.zip(self.end)
    }

    pub fn set_start(&mut self, value: Option<f64>) {
        if value.zip(self.end).is_some_and(|(start, end)| start >= end) {
            self.end = None;
        }
        self.start = value.filter(|value| value.is_finite());
        self.waiting_for_restart = false;
    }

    pub fn set_end(&mut self, value: Option<f64>) {
        if value
            .zip(self.start)
            .is_some_and(|(end, start)| end <= start)
        {
            self.start = None;
        }
        self.end = value.filter(|value| value.is_finite());
        self.waiting_for_restart = false;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn wait_for_restart(&mut self) {
        self.waiting_for_restart = true;
    }

    pub(crate) fn observe_position(&mut self, position: f64, is_seek: bool) -> bool {
        // Delayed playback samples near B still belong to the previous pass.
        // A peer without explicit seek events must report a position on A's side.
        let restarted = self.waiting_for_restart
            && self.positions().is_some_and(|(start, end)| {
                position < end && (is_seek || position <= start.midpoint(end))
            });
        self.waiting_for_restart &= !restarted;
        restarted
    }

    pub(crate) fn repeat_target(&self, position: f64) -> Option<f64> {
        let (start, end) = self.positions()?;
        (!self.waiting_for_restart && position >= end).then_some(start)
    }
}
