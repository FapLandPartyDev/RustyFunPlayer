//! Live SR6 emulator running a faithful Rust port of the Tempest TCode v0.4
//! firmware (`TCode.cpp`, `Axis.cpp` and the SR6 path of `SR6_ESP32.ino`),
//! with PTY, TCP, UDP, WebSocket and Unix socket transports, wire and sample
//! logs, and a JSON report for testing RustyFunPlayer outputs.
//!
//! It runs on Linux only: PTYs, epoll and signalfd have no portable equivalent.

#![cfg(target_os = "linux")]

pub mod emulator;
pub mod firmware;
pub mod funlink;
pub mod grammar;
pub mod options;
pub mod report;
pub mod transport;
