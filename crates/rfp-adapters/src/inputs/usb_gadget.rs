//! The virtual serial port as a USB serial device. The kernel emulates a USB
//! link with `dummy_hcd` and a serial gadget on it: programs open the host
//! end, `/dev/ttyACM*`, which udev lists like any USB serial adapter, and
//! the virtual serial port reads the gadget end, `/dev/ttyGS*`.
//!
//! Creating the device needs root, once per boot. `usb_gadget.sh` does it,
//! run through polkit here or by the NixOS module at boot.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use super::valid_usb_device_name;
use crate::outputs::serial::access::{NO_AGENT, PKEXEC_DIRECTORIES, denied, system_program};

/// The script that creates the device. See its header for its arguments.
pub const SCRIPT: &str = include_str!("usb_gadget.sh");
/// The script's exit statuses for kernels that cannot provide the device.
const NO_USB_EMULATION: i32 = 3;
const NO_SERIAL_GADGET: i32 = 4;
const SHELL_DIRECTORIES: [&str; 3] = ["/bin", "/usr/bin", "/run/current-system/sw/bin"];
/// The manufacturer `usb_gadget.sh` names the device after.
pub const MANUFACTURER: &str = "RustyFunPlayer";

/// Both ends of the device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsbGadget {
    /// The end the virtual serial port reads.
    pub device: PathBuf,
    /// The end programs open.
    pub port: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum GadgetError {
    /// The kernel lacks `dummy_hcd` or a serial gadget, as Ubuntu's does.
    #[error("{0}")]
    Unsupported(String),
    #[error("The administrator password was not given")]
    Denied,
    #[error("Cannot create the USB serial device: {0}")]
    Failed(String),
}

impl UsbGadget {
    /// The device this boot already has, created by an earlier request or by
    /// the system, if any.
    pub fn find() -> Option<Self> {
        find_in(Path::new("/sys"))
    }

    /// The link created by the privileged helper for this port, if present.
    pub fn access_path(&self) -> PathBuf {
        alias_in(&self.port, Path::new("/run/rustyfunplayer-usb-alias"))
            .unwrap_or_else(|| self.port.clone())
    }

    pub fn path_matches(&self, name: &str) -> bool {
        let path = self.access_path();
        if name.is_empty() {
            path == self.port
        } else {
            path != self.port && path.file_name().is_some_and(|basename| basename == name)
        }
    }

    /// Whether this user may open both ends.
    pub fn accessible(&self) -> bool {
        let access = rustix::fs::Access::READ_OK | rustix::fs::Access::WRITE_OK;
        [&self.device, &self.port]
            .iter()
            .all(|node| rustix::fs::access(node.as_path(), access).is_ok())
    }

    /// Creates the device, or grants access to an existing one, after polkit
    /// asks for an administrator password. Blocks until the dialog closes.
    pub fn create(name: &str) -> Result<Self, GadgetError> {
        Self::configure(name, "ensure")
    }

    /// Removes only our recognized gadget and creates it with a new device path.
    /// Requires polkit authorization, including when the old device is accessible.
    pub fn replace(name: &str) -> Result<Self, GadgetError> {
        Self::configure(name, "replace")
    }

    fn configure(name: &str, action: &str) -> Result<Self, GadgetError> {
        if !valid_usb_device_name(name) {
            return Err(GadgetError::Failed("Invalid USB device name".into()));
        }
        let failed = |detail: &str| GadgetError::Failed(detail.to_owned());
        let pkexec = system_program(&PKEXEC_DIRECTORIES, "pkexec")
            .ok_or_else(|| failed("pkexec (polkit) is not installed"))?;
        let shell = system_program(&SHELL_DIRECTORIES, "sh")
            .ok_or_else(|| failed("no system shell was found"))?;
        let uid = rustix::process::getuid().as_raw().to_string();
        let mut child = Command::new(pkexec)
            .arg(shell)
            .args(["-c", SCRIPT, "usb_gadget.sh", &uid, name, action])
            // pkexec refuses a SHELL missing from /etc/shells, such as a
            // shell from a Nix store path.
            .env_remove("SHELL")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| failed(&error.to_string()))?;
        let mut detail = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut detail);
        }
        let status = child.wait().map_err(|error| failed(&error.to_string()))?;
        let detail = detail.trim();
        match status.code() {
            Some(0) => {
                let gadget = Self::find().ok_or_else(|| failed("the device did not appear"))?;
                if gadget.path_matches(name) {
                    Ok(gadget)
                } else {
                    Err(failed("the requested device path did not appear"))
                }
            }
            Some(NO_USB_EMULATION | NO_SERIAL_GADGET) => {
                Err(GadgetError::Unsupported(detail.to_owned()))
            }
            _ if detail.contains(NO_AGENT) => Err(failed(
                "no polkit authentication agent is running. Start one, such as \
                 hyprpolkitagent or polkit-gnome",
            )),
            code if denied(code, detail) => Err(GadgetError::Denied),
            _ if detail.is_empty() => Err(failed(&status.to_string())),
            _ => Err(failed(detail)),
        }
    }
}

