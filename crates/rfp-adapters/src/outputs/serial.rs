//! Native serial discovery and cancellable, bounded-time TCode I/O.

use std::{collections::BTreeMap, path::PathBuf, time::Duration};

#[cfg(target_os = "linux")]
pub(crate) mod access;
mod blocking;
mod fixed;
pub use crate::outputs::tcode_worker::{
    FixedOutputState as FixedSerialState, OutputPacing as SerialPacing,
    OutputWorker as SerialWorker, OutputWorkerState as SerialWorkerState,
    OutputWorkerStatus as SerialWorkerStatus,
};
pub use blocking::BlockingSerialConnection;
pub use fixed::{FixedSerialError, FixedSerialSession};

pub use serialport::{DataBits, FlowControl, Parity, SerialPortType, StopBits, UsbPortInfo};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StickParity {
    Mark,
    Space,
}

/// Whether a port the user lacks permission for asks the OS for access.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AccessPrompt {
    #[default]
    Never,
    /// Ask unless an earlier request for the same device was not granted.
    UnlessDeclined,
    Always,
}

#[derive(Clone, Debug)]
pub struct SerialSettings {
    pub path: PathBuf,
    pub baud_rate: u32,
    pub data_bits: DataBits,
    pub stop_bits: StopBits,
    pub parity: Parity,
    pub stick_parity: Option<StickParity>,
    pub flow_control: FlowControl,
    pub combined_flow_control: bool,
    pub dtr: Option<bool>,
    pub rts: Option<bool>,
    /// A missing timeout allows the operation to wait until cancellation.
    pub read_timeout: Option<Duration>,
    pub write_timeout: Option<Duration>,
    pub access_prompt: AccessPrompt,
}

impl SerialSettings {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            baud_rate: 115_200,
            data_bits: DataBits::Eight,
            stop_bits: StopBits::One,
            parity: Parity::None,
            stick_parity: None,
            flow_control: FlowControl::None,
            combined_flow_control: false,
            dtr: Some(true),
            rts: Some(true),
            read_timeout: Some(Duration::from_millis(250)),
            write_timeout: Some(Duration::from_millis(250)),
            access_prompt: AccessPrompt::Never,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SerialError {
    #[error("serial configuration failed: {0}")]
    Configuration(#[from] serialport::Error),
    #[error("serial I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("the serial path is not valid UTF-8")]
    InvalidPath,
    #[error("serial operation timed out")]
    Timeout,
    #[error("serial connection was stopped")]
    Stopped,
    #[error("serial device stopped accepting bytes before the last frame could finish")]
    IncompleteFrame,
    #[error("serial output failed earlier; reconnect before sending again")]
    Disconnected,
    #[error("serial input byte count cannot be used as a buffer length")]
    InputCountOverflow,
    #[error("serial timeout is outside the supported finite millisecond range")]
    InvalidTimeout,
    #[error("serial baud rate must be a positive signed 32-bit integer")]
    InvalidBaudRate,
    #[error("the serial driver cannot apply the selected line settings")]
    UnsupportedFraming,
    #[error("access to {} was not granted", .0.display())]
    AccessDenied(PathBuf),
    #[error("could not request access to {}: {detail}", .device.display())]
    AccessRequest { device: PathBuf, detail: String },
    #[error(
        "{} is RustyFunPlayer's own virtual serial port; an output on it would play its motion back into the app",
        .0.display()
    )]
    OwnPort(PathBuf),
}

#[derive(Clone, Debug)]
pub struct SerialDevice {
    pub path: PathBuf,
    pub stable_path: Option<PathBuf>,
    pub kind: SerialPortType,
}

impl SerialDevice {
    /// The ID a serial output saves for this device: its stable path, else
    /// its USB IDs and serial number, else its path.
    pub fn device_id(&self) -> String {
        if self.stable_path.is_none()
            && let SerialPortType::UsbPort(usb) = &self.kind
            && let Some(serial) = usb
                .serial_number
                .as_deref()
                .map(str::trim)
                .filter(|serial| !serial.is_empty())
        {
            return format!("USB {:04x}:{:04x} / {serial}", usb.vid, usb.pid);
        }
        self.stable_path
            .as_ref()
            .unwrap_or(&self.path)
            .to_string_lossy()
            .into_owned()
    }
}

/// Asks polkit for read and write access to the serial port at `path` until
/// udev recreates its node. Returns whether access was granted; `false`
/// without a request when `path` is no serial port. Blocks until the user
/// answers the dialog.
#[cfg(target_os = "linux")]
pub fn request_access(path: &std::path::Path) -> Result<bool, SerialError> {
    access::request(
        path,
        AccessPrompt::Always,
        &std::sync::atomic::AtomicBool::new(false),
    )
}

/// Whether [`request_access`] can ask at all: polkit's pkexec and setfacl
/// are installed where only root can replace them.
#[cfg(target_os = "linux")]
pub fn can_request_access() -> bool {
    access::available()
}

/// Blocking platform enumeration. Call on an I/O worker, never the motion or UI thread.
pub fn discover() -> Result<Vec<SerialDevice>, SerialError> {
    let aliases = stable_aliases()?;
    let mut devices: Vec<_> = serialport::available_ports()?
        .into_iter()
        .map(|port| {
            let path = PathBuf::from(port.port_name);
            let stable_path = aliases.get(&path).cloned();
            SerialDevice {
                path,
                stable_path,
                kind: port.port_type,
            }
        })
        .filter(|device| !own_port(&device.path) && listed(&device.path))
        .collect();
    devices.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(devices)
}

