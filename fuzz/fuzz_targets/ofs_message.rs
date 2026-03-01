//! Decode one message from an OFS WebSocket server or a native peer.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rfp_adapters::sources::ofs;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(text) = std::str::from_utf8(bytes) {
        let _ = ofs::fuzz_message(text);
    }
});
