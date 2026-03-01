use std::error::Error;

use rfp_core::script::decode_text;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    decodings: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    bytes: String,
    text: String,
}

#[test]
fn unicode_decoding_matches_original_stream_reader() -> Result<(), Box<dyn Error>> {
    let fixture: Fixture =
        serde_json::from_str(include_str!("../../../parity/fixtures/upstream-core.json"))?;
    for case in fixture.decodings {
        let (pairs, remainder) = case.bytes.as_bytes().as_chunks::<2>();
        assert!(remainder.is_empty(), "invalid oracle hexadecimal input");
        let bytes = pairs
            .iter()
            .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
            .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
        assert_eq!(decode_text(&bytes), case.text, "input {}", case.bytes);
    }
    Ok(())
}
