//! Resolve a media path or URI. The first byte selects the path flavor and the
//! rest is UTF-16LE, so unpaired surrogates reach the parser like CLR strings.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rfp_core::{
    media::{ResourceBuilder, path::PathFlavor},
    text::ClrString,
};

fuzz_target!(|bytes: &[u8]| {
    let Some((&selector, rest)) = bytes.split_first() else {
        return;
    };
    let (flavor, directory) = if selector & 1 == 0 {
        (PathFlavor::Unix, "/media")
    } else {
        (PathFlavor::Windows, r"C:\media")
    };
    let units: Vec<u16> = rest
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    let _ = ResourceBuilder::<()>::new(Some(ClrString::from_utf16(units))).build(
        flavor,
        &ClrString::from(directory),
        &ClrString::from("-"),
        |_| false,
    );
});
