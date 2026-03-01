//! Finds running mpv players with a JSON IPC socket, from `--input-ipc-server`
//! on the command line or in `mpv.conf`, so RustyFunPlayer can offer to
//! follow them. An mpv RustyFunPlayer started itself is its own.

use std::{
    collections::HashMap,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
};

use rfp_adapters::sources::{
    edi::detect::LaunchProcess,
    funlink::{self, Announcement, MPV_PROTOCOL, Service},
};

use crate::{offers, procfs};

/// A Unix socket that accepts connections, in `/proc/net/unix`.
const ACCEPTING: u32 = 0x0001_0000;

/// A running mpv and its IPC socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub process: LaunchProcess,
    pub socket: PathBuf,
}

/// Finds mpv players among the user's processes below `proc`.
fn find(proc: &Path) -> Vec<Running> {
    procfs::own_processes(proc)
        .into_iter()
        .filter(|(_, directory)| is_mpv(directory) && !started_by_us(proc, directory))
        .filter_map(|(pid, directory)| {
            Some(Running {
                socket: ipc_socket(&directory)?,
                process: LaunchProcess::read(&directory, pid),
            })
        })
        .collect()
}

fn is_mpv(process: &Path) -> bool {
    procfs::command_name(process) == "mpv"
        || std::fs::read_link(process.join("exe"))
            .ok()
            .is_some_and(|exe| exe.file_name().is_some_and(|name| name == "mpv"))
}

/// Whether RustyFunPlayer started the player, as its mpv source does.
fn started_by_us(proc: &Path, process: &Path) -> bool {
    let parent = LaunchProcess::read(process, 0).parent;
    parent != 0
        && procfs::command_name(&proc.join(parent.to_string())).starts_with("rustyfunplayer")
}

/// The path of the IPC socket the player listens on.
fn ipc_socket(process: &Path) -> Option<PathBuf> {
    let sockets = procfs::socket_inodes(process);
    let table = std::fs::read_to_string(process.join("net/unix")).ok()?;
    table.lines().skip(1).find_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let flags = u32::from_str_radix(fields.get(3)?, 16).ok()?;
        let inode: u64 = fields.get(6)?.parse().ok()?;
        // The path is last and may hold spaces.
        let path = fields.get(7..).filter(|parts| !parts.is_empty())?.join(" ");
        let path = Path::new(&path);
        if flags & ACCEPTING == 0 || !sockets.contains(&inode) {
            return None;
        }
        // A relative path is bound in the player's folder.
        Some(if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::fs::read_link(process.join("cwd")).ok()?.join(path)
        })
    })
}

/// Detected mpv players.
#[derive(Debug)]
pub struct Mpv {
    proc: PathBuf,
    /// Whether each socket accepted a connection, by launch and path. A
    /// player in a sandbox binds a path this side does not reach.
    reachable: HashMap<(u32, u64, PathBuf), bool>,
}

impl Mpv {
    pub fn new() -> Self {
        Self {
            proc: PathBuf::from("/proc"),
            reachable: HashMap::new(),
        }
    }

    /// The announcements of the running players whose socket this side
    /// reaches.
    pub fn scan(&mut self) -> Vec<Announcement> {
        let running = find(&self.proc);
        self.reachable.retain(|(pid, start, socket), _| {
            running.iter().any(|found| {
                found.process.pid == *pid
                    && found.process.start == *start
                    && &found.socket == socket
            })
        });
        running
            .into_iter()
            .filter(|found| {
                *self
                    .reachable
                    .entry((found.process.pid, found.process.start, found.socket.clone()))
                    .or_insert_with(|| UnixStream::connect(&found.socket).is_ok())
            })
            .filter_map(|found| announcement(&found))
            .collect()
    }
}

