//! Finds a running OpenFunscripter whose WebSocket API listens, so it can be
//! announced over Funlink and RustyFunPlayer offers to connect its OFS
//! source. OpenFunscripter announces nothing itself; the port comes from the
//! listening sockets the process holds, so any port it was set to is found.
//! An OpenFunscripter that runs without its API gets it turned on in its
//! saved state once it closes, so its next start connects.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use rfp_adapters::sources::{
    edi::detect::{LaunchProcess, windows_to_host},
    funlink::{Announcement, OFS_PROTOCOL, Service},
    ofs::state,
};

use crate::{companion, offers, procfs};

/// The Funlink ID of a detected OpenFunscripter.
pub const ID: &str = "openfunscripter";
/// The path of OpenFunscripter's WebSocket API.
const PATH: &str = "/ofs";
/// A TCP socket in the listening state, in `/proc/net/tcp`.
const LISTEN: &str = "0A";
/// OpenFunscripter's own default port.
const DEFAULT_PORT: u16 = 8080;
/// How far above a taken port a free one is looked for.
const PORT_SEARCH: u16 = 100;

/// A running OpenFunscripter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub process: LaunchProcess,
    /// Where its WebSocket API listens, while it does.
    pub endpoint: Option<String>,
    /// Its saved state.
    pub state: Option<PathBuf>,
}

/// Finds OpenFunscripter among the user's processes below `proc`. A process
/// counts by the name it runs under, natively or under Wine.
pub fn find(proc: &Path) -> Vec<Running> {
    procfs::own_processes(proc)
        .into_iter()
        .filter(|(_, directory)| is_ofs(directory))
        .map(|(pid, directory)| Running {
            process: LaunchProcess::read(&directory, pid),
            endpoint: listening_port(&directory).map(|port| format!("ws://{port}{PATH}")),
            state: state_path(&directory),
        })
        .collect()
}

/// Whether the process runs OpenFunscripter: its command name, its program,
/// or the program Wine runs.
fn is_ofs(process: &Path) -> bool {
    let named = |name: &str| {
        name.to_ascii_lowercase()
            .trim_end_matches(".exe")
            .starts_with("openfunscripter")
    };
    named(&procfs::command_name(process))
        || std::fs::read_link(process.join("exe"))
            .ok()
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .is_some_and(named)
        || procfs::first_argument(process).is_some_and(|first| named(procfs::base_name(&first)))
}

/// Where the OpenFunscripter in `process` keeps its state: in its data
/// folder, or under Wine in its user's `AppData\Roaming`.
fn state_path(process: &Path) -> Option<PathBuf> {
    let environment = procfs::environment(process);
    let windows = procfs::first_argument(process)
        .is_some_and(|first| first.contains('\\') || first.to_ascii_lowercase().ends_with(".exe"));
    if !windows {
        return state::native_path(
            environment.get("XDG_DATA_HOME").map(std::ffi::OsStr::new),
            environment.get("HOME").map(std::ffi::OsStr::new),
        );
    }
    // Wine names the Windows user after the Unix one, Proton steamuser.
    let users = environment.get("USER").map(String::as_str).into_iter();
    users.chain(["steamuser"]).find_map(|user| {
        windows_to_host(
            &environment,
            &format!("C:\\users\\{user}\\AppData\\Roaming"),
        )
        .map(|roaming| state::roaming_path(&roaming))
    })
}

/// The lowest port the process listens on that loopback reaches, as a host
/// and port for its endpoint.
fn listening_port(process: &Path) -> Option<String> {
    listening_ports(process)
        .into_iter()
        .next()
        .map(|(_, address)| address)
}

