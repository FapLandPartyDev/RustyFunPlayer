use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
};

use rustix::fs::Access;

use super::{Action, BusNames, Check, Session, State, Step};
use crate::i18n::tr;

mod menu;
mod services;

pub(in crate::app) use menu::add_menu_entry;

/// Where the checks read the system, so tests can stand in for it.
struct System {
    root: PathBuf,
    proc: PathBuf,
    etc: PathBuf,
    sys: PathBuf,
    dev: PathBuf,
    udev: PathBuf,
}

impl Default for System {
    fn default() -> Self {
        Self {
            root: "/".into(),
            proc: "/proc".into(),
            etc: "/etc".into(),
            sys: "/sys".into(),
            dev: "/dev".into(),
            udev: "/run/udev/data".into(),
        }
    }
}

pub(super) fn checks(
    session: &Session,
    portal: Option<Result<u32, String>>,
    bus: Result<BusNames, String>,
) -> Vec<(String, Vec<Check>)> {
    let system = System::default();
    let account = Account::current(&system);
    let host = Host {
        nixos: system.etc.join("NIXOS").exists(),
        can_grant: rfp_adapters::outputs::serial::can_request_access(),
        desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
    };
    let mut devices = serial_checks(&system, &account, &host);
    devices.push(gamepad_check(&system, &account, &host));
    let tr = tr();
    vec![
        (tr.msg_compat_section_devices(), devices),
        (
            tr.msg_compat_section_games(),
            vec![
                services::detection_check(&system, session, &host),
                services::funlink_check(&system, session),
                services::funlink_lan_check(session),
                services::edi_check(&system, session),
            ],
        ),
        (
            tr.msg_compat_section_desktop(),
            menu::menu_check(
                menu::running_appimage().as_deref(),
                &menu::DataDirs::current(),
            )
            .into_iter()
            .chain([
                shortcut_check(portal, &host),
                window_check(session.wayland),
                services::tray_check(session, &bus),
                services::notification_check(&bus),
            ])
            .collect(),
        ),
        (
            tr.msg_compat_section_storage(),
            vec![
                services::password_check(&bus, &host),
                settings_check(session, &account),
            ],
        ),
    ]
}

struct Host {
    nixos: bool,
    /// polkit can grant device access without a new login.
    can_grant: bool,
    desktop: String,
}

#[derive(Debug, Default)]
struct Group {
    name: String,
    members: Vec<String>,
}

/// The account as the system configures it now, next to the groups this
/// process got when the session started.
#[derive(Debug, Default)]
struct Account {
    name: String,
    primary: Option<u32>,
    /// Fixed at login, so a group added later is missing until the next one.
    session: BTreeSet<u32>,
    groups: BTreeMap<u32, Group>,
}

impl Account {
    fn current(system: &System) -> Self {
        let uid = rustix::process::getuid().as_raw();
        let passwd = fs::read_to_string(system.etc.join("passwd")).unwrap_or_default();
        let (name, primary) = passwd_entry(&passwd, uid)
            .map(|(name, gid)| (name, Some(gid)))
            .or_else(|| std::env::var("USER").ok().map(|name| (name, None)))
            .unwrap_or_else(|| ("$USER".into(), None));
        let mut session: BTreeSet<_> = rustix::process::getgroups()
            .unwrap_or_default()
            .into_iter()
            .map(|gid| gid.as_raw())
            .collect();
        session.insert(rustix::process::getgid().as_raw());
        Self {
            name,
            primary,
            session,
            groups: groups(&fs::read_to_string(system.etc.join("group")).unwrap_or_default()),
        }
    }

    fn group(&self, gid: u32) -> Option<&str> {
        self.groups.get(&gid).map(|group| group.name.as_str())
    }

    /// Whether the configuration puts the account in `gid`.
    fn member(&self, gid: u32) -> bool {
        self.primary == Some(gid)
            || self
                .groups
                .get(&gid)
                .is_some_and(|group| group.members.contains(&self.name))
    }
}