/// The offer of one player. Its ID follows the socket, which a player set up
/// in `mpv.conf` keeps from one start to the next.
fn announcement(running: &Running) -> Option<Announcement> {
    let endpoint = funlink::path_endpoint("unix", &running.socket)?;
    Some(Announcement {
        id: funlink::hashed_id("mpv", running.socket.as_os_str().as_encoded_bytes()),
        session: offers::launch_session("mpv", running.process.start, running.process.pid),
        name: "mpv".into(),
        version: None,
        icon: None,
        services: vec![Service {
            protocol: MPV_PROTOCOL.into(),
            endpoint,
            features: Vec::new(),
        }],
        ext: serde_json::Map::new(),
    })
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::symlink};

    use super::*;

    fn process(proc: &Path, pid: u32, comm: &str, parent: u32, unix: &str) -> std::io::Result<()> {
        let directory = proc.join(pid.to_string());
        fs::create_dir_all(directory.join("fd"))?;
        fs::create_dir_all(directory.join("net"))?;
        fs::write(directory.join("comm"), format!("{comm}\n"))?;
        fs::write(
            directory.join("stat"),
            format!("{pid} ({comm}) S {parent} {pid} {pid} 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 77 0"),
        )?;
        symlink("socket:[14600354]", directory.join("fd/14"))?;
        fs::write(
            directory.join("net/unix"),
            format!("Num       RefCount Protocol Flags    Type St Inode Path\n{unix}"),
        )?;
        symlink("/home/me", directory.join("cwd"))?;
        Ok(())
    }

    fn row(flags: &str, inode: u64, path: &str) -> String {
        format!("0000000000000000: 00000002 00000000 {flags} 0001 01 {inode} {path}\n")
    }

    #[test]
    fn finds_the_socket_a_player_listens_on() -> std::io::Result<()> {
        let proc = tempfile::tempdir()?;
        fs::create_dir(proc.path().join("self"))?;
        let unix = row("00000000", 14600353, "/run/user/1000/other")
            + &row("00010000", 14600354, "/run/user/1000/mpv.sock");
        process(proc.path(), 700, "mpv", 1, &unix)?;
        // Relative to the player's folder.
        process(
            proc.path(),
            701,
            "mpv",
            1,
            &row("00010000", 14600354, "mpv.sock"),
        )?;
        // Another program's socket, and the player RustyFunPlayer started.
        process(proc.path(), 702, "mpv", 1, &row("00010000", 99, "/tmp/x"))?;
        process(proc.path(), 800, "rustyfunplayer", 1, "")?;
        process(proc.path(), 703, "mpv", 800, &unix)?;
        let found = find(proc.path());
        assert_eq!(
            found
                .iter()
                .map(|running| (running.process.pid, running.socket.clone()))
                .collect::<Vec<_>>(),
            [
                (700, PathBuf::from("/run/user/1000/mpv.sock")),
                (701, PathBuf::from("/home/me/mpv.sock")),
            ]
        );
        let offered = announcement(&found[0]).ok_or_else(|| std::io::Error::other("none"))?;
        assert_eq!(offered.validate(), Ok(()));
        assert_eq!(
            funlink::endpoint_path(&offered.services[0].endpoint),
            Some(PathBuf::from("/run/user/1000/mpv.sock"))
        );
        // The same socket keeps its ID in the next launch.
        let next = Running {
            process: LaunchProcess {
                pid: 900,
                start: 1,
                group: 900,
                parent: 1,
            },
            socket: found[0].socket.clone(),
        };
        let again = announcement(&next).ok_or_else(|| std::io::Error::other("none"))?;
        assert_eq!(again.id, offered.id);
        assert_ne!(again.session, offered.session);
        Ok(())
    }

    #[test]
    fn sockets_with_spaces_survive_the_endpoint() -> Result<(), &'static str> {
        let socket = PathBuf::from("/home/me/My Videos/mpv socket");
        let endpoint = funlink::path_endpoint("unix", &socket).ok_or("endpoint")?;
        assert_eq!(funlink::endpoint_path(&endpoint), Some(socket));
        Ok(())
    }
}
