//! Feed TCode from network and serial programs to one command reader. U+001F
//! splits the input into separate reads, so commands carry across calls. Every
//! move must stay inside the axis range with a finite, positive pace.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rfp_core::tcode::command::{Command, CommandReader, Pace};

fuzz_target!(|bytes: &[u8]| {
    let mut reader = CommandReader::default();
    for read in bytes.split(|&byte| byte == 0x1f) {
        reader.read(read, |command| {
            let Command::Moves(moves) = command else {
                return;
            };
            for one in moves {
                assert!((0.0..=1.0).contains(&one.target), "{one:?}");
                if let Pace::Interval(value) | Pace::Speed(value) = one.pace {
                    assert!(value.is_finite() && value > 0.0, "{one:?}");
                }
            }
        });
    }
});