/// The name and primary group of `uid` in `/etc/passwd`.
fn passwd_entry(passwd: &str, uid: u32) -> Option<(String, u32)> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let entry_uid = fields.nth(1)?.parse::<u32>().ok()?;
        let gid = fields.next()?.parse().ok()?;
        (entry_uid == uid).then(|| (name.to_owned(), gid))
    })
}

fn groups(text: &str) -> BTreeMap<u32, Group> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?.to_owned();
            let gid = fields.nth(1)?.parse().ok()?;
            let members = fields
                .next()
                .unwrap_or_default()
                .split(',')
                .filter(|member| !member.is_empty())
                .map(str::to_owned)
                .collect();
            Some((gid, Group { name, members }))
        })
        .collect()
}

/// Why a device node can or cannot be opened.
#[derive(Debug, Eq, PartialEq)]
enum NodeAccess {
    Granted,
    /// The account is in the node's group, but only since this session began.
    Relogin(String),
    /// Joining this group would grant access.
    Group(String),
    /// No group grants access; only an ACL or a udev rule can.
    Denied,
}

fn node_access(path: &Path, access: Access, account: &Account) -> NodeAccess {
    if rustix::fs::access(path, access).is_ok() {
        return NodeAccess::Granted;
    }
    let Ok(metadata) = path.metadata() else {
        return NodeAccess::Denied;
    };
    let mut needed = 0;
    if access.contains(Access::READ_OK) {
        needed |= 0o040;
    }
    if access.contains(Access::WRITE_OK) {
        needed |= 0o020;
    }
    let gid = metadata.gid();
    // Root's group and the overflow group never are a sensible fix.
    let group = account
        .group(gid)
        .filter(|name| !matches!(*name, "root" | "nogroup" | "nobody"));
    match group {
        Some(group) if metadata.mode() & needed == needed => {
            if account.member(gid) && !account.session.contains(&gid) {
                NodeAccess::Relogin(group.to_owned())
            } else {
                NodeAccess::Group(group.to_owned())
            }
        }
        _ => NodeAccess::Denied,
    }
}

fn relogin_step(group: &str) -> Step {
    Step::Text(tr().msg_compat_relogin_step(group))
}

fn join_group_steps(group: &str, account: &Account, host: &Host) -> [Step; 2] {
    if host.nixos {
        [
            Step::Text(tr().msg_compat_join_group_nixos(group)),
            Step::Command(format!(
                "users.users.{}.extraGroups = [ \"{group}\" ];",
                account.name
            )),
        ]
    } else {
        [
            Step::Text(tr().msg_compat_join_group(group)),
            Step::Command(format!("sudo usermod -aG {group} {}", account.name)),
        ]
    }
}

/// A USB or Bluetooth serial port under `/dev`, and its product name.
struct SerialPort {
    path: PathBuf,
    product: Option<String>,
}

/// Serial ports backed by hardware. Built-in `ttyS` ports are left out: most
/// computers list several that have nothing connected.
fn serial_ports(system: &System) -> Vec<SerialPort> {
    let Ok(entries) = fs::read_dir(system.sys.join("class/tty")) else {
        return Vec::new();
    };
    let mut ports: Vec<_> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let device = entry.path().join("device").canonicalize().ok()?;
            let usb = device.components().any(|part| {
                part.as_os_str()
                    .to_str()
                    .is_some_and(|part| part.starts_with("usb"))
            });
            let serial = usb
                || ["ttyUSB", "ttyACM", "rfcomm"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix));
            let path = system.dev.join(&name);
            let node = path.metadata().ok()?;
            (serial && node.file_type().is_char_device()).then(|| SerialPort {
                product: product(&device),
                path,
            })
        })
        .collect();
    ports.sort_by(|a, b| a.path.cmp(&b.path));
    ports
}

/// The USB product name of a port's interface or device.
fn product(device: &Path) -> Option<String> {
    device.ancestors().take(4).find_map(|directory| {
        fs::read_to_string(directory.join("product"))
            .ok()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
    })
}

