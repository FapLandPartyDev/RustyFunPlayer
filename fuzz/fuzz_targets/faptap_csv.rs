//! Rewrite FapTap's `at,pos` lines as a funscript and read it for every SR6
//! axis.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rfp_adapters::library;
use rfp_core::{axis::AxisId, script};

fuzz_target!(|bytes: &[u8]| {
    let text = library::fuzz_faptap_csv(&script::decode_text(bytes));
    let _ = script::read_funscript(&text, &AxisId::SR6);
});
