//! Decode any byte-order mark, then read a funscript for every SR6 axis.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rfp_core::{axis::AxisId, script};

fuzz_target!(|bytes: &[u8]| {
    let text = script::decode_text(bytes);
    let _ = script::read_funscript(&text, &AxisId::SR6);
});