fn serial_checks(system: &System, account: &Account, host: &Host) -> Vec<Check> {
    let tr = tr();
    let title = tr.msg_compat_serial_title();
    let ports = serial_ports(system);
    if ports.is_empty() {
        return vec![
            Check::new(title, tr.msg_compat_serial_none(), State::Idle)
                .status(tr.msg_compat_status_no_device()),
        ];
    }
    ports
        .into_iter()
        .map(|port| {
            let detail = match &port.product {
                Some(product) => format!("{} · {product}", port.path.display()),
                None => port.path.display().to_string(),
            };
            let access = node_access(&port.path, Access::READ_OK | Access::WRITE_OK, account);
            if access == NodeAccess::Granted {
                return Check::new(title.clone(), detail, State::Ready);
            }
            let mut check = Check::new(title.clone(), detail, State::Blocked)
                .impact(tr.msg_compat_serial_impact());
            match &access {
                NodeAccess::Relogin(group) => check.steps.push(relogin_step(group)),
                NodeAccess::Group(group) if host.nixos => {
                    check.steps.extend([
                        Step::Text(tr.msg_compat_serial_seat_step()),
                        Step::Command("programs.rustyfunplayer.serialSeatAccess = true;".into()),
                        Step::Text(tr.msg_compat_serial_group_step(group)),
                        Step::Command(format!(
                            "programs.rustyfunplayer.serialUsers = [ \"{}\" ];",
                            account.name
                        )),
                    ]);
                }
                NodeAccess::Group(group) => {
                    check.steps.extend(join_group_steps(group, account, host));
                }
                NodeAccess::Granted | NodeAccess::Denied => {}
            }
            if host.can_grant {
                check
                    .steps
                    .push(Step::Text(tr.msg_compat_serial_grant_step()));
                check.action = Some(Action::GrantSerial(port.path));
            } else if check.steps.is_empty() {
                check
                    .steps
                    .push(Step::Text(tr.msg_compat_serial_ask_admin()));
            }
            check
        })
        .collect()
}

/// Event nodes udev marks as joysticks, which is how gilrs finds gamepads.
fn gamepads(system: &System) -> Vec<(PathBuf, String)> {
    let Ok(entries) = fs::read_dir(system.dev.join("input")) else {
        return Vec::new();
    };
    let mut pads: Vec<_> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.starts_with("event").then_some(())?;
            let device = entry.metadata().ok()?.rdev();
            let properties = fs::read_to_string(system.udev.join(format!(
                "c{}:{}",
                rustix::fs::major(device),
                rustix::fs::minor(device)
            )))
            .ok()?;
            is_joystick(&properties).then_some(())?;
            let label = fs::read_to_string(
                system
                    .sys
                    .join("class/input")
                    .join(&name)
                    .join("device/name"),
            )
            .map(|label| label.trim().to_owned())
            .unwrap_or_else(|_| name.clone());
            Some((entry.path(), label))
        })
        .collect();
    pads.sort();
    pads
}

fn is_joystick(udev_properties: &str) -> bool {
    udev_properties
        .lines()
        .any(|line| line == "E:ID_INPUT_JOYSTICK=1")
}

fn gamepad_check(system: &System, account: &Account, host: &Host) -> Check {
    let tr = tr();
    let title = tr.msg_compat_gamepad_title();
    let pads = gamepads(system);
    if pads.is_empty() {
        return Check::new(title, tr.msg_compat_gamepad_none(), State::Idle)
            .status(tr.msg_compat_status_no_device());
    }
    let mut blocked = Vec::new();
    let mut group = None;
    let mut relogin = false;
    for (path, label) in &pads {
        match node_access(path, Access::READ_OK, account) {
            NodeAccess::Granted => {}
            NodeAccess::Relogin(name) => {
                relogin = true;
                group = Some(name);
                blocked.push(label.as_str());
            }
            NodeAccess::Group(name) => {
                group = Some(name);
                blocked.push(label.as_str());
            }
            NodeAccess::Denied => blocked.push(label.as_str()),
        }
    }
    if blocked.is_empty() {
        let labels: Vec<_> = pads.iter().map(|(_, label)| label.as_str()).collect();
        return Check::new(title, labels.join(", "), State::Ready);
    }
    let mut check = Check::new(title, blocked.join(", "), State::Blocked)
        .impact(tr.msg_compat_gamepad_impact());
    match group {
        Some(group) if relogin => check.steps.push(relogin_step(&group)),
        group => {
            check
                .steps
                .push(Step::Text(tr.msg_compat_gamepad_session_step()));
            if let Some(group) = group {
                check
                    .steps
                    .push(Step::Text(tr.msg_compat_gamepad_group_step(&group)));
                check.steps.extend(join_group_steps(&group, account, host));
            }
        }
    }
    check
}

