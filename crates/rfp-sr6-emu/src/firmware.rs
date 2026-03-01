//! Port of the Tempest TCode v0.4.5 firmware and its SR6 ESP32 sketch.
//!
//! Ported from TempestTCode revision `762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1`
//! (<https://github.com/multiaxis/TempestTCode>): `src/TCode.cpp`,
//! `src/Axis.cpp` and the SR6 path of `examples/SR6_ESP32/SR6_ESP32.ino`.
//! The port keeps the original integer widths of the ESP32 target (32-bit
//! `int`, `long` and `unsigned long`), the Q16.16 fixed-point arithmetic, its
//! truncation, the fixed buffer sizes and the order of every call with side
//! effects, so it reproduces the firmware millisecond for millisecond.
//!
//! The original code carries this licence:
//!
//! ```text
//! MIT License
//!
//! Copyright (c) 2026 T-Code Organisation
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.
//! ```

pub mod arduino;
pub mod axis;
pub mod sketch;
pub mod tcode;

/// The pinned upstream revision this port follows.
pub const TEMPEST_REVISION: &str = "762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1";
