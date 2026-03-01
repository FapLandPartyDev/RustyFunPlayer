//! Temporary access to a device node the user cannot open yet.
//! polkit asks for an administrator password and grants a user ACL on the
//! node. udev recreates the node without it on replug or the next boot.

use std::{
    collections::BTreeSet,
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use super::{AccessPrompt, SerialError};

const STOP_POLL_INTERVAL: Duration = Duration::from_millis(50);
// pkexec exits with this when the dialog is dismissed.
const DISMISSED: i32 = 126;
// pkexec exits with this on any other failure, a wrong password among them,
// which it reports as not authorized.
const FAILED: i32 = 127;
const NOT_AUTHORIZED: &str = "Not authorized";
pub(crate) const NO_AGENT: &str = "No authentication agent found";
/// Root runs these helpers, so they come only from system directories, never
/// from the user's `PATH`. NixOS keeps setuid pkexec in its wrappers.
pub(crate) const PKEXEC_DIRECTORIES: [&str; 3] = ["/run/wrappers/bin", "/usr/bin", "/bin"];
const SETFACL_DIRECTORIES: [&str; 3] = ["/run/current-system/sw/bin", "/usr/bin", "/bin"];
const SYSFS_TTY: &str = "/sys/class/tty";

#[derive(Default)]
struct Requests {
    /// Devices whose last request was not granted. Automatic connects skip
    /// these so a periodic scan cannot reopen a dialog the user dismissed.
    declined: BTreeSet<PathBuf>,
    /// Devices with an open dialog. Another output waits for its answer
    /// instead of opening a second one.
    pending: BTreeSet<PathBuf>,
}

static REQUESTS: Mutex<Requests> = Mutex::new(Requests {
    declined: BTreeSet::new(),
    pending: BTreeSet::new(),
});

fn requests() -> std::sync::MutexGuard<'static, Requests> {
    REQUESTS.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Returns whether access was granted. `false` means no request was made and
/// the caller keeps its original permission error.
pub(super) fn request(
    path: &Path,
    prompt: AccessPrompt,
    stop: &AtomicBool,
) -> Result<bool, SerialError> {
    if prompt == AccessPrompt::Never {
        return Ok(false);
    }
    // The privileged command must only ever touch a serial port's node.
    let Ok(device) = path.canonicalize() else {
        return Ok(false);
    };
    if !is_serial_port(&device, Path::new(SYSFS_TTY)) {
        return Ok(false);
    }
    let access = rustix::fs::Access::READ_OK | rustix::fs::Access::WRITE_OK;
    loop {
        if stop.load(Ordering::Acquire) {
            return Err(SerialError::Stopped);
        }
        {
            let mut requests = requests();
            if prompt == AccessPrompt::UnlessDeclined && requests.declined.contains(&device) {
                return Ok(false);
            }
            // Another output may have been granted this device meanwhile.
            if rustix::fs::access(&device, access).is_ok() {
                return Ok(true);
            }
            if requests.pending.insert(device.clone()) {
                break;
            }
        }
        std::thread::sleep(STOP_POLL_INTERVAL);
    }
    let result = grant(&device, stop);
    let mut requests = requests();
    requests.pending.remove(&device);
    match &result {
        Ok(()) => {
            requests.declined.remove(&device);
        }
        Err(SerialError::Stopped) => {}
        Err(_) => {
            requests.declined.insert(device);
        }
    }
    result.map(|()| true)
}

/// A USB or Bluetooth serial port's character device under `/dev`, so an
/// approved prompt can never grant access to memory, disks, input devices
/// or a console. A `tty` node counts only when sysfs places it on a USB bus;
/// virtual consoles, `/dev/tty` and pseudo-terminals have no device, and
/// built-in `ttyS` ports, often a server's login console, sit on the
/// platform bus. Bluetooth `rfcomm` ports have no device and are told by name.
fn is_serial_port(device: &Path, sysfs: &Path) -> bool {
    let named = device.parent() == Some(Path::new("/dev"))
        && device
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name.starts_with("rfcomm")
                    || name.starts_with("tty") && on_usb(&sysfs.join(name).join("device"))
            });
    named
        && device
            .metadata()
            .is_ok_and(|metadata| metadata.file_type().is_char_device())
}

/// Whether the sysfs `device` or one of its parents is a USB device or
/// interface, as for USB serial adapters and boards with native USB.
fn on_usb(device: &Path) -> bool {
    device.canonicalize().is_ok_and(|device| {
        device.ancestors().any(|node| {
            node.join("subsystem")
                .canonicalize()
                .is_ok_and(|subsystem| subsystem.file_name() == Some("usb".as_ref()))
        })
    })
}

/// Whether the helpers a request runs are installed.
pub(super) fn available() -> bool {
    system_program(&PKEXEC_DIRECTORIES, "pkexec").is_some()
        && system_program(&SETFACL_DIRECTORIES, "setfacl").is_some()
}

