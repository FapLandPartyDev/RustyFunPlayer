//! Processes on macOS, read through libproc and `sysctl`, as `ps` and
//! `lsof` read them. Only the user's own processes tell their command line,
//! folder and open files.
//!
//! libc does not describe the socket and file records, so they are read as
//! bytes at the offsets of macOS's `sys/proc_info.h`, the same on Intel and
//! Apple silicon.

#![allow(unsafe_code, reason = "libproc, sysctl and kevent are C interfaces")]

use std::{
    ffi::{OsStr, c_int, c_void},
    mem::{MaybeUninit, size_of},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    os::{fd::OwnedFd, unix::ffi::OsStrExt},
    path::{Path, PathBuf},
};

use super::{Processes, split_process_arguments};
use crate::sources::edi::detect::LaunchProcess;

/// `PROC_PIDFDVNODEPATHINFO`, `proc_pidfdinfo`'s open file and its path.
const PROC_PIDFDVNODEPATHINFO: c_int = 2;
/// `PROC_PIDFDSOCKETINFO`, `proc_pidfdinfo`'s socket.
const PROC_PIDFDSOCKETINFO: c_int = 3;
/// `sizeof(struct vnode_fdinfowithpath)` and where its `vip_path` starts.
const VNODE_FDINFO_SIZE: usize = 1200;
const VNODE_FDINFO_PATH: usize = 176;
/// `sizeof(struct proc_vnodepathinfo)` and where `pvi_cdir.vip_path` starts.
const VNODE_PATH_INFO_SIZE: usize = 2352;
const VNODE_PATH_INFO_CWD: usize = 152;
/// `MAXPATHLEN`, the room for each path.
const PATH_SIZE: usize = 1024;
/// `sizeof(struct socket_fdinfo)` and where its fields start.
const SOCKET_FDINFO_SIZE: usize = 792;
const SOCKET_OPTIONS: usize = 188;
const SOCKET_KIND: usize = 256;
const TCP_LOCAL_PORT: usize = 268;
const TCP_VERSION: usize = 288;
const TCP_LOCAL_ADDRESS: usize = 312;
const TCP_STATE: usize = 344;
const UNIX_PATH: usize = 282;
/// `sizeof(sun_path)`.
const UNIX_PATH_SIZE: usize = 104;
/// `SOCKINFO_TCP` and `SOCKINFO_UN`, the kinds of socket.
const SOCKINFO_TCP: i32 = 2;
const SOCKINFO_UN: i32 = 3;
/// `TSI_S_LISTEN`, a listening TCP socket.
const TSI_S_LISTEN: i32 = 1;
/// `INI_IPV6`, a socket with an IPv6 address.
const INI_IPV6: u8 = 2;
/// `SO_ACCEPTCONN`, a socket that accepts connections.
const SO_ACCEPTCONN: i16 = 2;

const _: () = assert!(size_of::<libc::proc_bsdinfo>() == 136);
const _: () = assert!(size_of::<libc::proc_fdinfo>() == 8);

/// The processes of this Mac.
#[derive(Clone, Copy, Debug)]
pub struct Libproc;

impl Processes for Libproc {
    fn pids(&self) -> Vec<u32> {
        // SAFETY: a null buffer asks only for the number of processes.
        let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        let Ok(count) = usize::try_from(count) else {
            return Vec::new();
        };
        // Room for processes started meanwhile.
        let mut pids: Vec<libc::pid_t> = vec![0; count + 64];
        let bytes = c_int::try_from(pids.len() * size_of::<libc::pid_t>()).unwrap_or(c_int::MAX);
        // SAFETY: `pids` holds `bytes` bytes, which the call fills at most.
        let found = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
        pids.truncate(usize::try_from(found).unwrap_or(0).min(pids.len()));
        pids.into_iter()
            .filter_map(|pid| u32::try_from(pid).ok())
            .filter(|pid| *pid != 0)
            .collect()
    }

    fn user(&self) -> Option<u32> {
        Some(rustix::process::geteuid().as_raw())
    }

    fn owner(&self, pid: u32) -> Option<u32> {
        bsd_info(pid).map(|info| info.pbi_uid)
    }

    fn command_line(&self, pid: u32) -> Option<Vec<u8>> {
        process_arguments(pid).map(|(arguments, _)| arguments)
    }

    fn environment(&self, pid: u32) -> Option<Vec<u8>> {
        process_arguments(pid).map(|(_, environment)| environment)
    }