/// macOS lists every port twice. Its `/dev/cu.*` callout node opens without
/// waiting for carrier detect, as a device needs; the `/dev/tty.*` dial-in
/// twin would block. The built-in Bluetooth and debug ports are no devices.
#[cfg(target_os = "macos")]
fn listed(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("cu."))
        .is_some_and(|name| !matches!(name, "Bluetooth-Incoming-Port" | "debug-console"))
}

#[cfg(not(target_os = "macos"))]
fn listed(_: &std::path::Path) -> bool {
    true
}

#[cfg(target_os = "linux")]
fn stable_aliases() -> Result<BTreeMap<PathBuf, PathBuf>, std::io::Error> {
    let entries = match std::fs::read_dir("/dev/serial/by-id") {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error),
    };
    let mut paths = entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.sort();
    let mut aliases = BTreeMap::new();
    for path in paths {
        match path.canonicalize() {
            Ok(target) => {
                aliases.entry(target).or_insert(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(aliases)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::inputs::virtual_serial::own_port;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn own_port(_: &std::path::Path) -> bool {
    false
}

#[cfg(not(target_os = "linux"))]
fn stable_aliases() -> Result<BTreeMap<PathBuf, PathBuf>, std::io::Error> {
    Ok(BTreeMap::new())
}

fn port_builder(settings: &SerialSettings) -> Result<serialport::SerialPortBuilder, SerialError> {
    // Every connection opens through here, so no output, scan or automatic
    // connect can reach the virtual serial port.
    if own_port(&settings.path) {
        return Err(SerialError::OwnPort(settings.path.clone()));
    }
    if settings.baud_rate == 0 || settings.baud_rate > i32::MAX as u32 {
        return Err(SerialError::InvalidBaudRate);
    }
    // The original properties use signed 32-bit milliseconds.
    let maximum = Duration::from_millis(i32::MAX as u64);
    if settings
        .read_timeout
        .is_some_and(|timeout| timeout > maximum)
        || settings
            .write_timeout
            .is_some_and(|timeout| timeout > maximum || timeout.is_zero())
    {
        return Err(SerialError::InvalidTimeout);
    }
    #[cfg(not(target_os = "linux"))]
    if settings.stick_parity.is_some() || settings.combined_flow_control {
        return Err(SerialError::UnsupportedFraming);
    }
    let path = settings.path.to_str().ok_or(SerialError::InvalidPath)?;
    let parity = if settings.stick_parity.is_some() {
        Parity::None
    } else {
        settings.parity
    };
    let builder = serialport::new(path, settings.baud_rate)
        .data_bits(settings.data_bits)
        .stop_bits(settings.stop_bits)
        .parity(parity)
        .flow_control(settings.effective_flow_control());
    Ok(match settings.dtr {
        Some(dtr) => builder.dtr_on_open(dtr),
        None => builder.preserve_dtr_on_open(),
    })
}

impl SerialSettings {
    fn effective_flow_control(&self) -> FlowControl {
        if self.combined_flow_control {
            FlowControl::Hardware
        } else {
            self.flow_control
        }
    }

    fn manual_rts(&self) -> Option<bool> {
        if self.effective_flow_control() == FlowControl::Hardware {
            None
        } else {
            self.rts
        }
    }
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn apply_extended_framing(
    port: &impl std::os::fd::AsRawFd,
    settings: &SerialSettings,
) -> Result<(), SerialError> {
    use rustix::{
        fd::BorrowedFd,
        termios::{ControlModes, InputModes, OptionalActions, tcgetattr, tcsetattr},
    };

    if settings.stick_parity.is_none() && !settings.combined_flow_control {
        return Ok(());
    }
    // The port retains the fd for the duration of these synchronous calls.
    // The borrowed descriptor never escapes this function.
    let fd = unsafe { BorrowedFd::borrow_raw(port.as_raw_fd()) };
    let mut termios = tcgetattr(fd).map_err(std::io::Error::from)?;
    let parity = ControlModes::PARENB | ControlModes::CMSPAR;
    let software_flow = InputModes::IXON | InputModes::IXOFF;
    if let Some(stick) = settings.stick_parity {
        termios.control_modes.insert(parity);
        termios
            .control_modes
            .set(ControlModes::PARODD, stick == StickParity::Mark);
    }
    if settings.combined_flow_control {
        termios.control_modes.insert(ControlModes::CRTSCTS);
        termios.input_modes.insert(software_flow);
    }
    tcsetattr(fd, OptionalActions::Now, &termios).map_err(std::io::Error::from)?;
    let applied = tcgetattr(fd).map_err(std::io::Error::from)?;
    if settings.stick_parity.is_some()
        && applied.control_modes & (parity | ControlModes::PARODD)
            != termios.control_modes & (parity | ControlModes::PARODD)
        || settings.combined_flow_control
            && (!applied.control_modes.contains(ControlModes::CRTSCTS)
                || !applied.input_modes.contains(software_flow))
    {
        return Err(SerialError::UnsupportedFraming);
    }
    Ok(())
}

fn append_ascii(bytes: &[u8], text: &mut String) {
    text.reserve(bytes.len());
    text.extend(
        bytes
            .iter()
            .map(|byte| char::from(if byte.is_ascii() { *byte } else { b'?' })),
    );
}
