//! What the kernel and the desktop's services let RustyFunPlayer see: other
//! programs in `/proc`, network ports and the session bus.

use std::{
    fs,
    io::ErrorKind,
    net::{Ipv4Addr, TcpListener},
    os::unix::fs::MetadataExt,
    path::Path,
};

use rfp_adapters::sources::funlink::{
    FIRST_PORT, LAN_PORT, LAN_PORT_VARIABLE, MDNS_PORT, PORT_COUNT, PORT_VARIABLE,
};

use super::{BusNames, Check, Host, Session, State, Step, System};
use crate::i18n::tr;

/// The PID namespace every process outside a sandbox or container shares.
/// The kernel gives it this fixed inode.
const INIT_PID_NAMESPACE: &str = "pid:[4026531836]";
/// The user namespace of processes outside one, with its fixed inode.
const INIT_USER_NAMESPACE: &str = "user:[4026531837]";
/// `CAP_NET_BIND_SERVICE`, which allows listening on ports below 1024.
const BIND_SERVICE: u32 = 10;
const SECRETS: &str = "org.freedesktop.secrets";
const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const TRAY_WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// The kind of sandbox RustyFunPlayer runs in, named for the guidance.
fn sandbox(system: &System) -> Option<String> {
    if system.root.join(".flatpak-info").exists() {
        Some(tr().msg_compat_sandbox_flatpak())
    } else if std::env::var_os("SNAP").is_some() {
        Some(tr().msg_compat_sandbox_snap())
    } else if system.root.join("run/.containerenv").exists()
        || system.root.join(".dockerenv").exists()
        || std::env::var_os("container").is_some()
    {
        Some(tr().msg_compat_sandbox_container())
    } else {
        None
    }
}

/// The options `/proc` is mounted with, such as `rw,hidepid=invisible`.
fn proc_options(mountinfo: &str) -> Option<String> {
    mountinfo.lines().find_map(|line| {
        let (mount, filesystem) = line.split_once(" - ")?;
        let point = mount.split(' ').nth(4)?;
        let mut fields = filesystem.split(' ');
        (point == "/proc" && fields.next()? == "proc")
            .then(|| fields.nth(1).unwrap_or_default().to_owned())
    })
}

fn mount_options(system: &System) -> String {
    proc_options(&fs::read_to_string(system.proc.join("self/mountinfo")).unwrap_or_default())
        .unwrap_or_default()
}

/// The user's other processes that `/proc` lists, and those whose program,
/// folder and environment the detector can read, as it does for games.
#[derive(Debug, Default, Eq, PartialEq)]
struct Processes {
    visible: usize,
    readable: usize,
}

fn processes(proc: &Path) -> Processes {
    let uid = rustix::process::getuid().as_raw();
    let own = std::process::id();
    let mut processes = Processes::default();
    let Ok(entries) = fs::read_dir(proc) else {
        return processes;
    };
    for entry in entries.flatten() {
        let pid = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok());
        if pid.is_none_or(|pid| pid == own)
            || entry.metadata().map_or(true, |meta| meta.uid() != uid)
        {
            continue;
        }
        processes.visible += 1;
        let directory = entry.path();
        if fs::read_link(directory.join("exe")).is_ok()
            && fs::read_link(directory.join("cwd")).is_ok()
            && fs::File::open(directory.join("environ")).is_ok()
        {
            processes.readable += 1;
        }
    }
    processes
}

/// How to detect games when RustyFunPlayer cannot see them itself.
fn outside_detector_steps(sandbox: &str, host: &Host) -> Vec<Step> {
    let tr = tr();
    let mut steps = vec![Step::Text(tr.msg_compat_detector_outside_step(sandbox))];
    if host.nixos {
        steps.push(Step::Command(
            "programs.rustyfunplayer.gameDetection.service.enable = true;".into(),
        ));
    } else {
        steps.push(Step::Command("rustyfunplayer-detect --notify".into()));
        steps.push(Step::Text(tr.msg_compat_detector_native_step(sandbox)));
    }
    steps
}