/// The portal backend package that offers global shortcuts on a desktop.
fn portal_package(desktop: &str) -> Option<&'static str> {
    desktop
        .split(':')
        .find_map(|name| match name.to_ascii_lowercase().as_str() {
            "kde" => Some("xdg-desktop-portal-kde"),
            "gnome" => Some("xdg-desktop-portal-gnome"),
            "hyprland" => Some("xdg-desktop-portal-hyprland"),
            _ => None,
        })
}

fn shortcut_check(portal: Option<Result<u32, String>>, host: &Host) -> Check {
    let tr = tr();
    let title = tr.msg_compat_shortcuts_title();
    let Some(portal) = portal else {
        return Check::new(title, tr.msg_compat_shortcuts_xorg(), State::Ready);
    };
    if portal.is_ok() {
        return Check::new(title, tr.msg_compat_shortcuts_portal(), State::Ready);
    }
    let check = Check::new(title, tr.msg_compat_shortcuts_no_portal(), State::Limited)
        .impact(tr.msg_compat_shortcuts_impact());
    let Some(package) = portal_package(&host.desktop) else {
        return check.steps([Step::Text(tr.msg_compat_shortcuts_backend_step())]);
    };
    if host.nixos {
        check.steps([
            Step::Text(tr.msg_compat_shortcuts_nixos_step(package)),
            Step::Command(format!(
                "xdg.portal = {{ enable = true; extraPortals = [ pkgs.{package} ]; }};"
            )),
        ])
    } else {
        check.steps([Step::Text(tr.msg_compat_shortcuts_install_step(package))])
    }
}

fn window_check(wayland: bool) -> Check {
    let tr = tr();
    let title = tr.msg_compat_window_title();
    if !wayland {
        return Check::new(title, tr.msg_compat_window_xorg(), State::Ready);
    }
    Check::new(title, tr.msg_compat_window_wayland(), State::Limited)
        .impact(tr.msg_compat_window_impact())
        .steps([
            Step::Text(tr.msg_compat_window_step()),
            Step::Command(crate::APP_ID.into()),
        ])
}

fn settings_check(session: &Session, account: &Account) -> Check {
    let tr = tr();
    let title = tr.msg_compat_settings_title();
    if session.managed {
        return Check::new(title, tr.msg_compat_settings_managed(), State::Limited)
            .status(tr.msg_compat_status_read_only())
            .impact(tr.msg_compat_settings_managed_impact())
            .steps([Step::Text(tr.msg_compat_settings_managed_step())]);
    }
    let Some(profile) = &session.profile else {
        return Check::new(title, tr.msg_compat_settings_not_saved(), State::Idle);
    };
    // The file may not exist before the first save; its folder must be writable then.
    let target = profile
        .ancestors()
        .find(|path| path.exists())
        .unwrap_or(profile);
    let folder = profile.parent().unwrap_or(profile);
    if rustix::fs::access(target, Access::WRITE_OK).is_ok()
        && (target != profile || rustix::fs::access(folder, Access::WRITE_OK).is_ok())
    {
        return Check::new(title, profile.display().to_string(), State::Ready);
    }
    Check::new(title, profile.display().to_string(), State::Blocked)
        .impact(tr.msg_compat_settings_lost_impact())
        .steps([
            Step::Text(tr.msg_compat_settings_chown_step()),
            Step::Command(format!(
                "sudo chown -R {}: {}",
                account.name,
                shell_quote(&folder.display().to_string())
            )),
        ])
}

