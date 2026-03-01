//! Finds running players whose web interface is on, VLC and MPC-HC or
//! MPC-BE, and a running Intiface Central, so RustyFunPlayer can offer to
//! follow the player or play on Intiface's devices. None of them announces
//! itself: each is found by its program, natively or under Wine, and the
//! port it listens on, so any port it was set to is found.

use std::path::Path;

use rfp_adapters::sources::{
    edi::{
        detect::LaunchProcess,
        processes::{self, Processes},
    },
    funlink::{Announcement, BUTTPLUG_PROTOCOL, MPC_PROTOCOL, Service, VLC_PROTOCOL},
    vlc::web_interface,
};
use serde_json::json;

use crate::offers;

/// The announcement extension that names a detected VLC's process, from
/// which RustyFunPlayer reads its password. The password itself is never
/// announced.
pub const VLC_EXTENSION: &str = "org.rustyfunplayer.vlc";

/// What a running program offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum App {
    Vlc,
    /// MPC-HC or MPC-BE, by its name.
    Mpc(&'static str),
    Intiface,
}

impl App {
    /// The program `process` runs: its command name, its program, or the
    /// program Wine runs.
    fn of(processes: &dyn Processes, pid: u32) -> Option<Self> {
        let exe = processes.executable(pid);
        let first = processes::first_argument(processes, pid);
        [
            Some(processes.command_name(pid)),
            exe.as_deref()
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().into_owned()),
            first
                .as_deref()
                .map(|first| processes::base_name(first).to_owned()),
        ]
        .into_iter()
        .flatten()
        .find_map(|name| Self::named(&name))
    }

    fn named(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        let name = name.trim_end_matches(".exe");
        if name == "vlc" {
            Some(Self::Vlc)
        } else if name.starts_with("mpc-hc") {
            Some(Self::Mpc("MPC-HC"))
        } else if name.starts_with("mpc-be") {
            Some(Self::Mpc("MPC-BE"))
        } else if name.starts_with("intiface_centr")
            || name == "intiface-engine"
            || name == "intiface_engine"
        {
            // The kernel cuts command names to 15 bytes.
            Some(Self::Intiface)
        } else {
            None
        }
    }

    /// The program's own default port, preferred when it listens on more.
    fn default_port(self) -> u16 {
        match self {
            Self::Vlc => 8080,
            Self::Mpc(_) => 13579,
            Self::Intiface => 12345,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Vlc => "VLC",
            Self::Mpc(name) => name,
            Self::Intiface => "Intiface Central",
        }
    }

    /// A short ID part, which with the port stays the same from one start
    /// to the next.
    fn slug(self) -> &'static str {
        match self {
            Self::Vlc => "vlc",
            Self::Mpc("MPC-BE") => "mpc-be",
            Self::Mpc(_) => "mpc-hc",
            Self::Intiface => "intiface",
        }
    }

    fn protocol(self) -> &'static str {
        match self {
            Self::Vlc => VLC_PROTOCOL,
            Self::Mpc(_) => MPC_PROTOCOL,
            Self::Intiface => BUTTPLUG_PROTOCOL,
        }
    }

    fn scheme(self) -> &'static str {
        match self {
            Self::Vlc | Self::Mpc(_) => "http",
            Self::Intiface => "ws",
        }
    }
}

/// A running program and where it listens.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Running {
    app: App,
    process: LaunchProcess,
    /// The port and an address that loopback reaches it on.
    port: u16,
    address: String,
}

/// Finds the programs among the user's processes that listen on a port
/// loopback reaches.
fn find(processes: &dyn Processes) -> Vec<Running> {
    processes::own_processes(processes)
        .into_iter()
        .filter_map(|pid| {
            let app = App::of(processes, pid)?;
            let ports = processes::listening_ports(processes, pid);
            let (port, address) = ports
                .iter()
                .find(|(port, _)| *port == app.default_port())
                .or_else(|| ports.first())
                .cloned()?;
            let running = Running {
                app,
                process: processes.launch(pid),
                port,
                address,
            };
            Some(running)
        })
        .collect()
}

/// Detected players and Intiface Central.
#[derive(Debug)]
pub struct Apps {
    processes: Box<dyn Processes>,
}

impl Apps {
    pub fn new() -> Self {
        Self {
            processes: processes::native(),
        }
    }

    /// The announcements of the running players and Intiface Central. A VLC
    /// is announced only while it has a password, since VLC refuses every
    /// request without one.
    pub fn scan(&self) -> Vec<Announcement> {
        let mut found: Vec<Announcement> = Vec::new();
        for running in find(&*self.processes) {
            if running.app == App::Vlc
                && web_interface::process_password(&*self.processes, running.process.pid).is_none()
            {
                continue;
            }
            let announcement = announcement(&running);
            // Several processes of one program, as under Wine, offer it once.
            if !found.iter().any(|known| known.id == announcement.id) {
                found.push(announcement);
            }
        }
        found
    }
}