pub(super) fn detection_check(system: &System, session: &Session, host: &Host) -> Check {
    let tr = tr();
    let title = tr.msg_compat_detection_title();
    let impact = tr.msg_compat_detection_impact();
    if !session.detect_games && !session.detect_apps {
        return Check::new(title, tr.msg_compat_detection_off(), State::Idle)
            .status(tr.msg_common_off());
    }
    let namespace = fs::read_link(system.proc.join("self/ns/pid")).ok();
    if namespace.is_some_and(|namespace| namespace != Path::new(INIT_PID_NAMESPACE)) {
        let sandbox = sandbox(system).unwrap_or_else(|| tr.msg_compat_sandbox_container());
        return Check::new(
            title,
            tr.msg_compat_detection_sandboxed(&sandbox),
            State::Blocked,
        )
        .impact(impact)
        .steps(outside_detector_steps(&sandbox, host));
    }
    let detector = if session.detector_child {
        tr.msg_compat_detector_child()
    } else if crate::app::funlink::detector_running() {
        tr.msg_compat_detector_running()
    } else {
        return Check::new(title, tr.msg_compat_detector_missing(), State::Blocked)
            .impact(impact)
            .steps([
                Step::Text(tr.msg_compat_detector_install_step()),
                Step::Text(tr.msg_compat_detector_log_step()),
            ]);
    };
    let processes = processes(&system.proc);
    let user_namespace = fs::read_link(system.proc.join("self/ns/user")).ok();
    if processes.readable > 0
        && processes.readable < processes.visible
        && user_namespace.is_some_and(|namespace| namespace != Path::new(INIT_USER_NAMESPACE))
    {
        let count = |count: usize| tr.integer(i64::try_from(count).unwrap_or(i64::MAX));
        return Check::new(
            title,
            tr.msg_compat_detection_partial(
                count(processes.readable),
                count(processes.visible),
                detector,
            ),
            State::Limited,
        )
        .impact(tr.msg_compat_detection_namespace_impact())
        .steps([Step::Text(tr.msg_compat_detection_namespace_step())]);
    }
    if processes.readable > 0 {
        // Programs that drop their dump permission, such as ssh-agent, always stay
        // hidden; the detector does not need them.
        return Check::new(title, tr.msg_compat_detection_ready(detector), State::Ready);
    }
    let options = mount_options(system);
    let (detail, mut steps) = if processes.visible == 0 {
        (
            tr.msg_compat_proc_none(),
            vec![Step::Text(tr.msg_compat_proc_mount_step(options))],
        )
    } else {
        (tr.msg_compat_proc_hidden(), Vec::new())
    };
    steps.extend([
        Step::Text(tr.msg_compat_proc_policy_step()),
        Step::Command(
            "sudo journalctl -k --since -10min --grep 'apparmor=\"DENIED\"|avc: +denied'".into(),
        ),
        Step::Text(tr.msg_compat_proc_ptrace_step()),
    ]);
    Check::new(title, detail, State::Blocked)
        .impact(impact)
        .steps(steps)
}

pub(super) fn funlink_check(system: &System, session: &Session) -> Check {
    let tr = tr();
    let title = tr.msg_compat_funlink_title();
    let Some(port) = session.funlink else {
        return Check::new(title, tr.msg_compat_funlink_off(), State::Idle)
            .status(tr.msg_common_off());
    };
    let Some(port) = port else {
        let last = FIRST_PORT + PORT_COUNT - 1;
        return Check::new(title, tr.msg_compat_funlink_not_listening(), State::Blocked)
            .impact(tr.msg_compat_funlink_announce_impact())
            .steps([Step::Text(tr.msg_compat_funlink_ports_step(
                FIRST_PORT.to_string(),
                last.to_string(),
                PORT_VARIABLE,
            ))]);
    };
    let port = port.to_string();
    if fs::read_to_string(system.proc.join("net/tcp")).is_ok() {
        return Check::new(
            title,
            tr.msg_compat_funlink_listening_private(port),
            State::Ready,
        );
    }
    let reason = if mount_options(system)
        .split(',')
        .any(|option| option == "subset=pid")
    {
        tr.msg_compat_funlink_subset_pid()
    } else {
        tr.msg_compat_funlink_hidden_tcp()
    };
    Check::new(title, tr.msg_compat_funlink_listening(port), State::Limited)
        .impact(tr.msg_compat_funlink_others_impact())
        .steps([Step::Text(reason)])
}

