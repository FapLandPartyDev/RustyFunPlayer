//! Finds running mpv players with a JSON IPC socket, from `--input-ipc-server`
//! on the command line or in `mpv.conf`, so RustyFunPlayer can offer to
//! follow them. An mpv RustyFunPlayer started itself is its own.

use std::{collections::HashMap, os::unix::net::UnixStream, path::PathBuf};

use rfp_adapters::sources::{
    edi::{
        detect::LaunchProcess,
        processes::{self, Processes},
    },
    funlink::{self, Announcement, MPV_PROTOCOL, Service},
};

use crate::offers;

/// A running mpv and its IPC socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub process: LaunchProcess,
    pub socket: PathBuf,
}

/// Finds mpv players among the user's processes.
fn find(processes: &dyn Processes) -> Vec<Running> {
    processes::own_processes(processes)
        .into_iter()
        .filter(|pid| is_mpv(processes, *pid) && !started_by_us(processes, *pid))
        .filter_map(|pid| {
            Some(Running {
                // The IPC socket the player listens on.
                socket: processes.unix_listeners(pid).into_iter().next()?,
                process: processes.launch(pid),
            })
        })
        .collect()
}

fn is_mpv(processes: &dyn Processes, pid: u32) -> bool {
    processes.command_name(pid) == "mpv"
        || processes
            .executable(pid)
            .is_some_and(|exe| exe.file_name().is_some_and(|name| name == "mpv"))
}

/// Whether RustyFunPlayer started the player, as its mpv source does.
fn started_by_us(processes: &dyn Processes, pid: u32) -> bool {
    let parent = processes.launch(pid).parent;
    parent != 0 && processes.command_name(parent).starts_with("rustyfunplayer")
}

/// Detected mpv players.
#[derive(Debug)]
pub struct Mpv {
    processes: Box<dyn Processes>,
    /// Whether each socket accepted a connection, by launch and path. A
    /// player in a sandbox binds a path this side does not reach.
    reachable: HashMap<(u32, u64, PathBuf), bool>,
}

impl Mpv {
    pub fn new() -> Self {
        Self {
            processes: processes::native(),
            reachable: HashMap::new(),
        }
    }

    /// The announcements of the running players whose socket this side
    /// reaches.
    pub fn scan(&mut self) -> Vec<Announcement> {
        let running = find(&*self.processes);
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
    use std::{fs, os::unix::fs::symlink, path::Path};

    use rfp_adapters::sources::edi::processes::ProcDir;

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
        let found = find(&ProcDir::new(proc.path()));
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