    fn executable(&self, pid: u32) -> Option<PathBuf> {
        let pid = c_int::try_from(pid).ok()?;
        let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let size = u32::try_from(buffer.len()).ok()?;
        // SAFETY: `buffer` holds `size` bytes.
        let length = unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), size) };
        let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
        buffer.truncate(length.min(buffer.len()));
        Some(PathBuf::from(OsStr::from_bytes(&buffer)))
    }

    fn cwd(&self, pid: u32) -> Option<PathBuf> {
        let info = pid_info(pid, libc::PROC_PIDVNODEPATHINFO, VNODE_PATH_INFO_SIZE)?;
        c_path(&info[VNODE_PATH_INFO_CWD..VNODE_PATH_INFO_CWD + PATH_SIZE])
    }

    fn command_name(&self, pid: u32) -> String {
        let Ok(pid) = c_int::try_from(pid) else {
            return String::new();
        };
        let mut buffer = [0u8; 64];
        // SAFETY: `buffer` holds 64 bytes.
        let length = unsafe { libc::proc_name(pid, buffer.as_mut_ptr().cast(), 64) };
        let length = usize::try_from(length).unwrap_or(0).min(buffer.len());
        String::from_utf8_lossy(&buffer[..length]).into_owned()
    }

    fn open_files(&self, pid: u32) -> Vec<PathBuf> {
        descriptors(pid)
            .into_iter()
            .filter(|descriptor| descriptor.proc_fdtype == libc::PROX_FDTYPE_VNODE as u32)
            .filter_map(|descriptor| {
                let info = fd_info(
                    pid,
                    descriptor.proc_fd,
                    PROC_PIDFDVNODEPATHINFO,
                    VNODE_FDINFO_SIZE,
                )?;
                c_path(&info[VNODE_FDINFO_PATH..VNODE_FDINFO_PATH + PATH_SIZE])
            })
            .collect()
    }

    fn launch(&self, pid: u32) -> LaunchProcess {
        match bsd_info(pid) {
            Some(info) => LaunchProcess {
                pid,
                // Microseconds since 1970; with the PID it names one process.
                start: info
                    .pbi_start_tvsec
                    .saturating_mul(1_000_000)
                    .saturating_add(info.pbi_start_tvusec),
                group: info.pbi_pgid,
                parent: info.pbi_ppid,
            },
            None => LaunchProcess {
                pid,
                start: 0,
                group: 0,
                parent: 0,
            },
        }
    }

    fn tcp_listeners(&self, pid: u32) -> Vec<SocketAddr> {
        sockets(pid)
            .iter()
            .filter(|info| {
                read_i32(info, SOCKET_KIND) == SOCKINFO_TCP
                    && read_i32(info, TCP_STATE) == TSI_S_LISTEN
            })
            .map(|info| {
                // The integer holds the port in network byte order, as
                // `lsof` reads it with `ntohs((u_short)insi_lport)`.
                let raw = read_i32(info, TCP_LOCAL_PORT);
                let port = u16::from_be(u16::try_from(raw & 0xffff).unwrap_or(0));
                let address = if info[TCP_VERSION] & INI_IPV6 != 0 {
                    let mut bytes = [0u8; 16];
                    bytes.copy_from_slice(&info[TCP_LOCAL_ADDRESS..TCP_LOCAL_ADDRESS + 16]);
                    IpAddr::V6(Ipv6Addr::from(bytes))
                } else {
                    // `in4in6_addr`: three padding words, then the address.
                    let at = TCP_LOCAL_ADDRESS + 12;
                    let mut bytes = [0u8; 4];
                    bytes.copy_from_slice(&info[at..at + 4]);
                    IpAddr::V4(Ipv4Addr::from(bytes))
                };
                SocketAddr::new(address, port)
            })
            .collect()
    }

    fn unix_listeners(&self, pid: u32) -> Vec<PathBuf> {
        sockets(pid)
            .iter()
            .filter(|info| {
                read_i32(info, SOCKET_KIND) == SOCKINFO_UN
                    && i16::from_ne_bytes([info[SOCKET_OPTIONS], info[SOCKET_OPTIONS + 1]])
                        & SO_ACCEPTCONN
                        != 0
            })
            .filter_map(|info| {
                let path = c_path(&info[UNIX_PATH..UNIX_PATH + UNIX_PATH_SIZE])?;
                // A relative path is bound in the process's folder.
                Some(if path.is_absolute() {
                    path
                } else {
                    self.cwd(pid)?.join(path)
                })
            })
            .collect()
    }
}

/// Registers for the exit of `pid`, while it runs.
pub fn watch_exit(pid: u32) -> Option<OwnedFd> {
    use rustix::event::kqueue::{Event, EventFilter, EventFlags, ProcessEvents, kevent, kqueue};
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)?;
    let queue = kqueue().ok()?;
    let change = [Event::new(
        EventFilter::Proc {
            pid,
            flags: ProcessEvents::EXIT,
        },
        EventFlags::ADD | EventFlags::ONESHOT,
        std::ptr::null_mut(),
    )];
    let mut none: [MaybeUninit<Event>; 0] = [];
    // SAFETY: the event names a process, not a file descriptor, and carries
    // no user data.
    unsafe { kevent(&queue, &change, &mut none, None) }.ok()?;
    Some(queue)
}

