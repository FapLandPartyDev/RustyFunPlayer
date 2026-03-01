//! Inputs that let other programs move the axes: programs that can only
//! drive a device of their own send their motion here, and the outputs play
//! it on the real device.

use std::{
    io,
    net::SocketAddr,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use rfp_core::{
    axis::AxisId,
    tcode::command::{Command, Pace, Query},
};

use crate::playback::{PlaybackAction, PlaybackClient};

pub mod intiface_relay;
pub mod tcode_network;
#[cfg(target_os = "linux")]
pub mod usb_gadget;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod virtual_serial;
pub mod web_pages;

/// The name the TCode inputs answer `D0` with.
pub const DEVICE_NAME: &str = "RustyFunPlayer";
/// Moves with easing or gradients play as linear moves, so the TCode inputs
/// report the version without them.
const VERSION: &str = "TCode v0.3";

/// Where incoming motion goes: the playback owner, or a test.
pub trait MotionSink: Send + Sync + 'static {
    /// The player's axes.
    fn axes(&self) -> Vec<AxisId>;
    /// The axis's current value, or `None` for an axis the player lacks.
    fn value(&self, axis: AxisId) -> Option<f64>;
    /// Moves `axis` to `target`, from 0 to 1, over `duration` seconds.
    fn transition(&self, axis: AxisId, target: f64, duration: f64);
}

impl<E: std::fmt::Display + Send + 'static> MotionSink for PlaybackClient<E> {
    fn axes(&self) -> Vec<AxisId> {
        self.snapshot().axes.iter().map(|axis| axis.id).collect()
    }

    fn value(&self, axis: AxisId) -> Option<f64> {
        self.axis_value(axis)
    }

    fn transition(&self, axis: AxisId, target: f64, duration: f64) {
        // Admission is the only failure worth seeing: a stopped owner.
        // The completion would only repeat it, so it is not awaited.
        if let Err(error) = self.queue(PlaybackAction::ExternalMotion {
            axis,
            target,
            duration,
        }) {
            log::debug!("Input motion for {axis} was refused: {error}");
        }
    }
}

/// Whether `axis` is an intensity, as vibration is, rather than a position.
pub fn is_intensity(axis: AxisId) -> bool {
    axis.as_bytes().first() == Some(&b'V')
}

/// Stops `axis` as firmware stops it: a position holds where it is and an
/// intensity falls silent.
fn stop(sink: &dyn MotionSink, axis: AxisId) {
    if is_intensity(axis) {
        sink.transition(axis, 0.0, 0.0);
    } else if let Some(value) = sink.value(axis) {
        sink.transition(axis, value, 0.0);
    }
}

/// Which program last moved each axis of one input, so a program that leaves
/// stops only the axes no other program has moved since.
#[derive(Debug, Default)]
pub(crate) struct Owners {
    next: AtomicU64,
    axes: Mutex<Vec<(AxisId, u64)>>,
}

impl Owners {
    fn axes(&self) -> std::sync::MutexGuard<'_, Vec<(AxisId, u64)>> {
        self.axes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

/// One program's TCode. The axes it moved last stop as it leaves, as a
/// device stops when its connection drops, so a long move or a vibration
/// does not outlast the program.
pub(crate) struct Program<'a> {
    sink: &'a dyn MotionSink,
    owners: &'a Owners,
    id: u64,
}

