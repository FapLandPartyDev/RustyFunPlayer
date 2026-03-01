//! Pick a video's scripts from a page's links and split one funscript into
//! its axes. U+001F separates the page's HTML from the funscript.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rfp_adapters::sources::ive;

fuzz_target!(|bytes: &[u8]| {
    let Ok(input) = std::str::from_utf8(bytes) else {
        return;
    };
    let (html, script) = input.split_once('\u{1f}').unwrap_or((input, ""));
    let _ = ive::fuzz_page(html, script);
});