/// Waits on a queue from `watch_exit`; `false` when the exit stays unknown.
pub fn wait_exit(queue: &OwnedFd) -> bool {
    use rustix::event::kqueue::{Event, kevent};
    loop {
        let mut events: [MaybeUninit<Event>; 1] = [MaybeUninit::uninit()];
        // SAFETY: no change names a file descriptor; the event list is valid.
        match unsafe { kevent(queue, &[], &mut events, None) } {
            Ok((found, _)) if !found.is_empty() => return true,
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(_) => return false,
        }
    }
}

fn bsd_info(pid: u32) -> Option<libc::proc_bsdinfo> {
    let pid = c_int::try_from(pid).ok()?;
    let mut info = MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = c_int::try_from(size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: `info` holds `size` bytes.
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast::<c_void>(),
            size,
        )
    };
    // SAFETY: the call filled the whole record, and zeroes are valid for
    // every field.
    (written == size).then(|| unsafe { info.assume_init() })
}

/// `proc_pidinfo`'s record `flavor` of `size` bytes.
fn pid_info(pid: u32, flavor: c_int, size: usize) -> Option<Vec<u8>> {
    let pid = c_int::try_from(pid).ok()?;
    let mut buffer = vec![0u8; size];
    let length = c_int::try_from(size).ok()?;
    // SAFETY: `buffer` holds `length` bytes.
    let written = unsafe { libc::proc_pidinfo(pid, flavor, 0, buffer.as_mut_ptr().cast(), length) };
    (written == length).then_some(buffer)
}

/// `proc_pidfdinfo`'s record `flavor` of `size` bytes about descriptor `fd`.
fn fd_info(pid: u32, fd: i32, flavor: c_int, size: usize) -> Option<Vec<u8>> {
    let pid = c_int::try_from(pid).ok()?;
    let mut buffer = vec![0u8; size];
    let length = c_int::try_from(size).ok()?;
    // SAFETY: `buffer` holds `length` bytes.
    let written =
        unsafe { libc::proc_pidfdinfo(pid, fd, flavor, buffer.as_mut_ptr().cast(), length) };
    (written == length).then_some(buffer)
}

/// The descriptors the process holds open.
fn descriptors(pid: u32) -> Vec<libc::proc_fdinfo> {
    let Ok(raw) = c_int::try_from(pid) else {
        return Vec::new();
    };
    // SAFETY: a null buffer asks only for the size needed.
    let needed =
        unsafe { libc::proc_pidinfo(raw, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    let Ok(needed) = usize::try_from(needed) else {
        return Vec::new();
    };
    let entry = size_of::<libc::proc_fdinfo>();
    // Room for descriptors opened meanwhile.
    let mut entries: Vec<libc::proc_fdinfo> = (0..needed / entry + 16)
        .map(|_| libc::proc_fdinfo {
            proc_fd: 0,
            proc_fdtype: 0,
        })
        .collect();
    let Ok(size) = c_int::try_from(entries.len() * entry) else {
        return Vec::new();
    };
    // SAFETY: `entries` holds `size` bytes of plain records.
    let written = unsafe {
        libc::proc_pidinfo(
            raw,
            libc::PROC_PIDLISTFDS,
            0,
            entries.as_mut_ptr().cast(),
            size,
        )
    };
    entries.truncate(usize::try_from(written).unwrap_or(0) / entry);
    entries
}

/// The socket records of the process's open sockets.
fn sockets(pid: u32) -> Vec<Vec<u8>> {
    descriptors(pid)
        .into_iter()
        .filter(|descriptor| descriptor.proc_fdtype == libc::PROX_FDTYPE_SOCKET as u32)
        .filter_map(|descriptor| {
            fd_info(
                pid,
                descriptor.proc_fd,
                PROC_PIDFDSOCKETINFO,
                SOCKET_FDINFO_SIZE,
            )
        })
        .collect()
}

/// The command line and environment, as `KERN_PROCARGS2` gives them.
fn process_arguments(pid: u32) -> Option<(Vec<u8>, Vec<u8>)> {
    let pid = c_int::try_from(pid).ok()?;
    let mut maximum: c_int = 0;
    let mut size = size_of::<c_int>();
    let mut name = [libc::CTL_KERN, libc::KERN_ARGMAX];
    // SAFETY: `maximum` holds `size` bytes.
    let read = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            2,
            (&raw mut maximum).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 {
        return None;
    }
    let mut buffer = vec![0u8; usize::try_from(maximum).ok()?];
    let mut size = buffer.len();
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    // SAFETY: `buffer` holds `size` bytes, and the call lowers `size` to
    // what it wrote.
    let read = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            3,
            buffer.as_mut_ptr().cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 {
        return None;
    }
    buffer.truncate(size);
    split_process_arguments(&buffer)
}

/// A NUL-ended path in a fixed field; `None` when empty.
fn c_path(field: &[u8]) -> Option<PathBuf> {
    let end = field
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(field.len());
    (end > 0).then(|| Path::new(OsStr::from_bytes(&field[..end])).to_path_buf())
}

fn read_i32(record: &[u8], at: usize) -> i32 {
    record
        .get(at..at + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0, i32::from_ne_bytes)
}