impl<'a> Program<'a> {
    pub(crate) fn new(sink: &'a dyn MotionSink, owners: &'a Owners) -> Self {
        Self {
            sink,
            owners,
            id: owners.next.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Plays `command` as [`apply_tcode`] does. Motion is queued under the
    /// owners lock, so a program that leaves meanwhile cannot stop it.
    pub(crate) fn play(&mut self, command: Command) -> Option<String> {
        let mut axes = self.owners.axes();
        if let Command::Moves(moves) = &command {
            for command in moves {
                // An axis the player lacks plays nothing, so it needs no stop.
                if self.sink.value(command.axis).is_none() {
                    continue;
                }
                match axes.iter_mut().find(|(axis, _)| *axis == command.axis) {
                    Some((_, owner)) => *owner = self.id,
                    None => axes.push((command.axis, self.id)),
                }
            }
        }
        apply_tcode(command, self.sink)
    }
}

impl Drop for Program<'_> {
    fn drop(&mut self) {
        // Stopping under the lock keeps a stop from replacing a move another
        // program queues meanwhile.
        let mut axes = self.owners.axes();
        axes.retain(|&(axis, owner)| {
            let own = owner == self.id;
            if own {
                stop(self.sink, axis);
            }
            !own
        });
    }
}

/// Plays a TCode `command` as a device would and returns the device's
/// answer, if it has one.
fn apply_tcode(command: Command, sink: &dyn MotionSink) -> Option<String> {
    match command {
        Command::Moves(moves) => {
            for command in moves.iter() {
                let Some(current) = sink.value(command.axis) else {
                    continue;
                };
                let duration = match command.pace {
                    Pace::Immediate => 0.0,
                    Pace::Interval(duration) => duration,
                    Pace::Speed(speed) => (command.target - current).abs() / speed,
                };
                sink.transition(command.axis, command.target, duration);
            }
            None
        }
        Command::Query(Query::Name) => Some(format!("{DEVICE_NAME}\r\n")),
        Command::Query(Query::Version) => Some(format!("{VERSION}\r\n")),
        Command::Query(Query::Axes) => Some(
            sink.axes()
                .iter()
                .map(|axis| format!("{axis} 0 9999 {axis}\r\n"))
                .collect(),
        ),
        Command::Stop => {
            for axis in sink.axes() {
                stop(sink, axis);
            }
            Some("STOP\r\n".into())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Protocol {
    Tcp,
    Udp,
}

impl Protocol {
    const fn name(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

/// The ports this process's inputs listen on, on the loopback interface.
static LISTENING: Mutex<Vec<(Protocol, u16)>> = Mutex::new(Vec::new());
/// The local addresses of this process's output sockets.
static OUTPUT_SOCKETS: Mutex<Vec<(Protocol, SocketAddr)>> = Mutex::new(Vec::new());

fn locked<T>(list: &'static Mutex<Vec<T>>) -> std::sync::MutexGuard<'static, Vec<T>> {
    list.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn forget<T: PartialEq>(list: &'static Mutex<Vec<T>>, entry: &T) {
    let mut list = locked(list);
    if let Some(index) = list.iter().position(|known| known == entry) {
        list.remove(index);
    }
}

/// An input's port, known while the input listens so that outputs refuse it.
#[derive(Debug)]
struct Listening {
    protocol: Protocol,
    port: u16,
}

impl Listening {
    fn new(protocol: Protocol, port: u16) -> Self {
        locked(&LISTENING).push((protocol, port));
        Self { protocol, port }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        forget(&LISTENING, &(self.protocol, self.port));
    }
}

/// An output socket, known while it is open so that inputs ignore what it
/// sends.
#[derive(Debug)]
pub(crate) struct OutputSocket {
    protocol: Protocol,
    local: SocketAddr,
}

impl OutputSocket {
    /// Registers the socket whose local address is `local`, if it has one.
    pub(crate) fn register(protocol: Protocol, local: io::Result<SocketAddr>) -> Option<Self> {
        let local = canonical(local.ok()?);
        locked(&OUTPUT_SOCKETS).push((protocol, local));
        Some(Self { protocol, local })
    }
}

impl Drop for OutputSocket {
    fn drop(&mut self) {
        forget(&OUTPUT_SOCKETS, &(self.protocol, self.local));
    }
}

fn canonical(address: SocketAddr) -> SocketAddr {
    SocketAddr::new(address.ip().to_canonical(), address.port())
}

/// Refuses `address` when it reaches one of this process's inputs: an
/// output there would play the motion it sends back into the axes.
pub(crate) fn refuse_own_input(protocol: Protocol, address: SocketAddr) -> io::Result<()> {
    // The inputs listen on 127.0.0.1 only, which 0.0.0.0 also reaches.
    let ip = address.ip().to_canonical();
    if (ip == std::net::Ipv4Addr::LOCALHOST || ip == std::net::Ipv4Addr::UNSPECIFIED)
        && locked(&LISTENING).contains(&(protocol, address.port()))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} port {} is RustyFunPlayer's own input; sending there would play the motion back into it",
                protocol.name(),
                address.port()
            ),
        ));
    }
    Ok(())
}

/// Whether the program at `peer` is this process: one of its registered
/// output sockets or, on Linux, any of its sockets has `peer` as its local
/// address.
fn from_this_process(protocol: Protocol, peer: SocketAddr) -> bool {
    from_own_output(protocol, peer) || listed_in_proc(protocol, peer)
}

/// Whether `peer` is the local address of one of this process's outputs.
fn from_own_output(protocol: Protocol, peer: SocketAddr) -> bool {
    let peer = canonical(peer);
    locked(&OUTPUT_SOCKETS).iter().any(|&(known, local)| {
        known == protocol
            && local.port() == peer.port()
            && (local.ip() == peer.ip() || local.ip().is_unspecified())
    })
}

/// Whether one of this process's sockets has `peer` as its local address.
/// Only Linux lists them in /proc.
fn listed_in_proc(protocol: Protocol, peer: SocketAddr) -> bool {
    let SocketAddr::V4(peer) = peer else {
        return false;
    };
    // /proc/net writes the address in memory order, the port in hex.
    let address = format!(
        "{:08X}:{:04X}",
        u32::from_ne_bytes(peer.ip().octets()),
        peer.port()
    );
    let table = match protocol {
        Protocol::Tcp => "/proc/net/tcp",
        Protocol::Udp => "/proc/net/udp",
    };
    let Ok(table) = std::fs::read_to_string(table) else {
        return false;
    };
    let sockets: Vec<String> = table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let inode = fields.get(9).filter(|inode| **inode != "0")?;
            (fields.get(1) == Some(&address.as_str())).then(|| format!("socket:[{inode}]"))
        })
        .collect();
    !sockets.is_empty()
        && std::fs::read_dir("/proc/self/fd").is_ok_and(|descriptors| {
            descriptors.flatten().any(|descriptor| {
                std::fs::read_link(descriptor.path()).is_ok_and(|target| {
                    sockets
                        .iter()
                        .any(|socket| target.as_os_str() == socket.as_str())
                })
            })
        })
}

/// An optional basename for the USB host port under /dev.
pub fn valid_usb_device_name(name: &str) -> bool {
    name.is_empty()
        || (name.len() <= 64
            && !name.starts_with("tty")
            && name.as_bytes()[0].is_ascii_alphanumeric()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte)))
}