fn announcement(running: &Running) -> Announcement {
    let app = running.app;
    let mut ext = serde_json::Map::new();
    if app == App::Vlc {
        ext.insert(
            VLC_EXTENSION.into(),
            json!({ "pid": running.process.pid, "start": running.process.start }),
        );
    }
    Announcement {
        id: format!("{}-{}", app.slug(), running.port),
        session: offers::launch_session(app.slug(), running.process.start, running.process.pid)
            .replace('-', ""),
        name: app.name().into(),
        version: None,
        icon: None,
        services: vec![Service {
            protocol: app.protocol().into(),
            endpoint: format!("{}://{}/", app.scheme(), running.address),
            features: Vec::new(),
        }],
        ext,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::fs::symlink,
        path::{Path, PathBuf},
    };

    use rfp_adapters::sources::edi::processes::ProcDir;

    use super::*;

    /// A process below `proc` running `first`, named `comm`, that listens on
    /// the 127.0.0.1 `ports`.
    fn process(
        proc: &Path,
        pid: u32,
        comm: &str,
        first: &str,
        ports: &[u16],
    ) -> std::io::Result<PathBuf> {
        let directory = proc.join(pid.to_string());
        fs::create_dir_all(directory.join("fd"))?;
        fs::create_dir_all(directory.join("net"))?;
        fs::write(directory.join("comm"), format!("{comm}\n"))?;
        fs::write(directory.join("cmdline"), format!("{first}\0"))?;
        fs::write(
            directory.join("stat"),
            format!("{pid} ({comm}) S 1 {pid} {pid} 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 4242 0"),
        )?;
        let localhost = format!("{:08X}", u32::from_ne_bytes([127, 0, 0, 1]));
        let mut tcp = String::from(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n",
        );
        for (fd, port) in ports.iter().enumerate() {
            let inode = u64::from(pid) * 100 + fd as u64;
            symlink(
                format!("socket:[{inode}]"),
                directory.join("fd").join(fd.to_string()),
            )?;
            tcp.push_str(&format!(
                "   0: {localhost}:{port:04X} 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 {inode} 1 0000000000000000 100 0 0 10 0\n"
            ));
        }
        fs::write(directory.join("net/tcp"), tcp)?;
        fs::write(directory.join("net/tcp6"), "")?;
        Ok(directory)
    }

    #[test]
    fn programs_are_found_by_name_natively_or_under_wine() {
        for (name, app) in [
            ("vlc", Some(App::Vlc)),
            ("mpc-hc64.exe", Some(App::Mpc("MPC-HC"))),
            ("MPC-BE64.EXE", Some(App::Mpc("MPC-BE"))),
            ("intiface_centra", Some(App::Intiface)),
            ("intiface_central", Some(App::Intiface)),
            ("intiface-engine", Some(App::Intiface)),
            ("vlc-cache-gen", None),
            ("mpv", None),
        ] {
            assert_eq!(App::named(name), app, "{name}");
        }
    }

    #[test]
    fn listening_programs_are_announced_on_their_port() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        fs::create_dir(proc.path().join("self"))?;
        // MPC-HC under Wine, which listens on its default port among others.
        process(
            proc.path(),
            300,
            "mpc-hc64.exe",
            "C:\\Program Files\\MPC-HC\\mpc-hc64.exe",
            &[9000, 13579],
        )?;
        // Intiface Central on another port, and one without a server.
        process(
            proc.path(),
            301,
            "intiface_centra",
            "/opt/intiface_central",
            &[12346],
        )?;
        process(
            proc.path(),
            302,
            "intiface_centra",
            "/opt/intiface_central",
            &[],
        )?;
        let apps = Apps {
            processes: Box::new(ProcDir::new(proc.path())),
        };
        let found = apps.scan();
        let endpoints: Vec<(&str, &str, &str)> = found
            .iter()
            .map(|offer| {
                (
                    offer.id.as_str(),
                    offer.services[0].protocol.as_str(),
                    offer.services[0].endpoint.as_str(),
                )
            })
            .collect();
        assert_eq!(
            endpoints,
            [
                ("mpc-hc-13579", MPC_PROTOCOL, "http://127.0.0.1:13579/"),
                ("intiface-12346", BUTTPLUG_PROTOCOL, "ws://127.0.0.1:12346/"),
            ]
        );
        for offer in &found {
            assert_eq!(offer.validate(), Ok(()));
        }
        Ok(())
    }

    #[test]
    fn vlc_is_announced_only_with_a_password_and_without_it() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        fs::create_dir(proc.path().join("self"))?;
        let without = process(proc.path(), 400, "vlc", "/usr/bin/vlc", &[8080])?;
        fs::write(without.join("cmdline"), "/usr/bin/vlc\0--extraintf=http\0")?;
        let with = process(proc.path(), 401, "vlc", "/usr/bin/vlc", &[8081])?;
        fs::write(
            with.join("cmdline"),
            "/usr/bin/vlc\0--extraintf=http\0--http-password=secret\0",
        )?;
        let found = Apps {
            processes: Box::new(ProcDir::new(proc.path())),
        }
        .scan();
        assert_eq!(found.len(), 1);
        let offer = &found[0];
        assert_eq!(offer.validate(), Ok(()));
        assert_eq!(offer.services[0].endpoint, "http://127.0.0.1:8081/");
        assert_eq!(
            offer.ext[VLC_EXTENSION],
            json!({ "pid": 401, "start": 4242 })
        );
        // The password stays out of the announcement.
        assert!(!serde_json::to_string(offer)?.contains("secret"));
        Ok(())
    }
}
