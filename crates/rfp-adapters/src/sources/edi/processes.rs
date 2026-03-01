//! What the detectors read about running processes. Linux lists them in
//! `/proc`; macOS answers through libproc and `sysctl`. Both describe a
//! process the same way, so the detectors read either alike, and tests read
//! a made-up `/proc` folder on both.

use std::{
    collections::{HashMap, HashSet},
    fmt, fs,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use super::detect::LaunchProcess;

#[cfg(target_os = "macos")]
mod macos;

/// A Unix socket that accepts connections, in `/proc/net/unix`.
const ACCEPTING: u32 = 0x0001_0000;
/// A TCP socket in the listening state, in `/proc/net/tcp`.
const LISTEN: &str = "0A";

/// The running processes and what each one runs.
pub trait Processes: fmt::Debug + Send + Sync {
    /// The PIDs of the running processes.
    fn pids(&self) -> Vec<u32>;
    /// The user running the scan, whose processes count as their own; `None`
    /// when unknown, so that every process does.
    fn user(&self) -> Option<u32>;
    /// The user a process runs as, while it runs.
    fn owner(&self, pid: u32) -> Option<u32>;
    /// The command line, each argument ended by a NUL byte, as Linux lists
    /// it in `cmdline`.
    fn command_line(&self, pid: u32) -> Option<Vec<u8>>;
    /// The environment the process started with, each `NAME=value` ended by
    /// a NUL byte, as Linux lists it in `environ`.
    fn environment(&self, pid: u32) -> Option<Vec<u8>>;
    /// The program file the process runs.
    fn executable(&self, pid: u32) -> Option<PathBuf>;
    /// The folder the process is in.
    fn cwd(&self, pid: u32) -> Option<PathBuf>;
    /// The short command name; empty when unknown.
    fn command_name(&self, pid: u32) -> String;
    /// What the process holds open; files are named by their path.
    fn open_files(&self, pid: u32) -> Vec<PathBuf>;
    /// The process's start, group and parent; unknown values read as 0.
    fn launch(&self, pid: u32) -> LaunchProcess;
    /// The TCP addresses the process listens on.
    fn tcp_listeners(&self, pid: u32) -> Vec<SocketAddr>;
    /// The Unix sockets the process accepts connections on.
    fn unix_listeners(&self, pid: u32) -> Vec<PathBuf>;
    /// The `.flatpak-info` of a process in a Flatpak sandbox.
    fn flatpak_info(&self, _pid: u32) -> Option<String> {
        None
    }
}

/// The processes of this machine.
pub fn native() -> Box<dyn Processes> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::Libproc)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Box::new(ProcDir::new("/proc"))
    }
}

/// Whether the process `pid` runs.
pub fn alive(pid: u32) -> bool {
    #[cfg(target_os = "macos")]
    {
        i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
            .is_some_and(|pid| match rustix::process::test_kill_process(pid) {
                Ok(()) => true,
                // It runs as another user.
                Err(error) => error == rustix::io::Errno::PERM,
            })
    }
    #[cfg(not(target_os = "macos"))]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
}

/// The processes of the scanning user, without the caller, by PID.
pub fn own_processes(processes: &dyn Processes) -> Vec<u32> {
    let uid = processes.user();
    let own_pid = std::process::id();
    let mut found: Vec<u32> = processes
        .pids()
        .into_iter()
        .filter(|pid| {
            *pid != own_pid
                && processes
                    .owner(*pid)
                    .is_some_and(|owner| uid.is_none_or(|uid| owner == uid))
        })
        .collect();
    found.sort_unstable();
    found
}

/// The program as named first on the command line.
pub fn first_argument(processes: &dyn Processes, pid: u32) -> Option<String> {
    let command = processes.command_line(pid)?;
    let first = command.split(|byte| *byte == 0).next()?;
    Some(String::from_utf8_lossy(first).trim_matches('"').to_owned())
}

/// The last part of a Unix or Windows path.
pub fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The environment the process started with, by name.
pub fn environment(processes: &dyn Processes, pid: u32) -> HashMap<String, String> {
    parse_environment(&processes.environment(pid).unwrap_or_default())
}