fn alias_in(port: &Path, record: &Path) -> Option<PathBuf> {
    let record = fs::read_to_string(record).ok()?;
    let (name, target) = record.trim_end().split_once(' ')?;
    if name.is_empty() || !valid_usb_device_name(name) || Path::new(target) != port {
        return None;
    }
    let alias = port.with_file_name(name);
    (fs::read_link(&alias).ok()?.as_path() == port).then_some(alias)
}

/// Whether `device`, a resolved `/dev` path, is an end of the USB serial
/// device RustyFunPlayer creates: a host end made by RustyFunPlayer, or the
/// gadget end beside it.
pub(super) fn made_here(device: &Path) -> bool {
    made_in(device, Path::new("/sys"))
}

fn made_in(device: &Path, sys: &Path) -> bool {
    let Some(name) = device
        .strip_prefix("/dev")
        .ok()
        .and_then(Path::to_str)
        .filter(|name| !name.contains('/'))
    else {
        return false;
    };
    if name.starts_with("ttyGS") {
        return find_in(sys).is_some_and(|gadget| gadget.device == device);
    }
    sys.join("class/tty")
        .join(name)
        .join("device")
        .canonicalize()
        .is_ok_and(|node| {
            node.ancestors().any(|node| {
                fs::read_to_string(node.join("manufacturer"))
                    .is_ok_and(|manufacturer| manufacturer.trim() == MANUFACTURER)
            })
        })
}