/// The ports the process listens on that loopback reaches, lowest first,
/// each with a host and port for an endpoint.
pub fn listening_ports(process: &Path) -> Vec<(u16, String)> {
    let sockets = procfs::socket_inodes(process);
    if sockets.is_empty() {
        return Vec::new();
    }
    // The process's own network namespace.
    let table = |name: &str| std::fs::read_to_string(process.join("net").join(name)).ok();
    let mut ports: Vec<(u16, String)> = Vec::new();
    for (name, v6) in [("tcp", false), ("tcp6", true)] {
        let Some(table) = table(name) else {
            continue;
        };
        ports.extend(table.lines().skip(1).filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let inode: u64 = fields.get(9)?.parse().ok()?;
            if fields.get(3) != Some(&LISTEN) || !sockets.contains(&inode) {
                return None;
            }
            let (address, port) = fields.get(1)?.split_once(':')?;
            let port = u16::from_str_radix(port, 16).ok()?;
            let host = loopback_host(address, v6)?;
            Some((port, format!("{host}:{port}")))
        }));
    }
    ports.sort();
    ports.dedup();
    ports
}

/// The loopback host that reaches a socket bound to `address`, as the kernel
/// lists it: hexadecimal words in the host's byte order. A socket bound to
/// another address cannot be reached on loopback.
fn loopback_host(address: &str, v6: bool) -> Option<&'static str> {
    let words: Vec<u32> = (0..address.len() / 8)
        .map(|word| u32::from_str_radix(address.get(word * 8..word * 8 + 8)?, 16).ok())
        .collect::<Option<_>>()?;
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
    match (v6, bytes.as_slice()) {
        (false, [0, 0, 0, 0] | [127, ..]) => Some("127.0.0.1"),
        (true, bytes) if bytes.len() == 16 => {
            let ip = std::net::Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?);
            if ip.is_loopback() {
                Some("[::1]")
            } else if ip.is_unspecified() || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback())
            {
                // An unspecified IPv6 socket also takes IPv4 unless it is
                // limited to IPv6, which Linux does not do by default.
                Some("127.0.0.1")
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Turns the WebSocket API on in the state at `path`, on its port, or the
/// next free one when another program holds it.
fn enable_api(path: &Path, listening: &dyn Fn(u16) -> bool) -> std::io::Result<Option<u16>> {
    let configured = std::fs::read(path)
        .ok()
        .and_then(|bytes| state::read_api(&bytes))
        .and_then(|api| api.port)
        .filter(|port| *port != 0)
        .unwrap_or(DEFAULT_PORT);
    let port = (0..=PORT_SEARCH)
        .filter_map(|offset| configured.checked_add(offset))
        .find(|port| !listening(*port))
        .unwrap_or(configured);
    Ok(state::enable(path, port)?.then_some(port))
}

/// Detected OpenFunscripters.
#[derive(Debug)]
pub struct Ofs {
    proc: PathBuf,
    /// The states of OpenFunscripters seen running without their API, to
    /// turn it on once they close.
    closed_without_api: BTreeSet<PathBuf>,
}

impl Ofs {
    pub fn new() -> Self {
        Self::with_proc(PathBuf::from("/proc"))
    }

    fn with_proc(proc: PathBuf) -> Self {
        Self {
            proc,
            closed_without_api: BTreeSet::new(),
        }
    }

    /// The announcement of a running OpenFunscripter whose API listens. With
    /// `enable_api`, an OpenFunscripter that ran without it gets it turned
    /// on once none runs, since it writes its state when it closes.
    pub fn scan(&mut self, enable_api: bool) -> Option<Announcement> {
        let running = find(&self.proc);
        if !enable_api {
            self.closed_without_api.clear();
        }
        for found in &running {
            if enable_api
                && found.endpoint.is_none()
                && let Some(path) = &found.state
                && self.closed_without_api.insert(path.clone())
            {
                eprintln!(
                    "OpenFunscripter runs without its WebSocket API; turning it on in {} once \
                     it closes",
                    path.display()
                );
            }
        }
        if running.is_empty() {
            for path in std::mem::take(&mut self.closed_without_api) {
                match self::enable_api(&path, &companion::listening) {
                    Ok(Some(port)) => eprintln!(
                        "turned on OpenFunscripter's WebSocket API on port {port} for its next start"
                    ),
                    Ok(None) => {}
                    Err(error) => {
                        eprintln!("cannot turn on OpenFunscripter's WebSocket API: {error}")
                    }
                }
            }
        }
        running
            .iter()
            .find_map(|found| Some((found, found.endpoint.as_ref()?)))
            .map(|(found, endpoint)| announcement(found, endpoint))
    }
}

fn announcement(running: &Running, endpoint: &str) -> Announcement {
    Announcement {
        id: ID.into(),
        session: offers::launch_session("ofs", running.process.start, running.process.pid),
        name: "OpenFunscripter".into(),
        version: None,
        icon: None,
        services: vec![Service {
            protocol: OFS_PROTOCOL.into(),
            endpoint: endpoint.into(),
            features: Vec::new(),
        }],
        ext: serde_json::Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::symlink};

    use super::*;

    /// A process below `proc` named `comm`, holding the sockets `inodes`,
    /// whose network namespace lists `tcp` and `tcp6`.
    fn process(
        proc: &Path,
        pid: u32,
        comm: &str,
        inodes: &[u64],
        tcp: &str,
        tcp6: &str,
    ) -> std::io::Result<()> {
        let directory = proc.join(pid.to_string());
        fs::create_dir_all(directory.join("fd"))?;
        fs::create_dir_all(directory.join("net"))?;
        fs::write(directory.join("comm"), format!("{comm}\n"))?;
        fs::write(
            directory.join("stat"),
            format!("{pid} ({comm}) S 1 {pid} {pid} 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 4242 0"),
        )?;
        for (fd, inode) in inodes.iter().enumerate() {
            symlink(
                format!("socket:[{inode}]"),
                directory.join("fd").join(fd.to_string()),
            )?;
        }
        let header = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
        fs::write(directory.join("net/tcp"), format!("{header}{tcp}"))?;
        fs::write(directory.join("net/tcp6"), format!("{header}{tcp6}"))?;
        Ok(())
    }

    fn row(address: &str, state: &str, inode: u64) -> String {
        format!(
            "   0: {address} 00000000:0000 {state} 00000000:00000000 00:00000000 00000000  1000        0 {inode} 1 0000000000000000 100 0 0 10 0\n"
        )
    }

    /// `127.0.0.1` as the kernel lists it on this host.
    fn localhost() -> String {
        format!("{:08X}", u32::from_ne_bytes([127, 0, 0, 1]))
    }

    #[test]
    fn finds_the_port_openfunscripter_listens_on() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        fs::create_dir(proc.path().join("self"))?;
        // The API's listener, a connection and another program's listener.
        let tcp = row(&format!("{}:1F90", localhost()), LISTEN, 11)
            + &row(&format!("{}:2710", localhost()), "01", 12)
            + &row("00000000:0050", LISTEN, 99);
        process(proc.path(), 4100, "OpenFunscripter", &[11, 12], &tcp, "")?;
        // The AppImage's runtime holds no socket.
        process(proc.path(), 4099, "OpenFunscripter", &[], "", "")?;
        process(
            proc.path(),
            4200,
            "mpv",
            &[99],
            &row("00000000:0050", LISTEN, 99),
            "",
        )?;
        let announcement = Ofs::with_proc(proc.path().into())
            .scan(false)
            .ok_or_else(|| std::io::Error::other("not found"))?;
        assert_eq!(announcement.validate(), Ok(()));
        assert_eq!(announcement.id, ID);
        assert_eq!(announcement.services[0].endpoint, "ws://127.0.0.1:8080/ofs");
        assert_eq!(
            announcement.session,
            offers::launch_session("ofs", 4242, 4100)
        );
        Ok(())
    }

    #[test]
    fn openfunscripter_without_its_api_is_not_offered() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        fs::create_dir(proc.path().join("self"))?;
        // Listening on another machine's address only.
        let tcp = row("0A00A8C0:1F90", LISTEN, 11);
        process(proc.path(), 4100, "OpenFunscripter", &[11, 12], &tcp, "")?;
        assert_eq!(Ofs::with_proc(proc.path().into()).scan(false), None);
        Ok(())
    }

    #[test]
    fn windows_builds_and_ipv6_listeners_are_found() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        fs::create_dir(proc.path().join("self"))?;
        let any = row("00000000000000000000000000000000:3039", LISTEN, 21);
        process(proc.path(), 5100, "wine64-preload", &[21], "", &any)?;
        fs::write(
            proc.path().join("5100/cmdline"),
            b"Z:\\opt\\OFS\\OpenFunscripter.exe\0--verbose\0",
        )?;
        let announcement = Ofs::with_proc(proc.path().into())
            .scan(false)
            .ok_or_else(|| std::io::Error::other("not found"))?;
        assert_eq!(
            announcement.services[0].endpoint,
            "ws://127.0.0.1:12345/ofs"
        );
        Ok(())
    }

    #[test]
    fn the_api_is_turned_on_once_openfunscripter_closes() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        let home = tempfile::tempdir()?;
        fs::create_dir(proc.path().join("self"))?;
        process(proc.path(), 4100, "OpenFunscripter", &[], "", "")?;
        fs::write(
            proc.path().join("4100/environ"),
            format!("HOME={}\0", home.path().display()),
        )?;
        let path = home.path().join(".local/share/OFS/OFS3_data/state.ofs");
        let mut ofs = Ofs::with_proc(proc.path().into());
        assert_eq!(ofs.scan(true), None);
        // It writes its state when it closes; only then is it changed.
        assert!(!path.exists());
        fs::remove_dir_all(proc.path().join("4100"))?;
        assert_eq!(ofs.scan(true), None);
        let api = state::read_api(&fs::read(&path)?);
        assert_eq!(api.map(|api| api.active), Some(true));
        // Turned off, an OpenFunscripter without its API stays as it is.
        let other = tempfile::tempdir()?;
        process(proc.path(), 4101, "OpenFunscripter", &[], "", "")?;
        fs::write(
            proc.path().join("4101/environ"),
            format!("HOME={}\0", other.path().display()),
        )?;
        assert_eq!(ofs.scan(false), None);
        fs::remove_dir_all(proc.path().join("4101"))?;
        assert_eq!(ofs.scan(true), None);
        assert!(!other.path().join(".local/share/OFS").exists());
        Ok(())
    }

    #[test]
    fn a_taken_port_moves_the_api_to_the_next_free_one() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("state.ofs");
        assert_eq!(enable_api(&path, &|port| port == 8080)?, Some(8081));
        assert_eq!(enable_api(&path, &|_| false)?, None);
        Ok(())
    }

    #[test]
    fn windows_builds_keep_their_state_in_the_prefix() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        let prefix = tempfile::tempdir()?;
        let roaming = prefix
            .path()
            .join("drive_c/users/steamuser/AppData/Roaming");
        fs::create_dir_all(&roaming)?;
        fs::create_dir_all(prefix.path().join("dosdevices"))?;
        symlink(
            prefix.path().join("drive_c"),
            prefix.path().join("dosdevices/c:"),
        )?;
        fs::create_dir(proc.path().join("self"))?;
        process(proc.path(), 5100, "OpenFunscripter", &[], "", "")?;
        fs::write(
            proc.path().join("5100/cmdline"),
            b"C:\\OFS\\OpenFunscripter.exe\0",
        )?;
        fs::write(
            proc.path().join("5100/environ"),
            format!("WINEPREFIX={}\0USER=me\0", prefix.path().display()),
        )?;
        let found = find(proc.path());
        assert_eq!(
            found[0].state.as_deref(),
            Some(roaming.join("OFS/OFS3_data/state.ofs").as_path())
        );
        Ok(())
    }

    #[test]
    fn loopback_hosts_follow_the_bound_address() {
        let word = |bytes: [u8; 4]| format!("{:08X}", u32::from_ne_bytes(bytes));
        assert_eq!(loopback_host(&word([0, 0, 0, 0]), false), Some("127.0.0.1"));
        assert_eq!(
            loopback_host(&word([127, 0, 0, 1]), false),
            Some("127.0.0.1")
        );
        assert_eq!(loopback_host(&word([192, 168, 0, 10]), false), None);
        let loopback = [0, 0, 0, 1].map(|last| word([0, 0, 0, last])).concat();
        assert_eq!(loopback_host(&loopback, true), Some("[::1]"));
        let mapped = word([0, 0, 0xff, 0xff]);
        let mapped = format!(
            "{}{}{mapped}{}",
            word([0; 4]),
            word([0; 4]),
            word([127, 0, 0, 1])
        );
        assert_eq!(loopback_host(&mapped, true), Some("127.0.0.1"));
        assert_eq!(loopback_host("zz", false), None);
    }
}
