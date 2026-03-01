//! What macOS lets RustyFunPlayer do: serial ports, desktop input and where
//! the app runs from.

use std::path::Path;

use super::{Check, Session, State, Step};
use crate::i18n::tr;

pub(super) fn checks(_session: &Session) -> Vec<(String, Vec<Check>)> {
    let tr = tr();
    vec![
        (tr.msg_compat_section_devices(), serial_checks()),
        (
            tr.msg_compat_section_desktop(),
            vec![input_monitoring_check(), location_check()],
        ),
    ]
}

/// USB serial devices, which macOS opens for every user without a group.
fn serial_checks() -> Vec<Check> {
    let tr = tr();
    let title = tr.msg_compat_serial_title();
    let ports = rfp_adapters::outputs::serial::discover().unwrap_or_default();
    if ports.is_empty() {
        return vec![
            Check::new(title, tr.msg_compat_serial_none(), State::Idle)
                .status(tr.msg_compat_status_no_device()),
        ];
    }
    ports
        .into_iter()
        .map(|port| {
            let detail = port.path.display().to_string();
            let access = rustix::fs::access(
                &port.path,
                rustix::fs::Access::READ_OK | rustix::fs::Access::WRITE_OK,
            );
            if access.is_ok() {
                Check::new(title.clone(), detail, State::Ready)
            } else {
                Check::new(title.clone(), detail, State::Blocked)
                    .impact(tr.msg_compat_serial_impact())
                    .steps([Step::Text(tr.msg_compat_macos_serial_step())])
            }
        })
        .collect()
}

/// Desktop keyboard and mouse shortcuts read other apps' input, which macOS
/// allows only under Input Monitoring.
fn input_monitoring_check() -> Check {
    let tr = tr();
    let title = tr.msg_compat_shortcuts_title();
    if objc2_core_graphics::CGPreflightListenEventAccess() {
        return Check::new(title, tr.msg_compat_macos_input_ready(), State::Ready);
    }
    Check::new(title, tr.msg_compat_macos_input_blocked(), State::Limited)
        .impact(tr.msg_compat_shortcuts_impact())
        .steps([Step::Text(tr.msg_macos_input_monitoring())])
}

/// An app started from the disk image or Downloads runs from a randomized
/// read-only copy, so its permissions do not last.
fn location_check() -> Check {
    let tr = tr();
    let title = tr.msg_compat_macos_location_title();
    let executable = std::env::current_exe().unwrap_or_default();
    let bundle = executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"));
    match bundle {
        Some(bundle) if translocated(bundle) => {
            Check::new(title, bundle.display().to_string(), State::Limited)
                .impact(tr.msg_compat_macos_location_impact())
                .steps([Step::Text(tr.msg_compat_macos_location_step())])
        }
        Some(bundle) => Check::new(title, bundle.display().to_string(), State::Ready),
        None => Check::new(title, executable.display().to_string(), State::Ready)
            .status(tr.msg_compat_macos_location_unbundled()),
    }
}

fn translocated(bundle: &Path) -> bool {
    bundle.starts_with("/Volumes")
        || bundle
            .components()
            .any(|part| part.as_os_str() == "AppTranslocation")
}