fn grant(device: &Path, stop: &AtomicBool) -> Result<(), SerialError> {
    let failed = |detail: String| SerialError::AccessRequest {
        device: device.to_owned(),
        detail,
    };
    let pkexec = system_program(&PKEXEC_DIRECTORIES, "pkexec")
        .ok_or_else(|| failed("pkexec (polkit) is not installed".into()))?;
    let setfacl = system_program(&SETFACL_DIRECTORIES, "setfacl")
        .ok_or_else(|| failed("setfacl is not installed".into()))?;
    let uid = rustix::process::getuid().as_raw();
    let mut child = Command::new(pkexec)
        .arg(setfacl)
        .args(["-m", &format!("u:{uid}:rw"), "--"])
        .arg(device)
        // pkexec refuses a SHELL missing from /etc/shells, such as a shell
        // from a Nix store path, and setfacl does not need it.
        .env_remove("SHELL")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failed(error.to_string()))?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if stop.load(Ordering::Acquire) {
            // pkexec keeps the caller's real uid until it runs setfacl.
            let _ = child.kill();
            let _ = child.wait();
            return Err(SerialError::Stopped);
        }
        std::thread::sleep(STOP_POLL_INTERVAL);
    };
    if status.success() {
        return Ok(());
    }
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        let _ = std::io::Read::read_to_string(&mut pipe, &mut stderr);
    }
    let detail = stderr.trim();
    // Window managers without a desktop environment often start no agent.
    if detail.contains(NO_AGENT) {
        return Err(failed(
            "no polkit authentication agent is running. Start one, such as \
             hyprpolkitagent or polkit-gnome, or join the dialout group"
                .into(),
        ));
    }
    if denied(status.code(), detail) {
        return Err(SerialError::AccessDenied(device.to_owned()));
    }
    Err(failed(if detail.is_empty() {
        format!("pkexec {status}")
    } else {
        detail.to_owned()
    }))
}

/// Whether pkexec ended because the user dismissed the dialog or failed to
/// authenticate, rather than because the request could not be made.
pub(crate) fn denied(code: Option<i32>, detail: &str) -> bool {
    code == Some(DISMISSED) || code == Some(FAILED) && detail.contains(NOT_AUTHORIZED)
}

/// The first `name` in `directories` that root owns and only root can
/// replace, resolved through symlinks such as NixOS's store links.
pub(crate) fn system_program(directories: &[&str], name: &str) -> Option<PathBuf> {
    let root_only = |path: &Path| {
        path.metadata()
            .is_ok_and(|metadata| metadata.uid() == 0 && metadata.permissions().mode() & 0o022 == 0)
    };
    directories
        .iter()
        .filter_map(|directory| Path::new(directory).join(name).canonicalize().ok())
        .find(|program| {
            program.is_file() && root_only(program) && program.parent().is_some_and(root_only)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_character_devices_are_requested() -> Result<(), Box<dyn std::error::Error>> {
        let stop = AtomicBool::new(false);
        let file = tempfile::NamedTempFile::new()?;
        for path in [
            file.path(),
            Path::new("/dev"),
            Path::new("/dev/missing-rfp-node"),
            // Character devices that are not serial ports.
            Path::new("/dev/null"),
            Path::new("/dev/zero"),
        ] {
            assert!(!request(path, AccessPrompt::Always, &stop)?);
        }
        assert!(!request(Path::new("/dev/tty"), AccessPrompt::Never, &stop)?);
        Ok(())
    }

    #[test]
    fn only_ttys_on_a_usb_bus_are_serial_ports() -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::symlink;
        let device = Path::new("/dev/tty");
        if !device.exists() {
            return Ok(());
        }
        // Laid out like /sys: class links point into the device tree, and
        // each device links its bus.
        let sys = tempfile::tempdir()?;
        let sys = sys.path();
        let sysfs = sys.join("class/tty");
        for bus in ["usb", "usb-serial", "platform"] {
            std::fs::create_dir_all(sys.join("bus").join(bus))?;
        }
        let interface = sys.join("devices/pci0000:00/usb1/1-1/1-1:1.0");
        let adapter = interface.join("ttyUSB0");
        let builtin = sys.join("devices/platform/serial8250");
        for (node, bus) in [
            (&interface, "usb"),
            (&adapter, "usb-serial"),
            (&builtin, "platform"),
        ] {
            std::fs::create_dir_all(node)?;
            symlink(sys.join("bus").join(bus), node.join("subsystem"))?;
        }
        // A virtual console or `/dev/tty` has no device.
        std::fs::create_dir_all(sysfs.join("tty"))?;
        assert!(!is_serial_port(device, &sysfs));
        // A built-in port, often the login console of a server.
        symlink(&builtin, sysfs.join("tty/device"))?;
        assert!(!is_serial_port(device, &sysfs));
        // A USB serial adapter, whose interface is on the USB bus.
        std::fs::remove_file(sysfs.join("tty/device"))?;
        symlink(&adapter, sysfs.join("tty/device"))?;
        assert!(is_serial_port(device, &sysfs));
        // A board with native USB, such as ttyACM.
        std::fs::remove_file(sysfs.join("tty/device"))?;
        symlink(&interface, sysfs.join("tty/device"))?;
        assert!(is_serial_port(device, &sysfs));
        assert!(!is_serial_port(Path::new("/dev/null"), &sysfs));
        Ok(())
    }

    #[test]
    fn dismissed_dialogs_and_failed_authentication_are_refusals() {
        assert!(denied(Some(DISMISSED), ""));
        assert!(denied(
            Some(FAILED),
            "Error executing command as another user: Not authorized\n\nThis incident has been reported."
        ));
        // These requests never reached a decision.
        assert!(!denied(
            Some(FAILED),
            "Error executing command as another user: No authentication agent found."
        ));
        assert!(!denied(
            Some(FAILED),
            "The value for the SHELL variable was not found in the /etc/shells file"
        ));
        assert!(!denied(Some(1), "Not authorized"));
        assert!(!denied(None, ""));
    }

    #[test]
    fn helpers_come_only_from_root_owned_system_directories()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let helper = directory.path().join("setfacl");
        std::fs::write(&helper, "")?;
        // Writable by others, so it is untrusted even when the tests run as
        // root.
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o666))?;
        let directories = [directory.path().to_str().ok_or("non-UTF-8 path")?];
        // Owned by the user, or replaceable by anyone: never trusted.
        assert_eq!(system_program(&directories, "setfacl"), None);
        Ok(())
    }
}
