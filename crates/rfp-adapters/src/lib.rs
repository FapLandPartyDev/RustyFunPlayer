//! Native transports. Playback mathematics and protocol formatting stay in rfp-core.

pub mod app_launch;
pub mod catalog;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod detector_instance;
mod http;
pub mod inputs;
pub mod library;
mod loopback;
pub mod outputs;
pub mod playback;
pub mod plugin_host;
pub mod script_directory;
pub mod script_file;
mod session_task;
pub mod sources;
pub mod storage;
#[cfg(test)]
mod test_support;
mod tls;
pub mod update;
