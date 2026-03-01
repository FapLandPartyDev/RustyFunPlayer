//! The running IVE Companions: whether they listen where the bridge expects
//! them, and restarting them the way they were started, so they read a port
//! the bridge moved.

use std::{
    ffi::OsString,
    fs,
    os::unix::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use rfp_adapters::sources::ive::companion::PROGRAM;

/// How long a Companion gets to exit before it is killed.
const EXIT: Duration = Duration::from_secs(5);
/// A restarted Companion that fails within this long did not start.
const FAILED_START: Duration = Duration::from_secs(30);
/// The session's display and bus, which a restarted Companion needs and a
/// user service may lack.
const SESSION: [&str; 6] = [
    "WAYLAND_DISPLAY",
    "DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_TYPE",
];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Launch {
    Flatpak {
        app: String,
        user: bool,
        args: Vec<OsString>,
    },
    Native {
        program: PathBuf,
        args: Vec<OsString>,
    },
}

/// A running Companion and how it was started.
#[derive(Clone, Debug)]
pub struct Running {
    pub pid: u32,
    launch: Launch,
    session: Vec<(OsString, OsString)>,
}

/// The Companions running now.
pub fn running() -> Vec<Running> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(read)
        .collect()
}

fn read(pid: u32) -> Option<Running> {
    let folder = PathBuf::from(format!("/proc/{pid}"));
    if fs::read_to_string(folder.join("comm")).ok()?.trim_end() != PROGRAM {
        return None;
    }
    let mut args = fs::read(folder.join("cmdline"))
        .ok()?
        .split(|byte| *byte == 0)
        .map(|arg| OsString::from_vec(arg.to_vec()))
        .collect::<Vec<_>>();
    if args.last().is_some_and(|arg| arg.is_empty()) {
        args.pop();
    }
    let args = args.split_off(1.min(args.len()));
    let environment: Vec<(OsString, OsString)> = fs::read(folder.join("environ"))
        .unwrap_or_default()
        .split(|byte| *byte == 0)
        .filter_map(|pair| {
            let at = pair.iter().position(|byte| *byte == b'=')?;
            Some((
                OsString::from_vec(pair[..at].to_vec()),
                OsString::from_vec(pair[at + 1..].to_vec()),
            ))
        })
        .collect();
    let variable = |name: &str| {
        environment
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    let (launch, sandboxed) = match fs::read_to_string(folder.join("root/.flatpak-info")) {
        Ok(info) => (flatpak(&info, args)?, true),
        Err(_) => {
            // An AppImage runs from a mount that goes away when it exits.
            let program = variable("APPIMAGE").map(PathBuf::from).or_else(|| {
                let exe = fs::read_link(folder.join("exe")).ok()?;
                let exe = exe.to_string_lossy();
                Some(PathBuf::from(
                    exe.strip_suffix(" (deleted)").unwrap_or(&exe),
                ))
            })?;
            (Launch::Native { program, args }, false)
        }
    };
    // Inside the sandbox, the bus and the X authority have other paths.
    let session = SESSION
        .iter()
        .filter(|name| !sandboxed || matches!(**name, "WAYLAND_DISPLAY" | "DISPLAY"))
        .filter_map(|name| Some((OsString::from(name), variable(name)?)))
        .collect();
    Some(Running {
        pid,
        launch,
        session,
    })
}

/// The Flatpak named in a sandbox's `.flatpak-info`.
fn flatpak(info: &str, args: Vec<OsString>) -> Option<Launch> {
    let mut section = "";
    let (mut app, mut user) = (None, true);
    for line in info.lines() {
        let line = line.trim();
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            section = name;
        } else if let Some((key, value)) = line.split_once('=') {
            match (section, key.trim()) {
                ("Application", "name") => app = Some(value.trim().to_owned()),
                ("Instance", "app-path") => user = !value.trim().starts_with("/var/lib/flatpak/"),
                _ => {}
            }
        }
    }
    Some(Launch::Flatpak {
        app: app?,
        user,
        args,
    })
}

/// Whether a program listens on `port` of this machine.
pub fn listening(port: u16) -> bool {
    ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .any(|table| fs::read_to_string(table).is_ok_and(|table| listens(&table, port)))
}