/// `NAME=value` pairs, each ended by a NUL byte.
pub fn parse_environment(bytes: &[u8]) -> HashMap<String, String> {
    bytes
        .split(|byte| *byte == 0)
        .filter_map(|pair| {
            let pair = String::from_utf8_lossy(pair);
            let (key, value) = pair.split_once('=')?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

/// The ports the process listens on that loopback reaches, lowest first,
/// each with a host and port for an endpoint.
pub fn listening_ports(processes: &dyn Processes, pid: u32) -> Vec<(u16, String)> {
    let mut ports: Vec<(u16, String)> = processes
        .tcp_listeners(pid)
        .into_iter()
        .filter_map(|address| {
            let host = loopback_host(address.ip())?;
            let port = address.port();
            Some((port, format!("{host}:{port}")))
        })
        .collect();
    ports.sort();
    ports.dedup();
    ports
}

/// The loopback host that reaches a socket bound to `address`. A socket
/// bound to another address cannot be reached on loopback.
pub fn loopback_host(address: IpAddr) -> Option<&'static str> {
    match address {
        IpAddr::V4(ip) if ip.is_unspecified() || ip.octets()[0] == 127 => Some("127.0.0.1"),
        IpAddr::V4(_) => None,
        IpAddr::V6(ip) if ip.is_loopback() => Some("[::1]"),
        // An unspecified IPv6 socket also takes IPv4 unless it is limited to
        // IPv6, which Linux and macOS do not do by default.
        IpAddr::V6(ip)
            if ip.is_unspecified() || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback()) =>
        {
            Some("127.0.0.1")
        }
        IpAddr::V6(_) => None,
    }
}

/// Learns when a process exits.
#[derive(Debug)]
pub struct ExitWatch {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    descriptor: std::os::fd::OwnedFd,
}

impl ExitWatch {
    /// Starts watching `pid`, while it runs.
    #[cfg(target_os = "linux")]
    pub fn open(pid: u32) -> Option<Self> {
        use rustix::process::{Pid, PidfdFlags, pidfd_open};
        let pid = i32::try_from(pid).ok().and_then(Pid::from_raw)?;
        Some(Self {
            descriptor: pidfd_open(pid, PidfdFlags::empty()).ok()?,
        })
    }

    /// Starts watching `pid`, while it runs.
    #[cfg(target_os = "macos")]
    pub fn open(pid: u32) -> Option<Self> {
        Some(Self {
            descriptor: macos::watch_exit(pid)?,
        })
    }

    /// Starts watching `pid`, while it runs.
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn open(_pid: u32) -> Option<Self> {
        None
    }

    /// Waits until the process exits; `false` when that stays unknown.
    pub fn wait(self) -> bool {
        #[cfg(target_os = "linux")]
        {
            // A process descriptor becomes readable when the process exits.
            use rustix::event::{PollFd, PollFlags, poll};
            let mut descriptors = [PollFd::new(&self.descriptor, PollFlags::IN)];
            loop {
                match poll(&mut descriptors, None) {
                    Ok(_) => return true,
                    Err(rustix::io::Errno::INTR) => {}
                    Err(_) => return false,
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            macos::wait_exit(&self.descriptor)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            false
        }
    }
}

/// The processes listed in a `/proc` folder: Linux's own, or a made-up one
/// in tests.
#[derive(Clone, Debug)]
pub struct ProcDir {
    root: PathBuf,
}

impl ProcDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The folder of the process `pid`.
    pub fn folder(&self, pid: u32) -> PathBuf {
        self.root.join(pid.to_string())
    }

    /// The inodes of the sockets the process holds open.
    fn socket_inodes(&self, pid: u32) -> HashSet<u64> {
        let Ok(entries) = fs::read_dir(self.folder(pid).join("fd")) else {
            return HashSet::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let target = fs::read_link(entry.path()).ok()?;
                target
                    .to_str()?
                    .strip_prefix("socket:[")?
                    .strip_suffix(']')?
                    .parse()
                    .ok()
            })
            .collect()
    }
}

impl Processes for ProcDir {
    fn pids(&self) -> Vec<u32> {
        fs::read_dir(&self.root)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn user(&self) -> Option<u32> {
        fs::metadata(self.root.join("self"))
            .ok()
            .map(|meta| meta.uid())
    }

    fn owner(&self, pid: u32) -> Option<u32> {
        fs::metadata(self.folder(pid)).ok().map(|meta| meta.uid())
    }

    fn command_line(&self, pid: u32) -> Option<Vec<u8>> {
        fs::read(self.folder(pid).join("cmdline")).ok()
    }

    fn environment(&self, pid: u32) -> Option<Vec<u8>> {
        fs::read(self.folder(pid).join("environ")).ok()
    }

    fn executable(&self, pid: u32) -> Option<PathBuf> {
        fs::read_link(self.folder(pid).join("exe")).ok()
    }

    fn cwd(&self, pid: u32) -> Option<PathBuf> {
        fs::read_link(self.folder(pid).join("cwd")).ok()
    }

    /// The command name, which the kernel cuts to 15 bytes.
    fn command_name(&self, pid: u32) -> String {
        fs::read_to_string(self.folder(pid).join("comm"))
            .map(|name| name.trim_end().to_owned())
            .unwrap_or_default()
    }

    fn open_files(&self, pid: u32) -> Vec<PathBuf> {
        fs::read_dir(self.folder(pid).join("fd"))
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| fs::read_link(entry.path()).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn launch(&self, pid: u32) -> LaunchProcess {
        LaunchProcess::read(&self.folder(pid), pid)
    }

    fn tcp_listeners(&self, pid: u32) -> Vec<SocketAddr> {
        let sockets = self.socket_inodes(pid);
        if sockets.is_empty() {
            return Vec::new();
        }
        // The process's own network namespace.
        let folder = self.folder(pid).join("net");
        let mut found = Vec::new();
        for (name, v6) in [("tcp", false), ("tcp6", true)] {
            let Ok(table) = fs::read_to_string(folder.join(name)) else {
                continue;
            };
            found.extend(table.lines().skip(1).filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let inode: u64 = fields.get(9)?.parse().ok()?;
                if fields.get(3) != Some(&LISTEN) || !sockets.contains(&inode) {
                    return None;
                }
                let (address, port) = fields.get(1)?.split_once(':')?;
                let port = u16::from_str_radix(port, 16).ok()?;
                Some(SocketAddr::new(proc_address(address, v6)?, port))
            }));
        }
        found
    }

    fn unix_listeners(&self, pid: u32) -> Vec<PathBuf> {
        let sockets = self.socket_inodes(pid);
        let Ok(table) = fs::read_to_string(self.folder(pid).join("net/unix")) else {
            return Vec::new();
        };
        table
            .lines()
            .skip(1)
            .filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let flags = u32::from_str_radix(fields.get(3)?, 16).ok()?;
                let inode: u64 = fields.get(6)?.parse().ok()?;
                // The path is last and may hold spaces.
                let path = fields.get(7..).filter(|parts| !parts.is_empty())?.join(" ");
                let path = Path::new(&path);
                if flags & ACCEPTING == 0 || !sockets.contains(&inode) {
                    return None;
                }
                // A relative path is bound in the process's folder.
                Some(if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    self.cwd(pid)?.join(path)
                })
            })
            .collect()
    }

    fn flatpak_info(&self, pid: u32) -> Option<String> {
        fs::read_to_string(self.folder(pid).join("root/.flatpak-info")).ok()
    }
}