fn shell_quote(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-+:@".contains(c))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> Account {
        Account {
            name: "alice".into(),
            primary: Some(100),
            session: [100].into(),
            groups: groups("users:x:100:\ndialout:x:27:bob,alice\ninput:x:174:\n"),
        }
    }

    fn host(nixos: bool) -> Host {
        Host {
            nixos,
            can_grant: false,
            desktop: String::new(),
        }
    }

    #[test]
    fn passwd_and_group_entries_are_parsed() {
        let passwd = "root:x:0:0::/root:/bin/sh\nalice:x:1000:100::/home/alice:/bin/zsh\n";
        assert_eq!(passwd_entry(passwd, 1000), Some(("alice".into(), 100)));
        assert_eq!(passwd_entry(passwd, 1001), None);
        let account = account();
        assert_eq!(account.group(27), Some("dialout"));
        assert!(account.member(27));
        assert!(account.member(100));
        assert!(!account.member(174));
    }

    #[test]
    fn udev_joystick_property_is_exact() {
        assert!(is_joystick("E:ID_INPUT=1\nE:ID_INPUT_JOYSTICK=1\n"));
        assert!(!is_joystick("E:ID_INPUT=1\nE:ID_INPUT_KEYBOARD=1\n"));
    }

    #[test]
    fn group_guidance_follows_the_distribution() {
        let account = account();
        let [_, command] = join_group_steps("dialout", &account, &host(false));
        assert_eq!(
            command,
            Step::Command("sudo usermod -aG dialout alice".into())
        );
        let [_, command] = join_group_steps("input", &account, &host(true));
        assert_eq!(
            command,
            Step::Command("users.users.alice.extraGroups = [ \"input\" ];".into())
        );
    }

    #[test]
    fn readable_nodes_are_granted() -> Result<(), Box<dyn std::error::Error>> {
        let file = tempfile::NamedTempFile::new()?;
        assert_eq!(
            node_access(file.path(), Access::READ_OK, &account()),
            NodeAccess::Granted
        );
        Ok(())
    }

    #[test]
    fn missing_portal_names_the_desktop_backend() {
        let mut nixos = host(true);
        nixos.desktop = "Hyprland".into();
        let check = shortcut_check(Some(Err("no portal".into())), &nixos);
        assert_eq!(check.state, State::Limited);
        assert!(check.steps.iter().any(|step| matches!(
            step,
            Step::Command(command) if command.contains("pkgs.xdg-desktop-portal-hyprland")
        )));
        assert_eq!(
            portal_package("ubuntu:GNOME"),
            Some("xdg-desktop-portal-gnome")
        );
        assert_eq!(portal_package("sway"), None);
        assert_eq!(shortcut_check(None, &nixos).state, State::Ready);
        assert_eq!(shortcut_check(Some(Ok(1)), &nixos).state, State::Ready);
    }

    #[test]
    fn serial_ports_come_from_sysfs() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let system = System {
            root: root.path().into(),
            proc: root.path().join("proc"),
            etc: root.path().join("etc"),
            sys: root.path().join("sys"),
            dev: "/dev".into(),
            udev: root.path().join("udev"),
        };
        // `/dev/null` stands in for a character device node of each name.
        let usb = root.path().join("sys/devices/pci0/usb1/1-2/1-2:1.0");
        fs::create_dir_all(&usb)?;
        fs::write(usb.join("../product"), "CH340 serial converter\n")?;
        let tty = root.path().join("sys/class/tty/null");
        fs::create_dir_all(&tty)?;
        std::os::unix::fs::symlink(&usb, tty.join("device"))?;
        let ports = serial_ports(&system);
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0].path, Path::new("/dev/null"));
        assert_eq!(ports[0].product.as_deref(), Some("CH340 serial converter"));
        Ok(())
    }

    #[test]
    fn shell_quotes_only_unsafe_paths() {
        assert_eq!(shell_quote("/home/alice/.config"), "/home/alice/.config");
        assert_eq!(shell_quote("/home/a b/it's"), "'/home/a b/it'\\''s'");
    }
}