#[cfg(test)]
pub(crate) mod test_sink {
    use std::sync::Mutex;

    use super::*;

    /// Records transitions and reports each axis at its last target.
    #[derive(Debug, Default)]
    pub struct Recorder {
        pub axes: Vec<AxisId>,
        pub moves: Mutex<Vec<(AxisId, f64, f64)>>,
    }

    impl Recorder {
        pub fn new(axes: &[&str]) -> Self {
            Self {
                axes: axes.iter().filter_map(|axis| axis.parse().ok()).collect(),
                moves: Mutex::default(),
            }
        }

        pub fn take(&self) -> Vec<(String, f64, f64)> {
            std::mem::take(&mut *self.moves.lock().unwrap_or_else(|error| error.into_inner()))
                .into_iter()
                .map(|(axis, target, duration)| (axis.to_string(), target, duration))
                .collect()
        }
    }

    impl MotionSink for Recorder {
        fn axes(&self) -> Vec<AxisId> {
            self.axes.clone()
        }

        fn value(&self, axis: AxisId) -> Option<f64> {
            self.axes.contains(&axis).then(|| {
                self.moves
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .iter()
                    .rev()
                    .find(|(moved, ..)| *moved == axis)
                    .map_or(0.5, |(_, target, _)| *target)
            })
        }

        fn transition(&self, axis: AxisId, target: f64, duration: f64) {
            self.moves
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push((axis, target, duration));
        }
    }
}