fn listens(table: &str, port: u16) -> bool {
    table.lines().skip(1).any(|line| {
        let mut fields = line.split_whitespace();
        let local = fields.nth(1);
        let state = fields.nth(1);
        state == Some("0A")
            && local
                .and_then(|local| local.rsplit_once(':'))
                .and_then(|(_, hex)| u16::from_str_radix(hex, 16).ok())
                == Some(port)
    })
}

impl Running {
    /// Asks the Companion to quit, and kills it when it does not.
    pub async fn stop(&self) {
        let Some(pid) = i32::try_from(self.pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        else {
            return;
        };
        let alive = || Path::new(&format!("/proc/{}", self.pid)).exists();
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
        let deadline = Instant::now() + EXIT;
        while alive() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if alive() {
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Starts the Companion again, the way it was started.
    pub fn launch(&self) {
        let (program, args): (OsString, Vec<OsString>) = match &self.launch {
            Launch::Flatpak { app, user, args } => {
                let mut command = vec![
                    "run".into(),
                    if *user { "--user" } else { "--system" }.into(),
                    app.into(),
                ];
                command.extend(args.iter().cloned());
                ("flatpak".into(), command)
            }
            Launch::Native { program, args } => (program.clone().into(), args.clone()),
        };
        // Inside a service, the Companion gets its own scope, so restarting
        // the service does not close it.
        let mut command = if std::env::var_os("INVOCATION_ID").is_some() {
            let mut command = Command::new("systemd-run");
            command.args(["--user", "--scope", "--quiet", "--collect", "--"]);
            command.arg(&program);
            command
        } else {
            Command::new(&program)
        };
        command
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .process_group(0);
        for (name, value) in &self.session {
            if std::env::var_os(name).is_none() {
                command.env(name, value);
            }
        }
        match command.spawn() {
            Ok(child) => {
                std::thread::spawn(move || report(child));
            }
            Err(error) => eprintln!(
                "cannot start the IVE Companion again with {}: {error}",
                program.to_string_lossy()
            ),
        }
    }
}

/// Reports a restarted Companion that failed right away, such as a Flatpak
/// that is no longer installed, with the last lines it wrote. Its output is
/// read throughout, so it never blocks on a full pipe.
fn report(mut child: std::process::Child) {
    use std::io::BufRead;
    let started = Instant::now();
    let mut last = std::collections::VecDeque::new();
    if let Some(stderr) = child.stderr.take() {
        for line in std::io::BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            if last.len() == 4 {
                last.pop_front();
            }
            last.push_back(line);
        }
    }
    let Ok(status) = child.wait() else {
        return;
    };
    if !status.success() && started.elapsed() < FAILED_START {
        eprintln!("the IVE Companion did not start again ({status}):");
        for line in last {
            eprintln!("  {line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sandbox_names_the_flatpak() {
        let info = "[Application]\nname=io.iveplay.companion\nruntime=runtime/org.gnome.Platform/x86_64/50\n\n[Instance]\ninstance-id=1\napp-path=/home/user/.local/share/flatpak/app/io.iveplay.companion/x86_64/master/abc/files\n";
        assert_eq!(
            flatpak(info, vec!["--minimized".into()]),
            Some(Launch::Flatpak {
                app: "io.iveplay.companion".into(),
                user: true,
                args: vec!["--minimized".into()],
            })
        );
        let system = info.replace("/home/user/.local/share/flatpak", "/var/lib/flatpak");
        assert!(matches!(
            flatpak(&system, Vec::new()),
            Some(Launch::Flatpak { user: false, .. })
        ));
        assert_eq!(flatpak("[Instance]\n", Vec::new()), None);
    }

    #[test]
    fn listening_sockets_are_found_by_port() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:B8AF 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 1 1 0 100 0 0 10 0
   1: 0100007F:B8A5 0100007F:9C40 01 00000000:00000000 00:00000000 00000000  1000        0 2 1 0 100 0 0 10 0
";
        assert!(listens(table, 47279));
        // Connected, not listening.
        assert!(!listens(table, 47269));
        assert!(!listens(table, 47270));
    }
}