/// Finds the device in the sysfs tree `sys`: the gadget end from configfs,
/// or `ttyGS0` of the `g_serial` module, and the host end, whose USB device
/// sits on the emulated controller.
fn find_in(sys: &Path) -> Option<UsbGadget> {
    let tty = sys.join("class/tty");
    let configured = sys.join("kernel/config/usb_gadget/rustyfunplayer/functions/acm.rfp/port_num");
    let (port_number, configfs) = match fs::read_to_string(configured) {
        Ok(number) => (number.trim().parse::<u32>().ok()?, true),
        Err(_) if sys.join("module/g_serial").is_dir() => (0, false),
        Err(_) => return None,
    };
    let device = format!("ttyGS{port_number}");
    if !tty.join(&device).exists() {
        return None;
    }
    let mut hosts: Vec<String> = fs::read_dir(&tty)
        .ok()?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("ttyACM"))
        .filter(|name| {
            tty.join(name)
                .join("device")
                .canonicalize()
                .is_ok_and(|interface| {
                    interface
                        .ancestors()
                        .any(|node| node.ends_with("dummy_hcd.0"))
                        && interface.parent().is_some_and(|device| {
                            let matches = |file, expected| {
                                fs::read_to_string(device.join(file))
                                    .is_ok_and(|value| value.trim() == expected)
                            };
                            matches("manufacturer", MANUFACTURER)
                                && (!configfs
                                    || (matches("serial", "rustyfunplayer")
                                        && matches("idVendor", "1d6b")
                                        && matches("idProduct", "0104")))
                        })
                })
        })
        .collect();
    hosts.sort();
    Some(UsbGadget {
        device: Path::new("/dev").join(device),
        port: Path::new("/dev").join(hosts.first()?),
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    /// The helper with its fixed root PATH extended by the caller's, so it
    /// also finds flock where /run/current-system and /usr do not exist, as
    /// in the Nix build sandbox.
    fn script() -> String {
        const PATH: &str = "PATH=/run/current-system/sw/bin:/usr/sbin:/usr/bin:/sbin:/bin";
        SCRIPT.replacen(PATH, &format!("{PATH}:$PATH"), 1)
    }

    /// A sysfs tree with an emulated host end, `ttyACM1`, beside a real
    /// adapter, `ttyACM0`.
    fn sysfs() -> std::io::Result<tempfile::TempDir> {
        let sys = tempfile::tempdir()?;
        let root = sys.path();
        let tty = root.join("class/tty");
        fs::create_dir_all(&tty)?;
        let emulated = root.join("devices/platform/dummy_hcd.0/usb3/3-1/3-1:2.0");
        let real = root.join("devices/pci0000:00/usb1/1-1/1-1:1.0");
        for (name, device) in [("ttyACM0", &real), ("ttyACM1", &emulated)] {
            fs::create_dir_all(device)?;
            fs::create_dir_all(tty.join(name))?;
            symlink(device, tty.join(name).join("device"))?;
        }
        Ok(sys)
    }

    #[test]
    fn the_device_is_found_through_configfs_or_g_serial() -> std::io::Result<()> {
        let sys = sysfs()?;
        let root = sys.path();
        assert_eq!(find_in(root), None);

        let usb_device = root.join("devices/platform/dummy_hcd.0/usb3/3-1");
        fs::write(usb_device.join("manufacturer"), "RustyFunPlayer\n")?;
        fs::write(usb_device.join("serial"), "rustyfunplayer\n")?;
        fs::write(usb_device.join("idVendor"), "1d6b\n")?;
        fs::write(usb_device.join("idProduct"), "0104\n")?;
        fs::create_dir_all(root.join("module/g_serial"))?;
        assert_eq!(find_in(root), None, "ttyGS0 has not appeared yet");
        fs::create_dir_all(root.join("class/tty/ttyGS0"))?;
        let expected = |device: &str| UsbGadget {
            device: Path::new("/dev").join(device),
            port: PathBuf::from("/dev/ttyACM1"),
        };
        assert_eq!(find_in(root), Some(expected("ttyGS0")));

        // configfs names the port when both are there.
        let function = root.join("kernel/config/usb_gadget/rustyfunplayer/functions/acm.rfp");
        fs::create_dir_all(&function)?;
        fs::write(function.join("port_num"), "2\n")?;
        fs::create_dir_all(root.join("class/tty/ttyGS2"))?;
        assert_eq!(find_in(root), Some(expected("ttyGS2")));

        // Both ends count as RustyFunPlayer's own once the host end names its
        // maker; a real adapter never does.
        let tty = |name: &str| Path::new("/dev").join(name);
        assert!(made_in(&tty("ttyACM1"), root));
        assert!(made_in(&tty("ttyGS2"), root));
        assert!(!made_in(&tty("ttyGS0"), root));
        assert!(!made_in(&tty("ttyACM0"), root));
        assert!(!made_in(Path::new("/dev/null"), root));

        // Without an emulated host end, nothing can reach the device.
        fs::remove_file(root.join("class/tty/ttyACM1/device"))?;
        assert_eq!(find_in(root), None);
        Ok(())
    }

    #[test]
    fn device_names_are_safe_basenames() -> std::io::Result<()> {
        for name in [
            "../device",
            "x;reboot",
            "x\ny",
            "--option",
            ".",
            "two words",
            "ttyACM1",
            "中文",
        ] {
            assert!(!valid_usb_device_name(name));
            let output = Command::new("sh")
                .args(["-c", SCRIPT, "usb_gadget.sh", "", name])
                .output()?;
            assert_eq!(output.status.code(), Some(2));
        }
        assert!(valid_usb_device_name(""));
        assert!(valid_usb_device_name("testname-1.0_"));
        assert!(valid_usb_device_name(&"a".repeat(64)));
        assert!(!valid_usb_device_name(&"a".repeat(65)));
        Ok(())
    }

    #[test]
    fn alias_updates_preserve_existing_device_paths() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let dev = root.path().join("dev");
        fs::create_dir(&dev)?;
        let port = dev.join("ttyACM0");
        fs::write(&port, "virtual port")?;
        let existing = dev.join("existing");
        fs::write(&existing, "unrelated device")?;
        symlink("missing", dev.join("dangling"))?;
        fs::create_dir(dev.join("directory"))?;
        let record = root.path().join("record");
        // Exercise the actual privileged alias logic in an isolated directory.
        // Stop before modprobe and give the helper a simulated host node.
        let script = script();
        let (alias_script, _) = script
            .split_once("modprobe dummy_hcd")
            .ok_or_else(|| std::io::Error::other("the helper no longer loads dummy_hcd"))?;
        let alias_script = alias_script
            .replace(
                "/run/rustyfunplayer-usb-gadget.lock",
                &root.path().join("lock").display().to_string(),
            )
            .replace(
                "/run/rustyfunplayer-usb-alias",
                &record.display().to_string(),
            )
            .replace("dev=/dev", &format!("dev={}", dev.display()))
            + "\nhost=$dev/ttyACM0\ninstall_alias\n";
        let apply = |name: &str| {
            Command::new("sh")
                .args(["-c", &alias_script, "usb_gadget.sh", "", name])
                .output()
        };

        let first = apply("testname")?;
        assert!(
            first.status.success(),
            "{}",
            String::from_utf8_lossy(&first.stderr)
        );
        assert_eq!(alias_in(&port, &record), Some(dev.join("testname")));
        assert_eq!(fs::read_to_string(dev.join("testname"))?, "virtual port");
        assert!(apply("testname")?.status.success());

        for name in ["existing", "dangling", "directory"] {
            assert_eq!(apply(name)?.status.code(), Some(5));
            assert_eq!(alias_in(&port, &record), Some(dev.join("testname")));
        }
        assert_eq!(fs::read_to_string(&existing)?, "unrelated device");
        assert_eq!(fs::read_link(dev.join("dangling"))?, Path::new("missing"));
        assert!(dev.join("directory").is_dir());

        assert!(apply("replacement")?.status.success());
        assert!(!dev.join("testname").is_symlink());
        assert_eq!(alias_in(&port, &record), Some(dev.join("replacement")));
        assert!(apply("")?.status.success());
        assert!(!dev.join("replacement").is_symlink());
        assert_eq!(alias_in(&port, &record), None);

        // Another process changed the recorded path. Clearing the configured
        // alias must leave that path alone.
        assert!(apply("replacement")?.status.success());
        fs::remove_file(dev.join("replacement"))?;
        symlink(&existing, dev.join("replacement"))?;
        assert_eq!(alias_in(&port, &record), None);
        assert!(apply("")?.status.success());
        assert_eq!(fs::read_link(dev.join("replacement"))?, existing);
        Ok(())
    }

    #[test]
    fn replacement_refuses_foreign_gadgets_before_unbinding() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let sys = root.path().join("sys");
        fs::create_dir_all(sys.join("class/udc/dummy_udc.0"))?;
        let gadget = sys.join("kernel/config/usb_gadget/rustyfunplayer");
        fs::create_dir_all(gadget.join("strings/0x409"))?;
        fs::write(gadget.join("UDC"), "dummy_udc.0\n")?;
        fs::write(gadget.join("strings/0x409/manufacturer"), "Other maker")?;
        let script = script()
            .replace("/sys/", &format!("{}/", sys.display()))
            .replace(
                "/run/rustyfunplayer-usb-gadget.lock",
                &root.path().join("lock").display().to_string(),
            )
            .replace(
                "/run/rustyfunplayer-usb-alias",
                &root.path().join("record").display().to_string(),
            )
            .replace("dev=/dev", &format!("dev={}/dev", root.path().display()))
            .replace("modprobe dummy_hcd 2>/dev/null", ":");
        let result = Command::new("sh")
            .args(["-c", &script, "usb_gadget.sh", "", "new-name", "replace"])
            .output()?;
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains("Refusing to replace"), "{stderr}");
        assert_eq!(fs::read_to_string(gadget.join("UDC"))?, "dummy_udc.0\n");
        assert!(gadget.is_dir());
        Ok(())
    }

    #[test]
    fn the_script_is_valid_shell_that_refuses_a_bad_user_id() -> std::io::Result<()> {
        let syntax = Command::new("sh").args(["-n", "-c", SCRIPT]).status()?;
        assert!(syntax.success());
        let refused = Command::new("sh")
            .args(["-c", SCRIPT, "usb_gadget.sh", "1000;reboot"])
            .output()?;
        assert_eq!(refused.status.code(), Some(2));
        Ok(())
    }
}