pub(super) fn funlink_lan_check(session: &Session) -> Check {
    let tr = tr();
    let title = tr.msg_compat_funlink_lan_title();
    let Some(lan) = &session.funlink_lan else {
        return Check::new(title, tr.msg_compat_funlink_lan_off(), State::Idle)
            .status(tr.msg_common_off())
            .steps([Step::Text(tr.msg_compat_funlink_lan_enable_step())]);
    };
    let firewall = Step::Text(
        tr.msg_compat_funlink_lan_firewall_step(LAN_PORT.to_string(), MDNS_PORT.to_string()),
    );
    match &lan.ports {
        Ok(ports) => {
            let count = |n: usize| tr.integer(i64::try_from(n).unwrap_or(i64::MAX));
            Check::new(
                title,
                tr.msg_compat_funlink_lan_listening(
                    ports.beacon.to_string(),
                    ports.mdns.to_string(),
                    count(lan.peers),
                    count(lan.hosts),
                ),
                State::Ready,
            )
            .steps([firewall])
        }
        Err(error) => Check::new(
            title,
            tr.msg_compat_funlink_lan_failed(error.clone()),
            State::Blocked,
        )
        .impact(tr.msg_compat_funlink_lan_impact())
        .steps([
            Step::Text(
                tr.msg_compat_funlink_lan_port_step(LAN_PORT.to_string(), LAN_PORT_VARIABLE),
            ),
            firewall,
        ]),
    }
}

/// Whether this process may listen on ports below the unprivileged start.
fn binds_privileged_ports(status: &str) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("CapEff:"))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .is_some_and(|mask| mask & (1 << BIND_SERVICE) != 0)
}

pub(super) fn edi_check(system: &System, session: &Session) -> Check {
    let tr = tr();
    let title = tr.msg_compat_edi_title();
    let impact = tr.msg_compat_edi_impact();
    let port = session.edi_port;
    let shown = port.to_string();
    if session.edi_listening {
        return Check::new(title, tr.msg_compat_edi_listening(&shown), State::Ready);
    }
    let choose = |from: u16| Step::Text(tr.msg_compat_edi_choose_step(from.to_string()));
    let unprivileged =
        fs::read_to_string(system.proc.join("sys/net/ipv4/ip_unprivileged_port_start"))
            .ok()
            .and_then(|start| start.trim().parse().ok())
            .unwrap_or(1024);
    let privileged = || {
        Check::new(
            title.clone(),
            tr.msg_compat_edi_privileged(&shown),
            State::Blocked,
        )
        .impact(impact.clone())
        .steps([choose(unprivileged)])
    };
    if port < unprivileged
        && !binds_privileged_ports(
            &fs::read_to_string(system.proc.join("self/status")).unwrap_or_default(),
        )
    {
        return privileged();
    }
    // Only a listener shows whether another program holds the port.
    match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
        Ok(_) => Check::new(title.clone(), tr.msg_compat_edi_free(&shown), State::Ready),
        Err(error) if error.kind() == ErrorKind::AddrInUse => Check::new(
            title.clone(),
            tr.msg_compat_edi_in_use(&shown),
            State::Blocked,
        )
        .impact(impact.clone())
        .steps([
            Step::Text(tr.msg_compat_edi_find_step()),
            Step::Command(format!("ss -ltnp 'sport = :{port}'")),
            Step::Text(tr.msg_compat_edi_close_step()),
        ]),
        Err(error) if error.kind() == ErrorKind::PermissionDenied => privileged(),
        Err(error) => Check::new(
            title.clone(),
            tr.msg_compat_edi_error(&shown, error.to_string()),
            State::Limited,
        ),
    }
}

fn bus_unavailable(title: String, error: &str) -> Check {
    let tr = tr();
    Check::new(title, tr.msg_compat_bus_unavailable(), State::Blocked)
        .steps([Step::Text(tr.msg_compat_bus_step(error))])
}

fn offered(names: &BusNames, name: &str) -> bool {
    names.running.contains(name) || names.activatable.contains(name)
}

pub(super) fn tray_check(session: &Session, bus: &Result<BusNames, String>) -> Check {
    let tr = tr();
    let title = tr.msg_compat_tray_title();
    if !session.tray {
        return Check::new(title, tr.msg_compat_tray_off(), State::Idle)
            .status(tr.msg_common_off());
    }
    match bus {
        Err(error) => bus_unavailable(title, error),
        Ok(names) if names.running.contains(TRAY_WATCHER) => {
            Check::new(title, tr.msg_compat_tray_shown(), State::Ready)
        }
        Ok(_) => Check::new(title, tr.msg_compat_tray_no_host(), State::Limited)
            .impact(tr.msg_compat_tray_impact())
            .steps([Step::Text(tr.msg_compat_tray_step())]),
    }
}

pub(super) fn notification_check(bus: &Result<BusNames, String>) -> Check {
    let tr = tr();
    let title = tr.msg_compat_notify_title();
    match bus {
        Err(error) => bus_unavailable(title, error),
        Ok(names) if offered(names, NOTIFICATIONS) => {
            Check::new(title, tr.msg_compat_notify_running(), State::Ready)
        }
        Ok(_) => Check::new(title, tr.msg_compat_notify_none(), State::Limited)
            .impact(tr.msg_compat_notify_impact())
            .steps([Step::Text(tr.msg_compat_notify_step())]),
    }
}

