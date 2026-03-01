//! Stream CSV through the incremental text decoder.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rfp_core::script;

fuzz_target!(|bytes: &[u8]| {
    let _ = script::read_csv_stream(bytes);
});
