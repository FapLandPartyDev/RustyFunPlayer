//! Feed inbound TCode to one processor. U+001F splits the input into separate
//! reads, so gestures and partial lines carry across calls.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rfp_core::tcode::input::InputProcessor;

fuzz_target!(|bytes: &[u8]| {
    let Ok(input) = std::str::from_utf8(bytes) else {
        return;
    };
    let mut processor = InputProcessor::default();
    for read in input.split('\u{1f}') {
        let _ = processor.parse(read, |_| Ok::<(), ()>(()));
    }
});