pub(super) fn password_check(bus: &Result<BusNames, String>, host: &Host) -> Check {
    let tr = tr();
    let title = tr.msg_compat_password_title();
    match bus {
        Err(error) => bus_unavailable(title, error),
        Ok(names) if names.running.contains(SECRETS) => {
            Check::new(title, tr.msg_compat_password_running(), State::Ready)
        }
        Ok(names) if names.activatable.contains(SECRETS) => {
            Check::new(title, tr.msg_compat_password_activatable(), State::Ready)
        }
        Ok(_) => {
            let check = Check::new(title, tr.msg_compat_password_none(), State::Blocked)
                .impact(tr.msg_compat_password_impact())
                .steps([Step::Text(tr.msg_compat_password_step())]);
            if host.nixos {
                check.steps([Step::Command(
                    "services.gnome.gnome-keyring.enable = true;".into(),
                )])
            } else {
                check
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proc_mount_options_come_from_mountinfo() {
        let mountinfo = "22 1 0:21 / /sys rw,nosuid - sysfs sysfs rw\n\
                         23 1 0:22 / /proc rw,nosuid,nodev,noexec - proc proc rw,hidepid=invisible,subset=pid\n";
        assert_eq!(
            proc_options(mountinfo).as_deref(),
            Some("rw,hidepid=invisible,subset=pid")
        );
        assert_eq!(proc_options("22 1 0:21 / /sys rw - sysfs sysfs rw\n"), None);
    }

    #[test]
    fn bind_service_capability_is_read_from_the_effective_set() {
        assert!(binds_privileged_ports(
            "Name:\tx\nCapEff:\t0000000000000400\n"
        ));
        assert!(!binds_privileged_ports("CapEff:\t0000000000000000\n"));
        assert!(!binds_privileged_ports(""));
    }

    #[test]
    fn own_processes_are_readable() -> std::io::Result<()> {
        // The test runner's own threads do not count, but a child does.
        let mut child = std::process::Command::new("sleep").arg("5").spawn()?;
        let found = processes(Path::new("/proc"));
        let _ = child.kill();
        let _ = child.wait();
        assert!(found.visible >= 1);
        assert!(found.readable >= 1);
        Ok(())
    }

    #[test]
    fn missing_services_explain_what_breaks() {
        let host = Host {
            nixos: true,
            can_grant: false,
            desktop: String::new(),
        };
        let none = Ok(BusNames::default());
        let check = password_check(&none, &host);
        assert_eq!(check.state, State::Blocked);
        assert!(
            check
                .steps
                .iter()
                .any(|step| matches!(step, Step::Command(_)))
        );
        let mut names = BusNames::default();
        names.activatable.insert(SECRETS.into());
        names.activatable.insert(NOTIFICATIONS.into());
        let some = Ok(names);
        assert_eq!(password_check(&some, &host).state, State::Ready);
        assert_eq!(notification_check(&some).state, State::Ready);
        // A tray host must run; D-Bus cannot start one.
        let session = Session {
            tray: true,
            ..Session::default()
        };
        assert_eq!(tray_check(&session, &some).state, State::Limited);
        assert_eq!(
            tray_check(&session, &Err("no bus".into())).state,
            State::Blocked
        );
    }

    #[test]
    fn funlink_lan_reports_off_listening_and_failure() {
        use crate::app::compatibility::Lan;
        use rfp_adapters::sources::funlink::LanPorts;
        let off = Session::default();
        assert_eq!(funlink_lan_check(&off).state, State::Idle);
        let listening = Session {
            funlink_lan: Some(Lan {
                ports: Ok(LanPorts {
                    beacon: LAN_PORT,
                    mdns: MDNS_PORT,
                    sender: 40000,
                }),
                hosts: 1,
                peers: 2,
            }),
            ..Session::default()
        };
        let check = funlink_lan_check(&listening);
        assert_eq!(check.state, State::Ready);
        assert!(check.detail.contains(&LAN_PORT.to_string()));
        let failed = Session {
            funlink_lan: Some(Lan {
                ports: Err("Address in use".into()),
                hosts: 0,
                peers: 0,
            }),
            ..Session::default()
        };
        let check = funlink_lan_check(&failed);
        assert_eq!(check.state, State::Blocked);
        assert!(check.detail.contains("Address in use"));
        assert!(check.impact.is_some());
    }
}