/// An address as `/proc/net/tcp` lists it: hexadecimal words in the host's
/// byte order.
fn proc_address(address: &str, v6: bool) -> Option<IpAddr> {
    let words: Vec<u32> = (0..address.len() / 8)
        .map(|word| u32::from_str_radix(address.get(word * 8..word * 8 + 8)?, 16).ok())
        .collect::<Option<_>>()?;
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
    match (v6, bytes.len()) {
        (false, 4) => Some(IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?))),
        (true, 16) => Some(IpAddr::V6(Ipv6Addr::from(
            <[u8; 16]>::try_from(bytes).ok()?,
        ))),
        _ => None,
    }
}

/// Splits what macOS's `KERN_PROCARGS2` gives: the argument count, the
/// program's path, the arguments and the environment, all ended by NUL
/// bytes. Returns the arguments and the environment as Linux lists them.
pub fn split_process_arguments(buffer: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let count = i32::from_ne_bytes(buffer.get(..4)?.try_into().ok()?);
    let count = usize::try_from(count).ok()?;
    let rest = &buffer[4..];
    // The program's path, then NUL bytes up to the first argument.
    let path_end = rest.iter().position(|byte| *byte == 0)?;
    let start = rest[path_end..]
        .iter()
        .position(|byte| *byte != 0)
        .map_or(rest.len(), |skip| path_end + skip);
    let mut strings = rest[start..].split(|byte| *byte == 0);
    let mut arguments = Vec::new();
    for _ in 0..count {
        let Some(argument) = strings.next() else {
            break;
        };
        arguments.extend_from_slice(argument);
        arguments.push(0);
    }
    // The environment follows until an empty string.
    let mut environment = Vec::new();
    for pair in strings.take_while(|pair| !pair.is_empty()) {
        environment.extend_from_slice(pair);
        environment.push(0);
    }
    Some((arguments, environment))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_hosts_follow_the_bound_address() {
        let word = |bytes: [u8; 4]| format!("{:08X}", u32::from_ne_bytes(bytes));
        let host = |address: &str, v6: bool| proc_address(address, v6).and_then(loopback_host);
        assert_eq!(host(&word([0, 0, 0, 0]), false), Some("127.0.0.1"));
        assert_eq!(host(&word([127, 0, 0, 1]), false), Some("127.0.0.1"));
        assert_eq!(host(&word([192, 168, 0, 10]), false), None);
        let loopback = [0, 0, 0, 1].map(|last| word([0, 0, 0, last])).concat();
        assert_eq!(host(&loopback, true), Some("[::1]"));
        let mapped = word([0, 0, 0xff, 0xff]);
        let mapped = format!(
            "{}{}{mapped}{}",
            word([0; 4]),
            word([0; 4]),
            word([127, 0, 0, 1])
        );
        assert_eq!(host(&mapped, true), Some("127.0.0.1"));
        assert_eq!(host("zz", false), None);
    }

    #[test]
    fn process_arguments_split_into_the_command_line_and_environment() {
        let mut buffer = 2i32.to_ne_bytes().to_vec();
        buffer.extend_from_slice(b"/Applications/VLC.app/Contents/MacOS/VLC\0\0\0\0");
        buffer.extend_from_slice(b"VLC\0--http-password=a b\0HOME=/Users/me\0PWD=/\0\0");
        buffer.extend_from_slice(b"ptr_munge=\0executable_path=x\0");
        let Some((arguments, environment)) = split_process_arguments(&buffer) else {
            panic!("not split");
        };
        assert_eq!(arguments, b"VLC\0--http-password=a b\0");
        assert_eq!(
            parse_environment(&environment),
            HashMap::from([
                ("HOME".to_owned(), "/Users/me".to_owned()),
                ("PWD".to_owned(), "/".to_owned()),
            ])
        );
        // An empty argument keeps its place; a cut buffer keeps what it has.
        let mut empty = 3i32.to_ne_bytes().to_vec();
        empty.extend_from_slice(b"/bin/sh\0sh\0\0x");
        assert_eq!(
            split_process_arguments(&empty),
            Some((b"sh\0\0x\0".to_vec(), Vec::new()))
        );
        assert_eq!(split_process_arguments(b"\x01\0"), None);
    }

    #[test]
    fn a_made_up_proc_folder_reads_like_linux() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        let folder = proc.path().join("42");
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("comm"), "game\n")?;
        fs::write(folder.join("cmdline"), "\"C:\\Game\\Game.exe\"\0-x\0")?;
        fs::write(folder.join("environ"), "A=1\0B=2=3\0")?;
        fs::create_dir(proc.path().join("self"))?;
        let processes = ProcDir::new(proc.path());
        assert_eq!(processes.pids(), [42]);
        assert_eq!(own_processes(&processes), [42]);
        assert_eq!(processes.command_name(42), "game");
        assert_eq!(
            first_argument(&processes, 42).as_deref(),
            Some("C:\\Game\\Game.exe")
        );
        assert_eq!(base_name("C:\\Game\\Game.exe"), "Game.exe");
        assert_eq!(
            environment(&processes, 42).get("B").map(String::as_str),
            Some("2=3")
        );
        assert!(processes.tcp_listeners(42).is_empty());
        assert!(processes.unix_listeners(42).is_empty());
        Ok(())
    }

    #[test]
    fn this_process_runs() {
        assert!(alive(std::process::id()));
    }
}
