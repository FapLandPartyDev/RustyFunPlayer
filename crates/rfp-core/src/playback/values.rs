//! Independently visible axis values for native output polling. A commit does
//! not make the other axes' values atomic as a group. Presentation snapshots
//! have a separate lifetime and must not substitute for this provider.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use crate::axis::AxisId;

#[derive(Debug)]
pub(super) struct ValueSlot {
    id: AxisId,
    pub(super) bits: AtomicU64,
}

/// Session-owned value handles, sharing one fixed allocation. Reads neither
/// hold the motion owner nor wait for a presentation callback.
#[derive(Clone, Debug)]
pub struct AxisValues(pub(super) Arc<[ValueSlot]>);

impl AxisValues {
    pub(super) fn new(values: impl IntoIterator<Item = (AxisId, f64)>) -> Self {
        Self(
            values
                .into_iter()
                .map(|(id, value)| ValueSlot {
                    id,
                    bits: AtomicU64::new(value.to_bits()),
                })
                .collect(),
        )
    }

    /// Original IDeviceAxisValueProvider.GetValue clamps before an output's
    /// nonfinite/default fallback. Clamp retains NaN payloads and signed zero.
    pub fn get(&self, id: AxisId) -> Option<f64> {
        self.0
            .iter()
            .find(|slot| slot.id == id)
            .map(|slot| f64::from_bits(slot.bits.load(Ordering::Relaxed)).clamp(0.0, 1.0))
    }
}
