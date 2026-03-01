//! A virtual TCode device: a pseudo-terminal behind a fixed path, which
//! programs that drive a serial device open in place of one.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{self, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use rfp_core::tcode::command::CommandReader;
use rustix::{
    event::{PollFd, PollFlags, Timespec},
    fd::OwnedFd,
    fs::FlockOperation,
    fs::{Mode, OFlags},
    pty::OpenptFlags,
    termios::OptionalActions,
};

pub use super::DEVICE_NAME;
use super::{MotionSink, Owners, Program};

/// How long the worker waits for input before it checks for a stop.
const POLL_INTERVAL: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 100_000_000,
};
/// How long the worker waits while no program has the port open.
const IDLE_INTERVAL: Duration = Duration::from_millis(100);
/// How often the worker lifts the exclusive mode a program set, which would
/// keep the program from opening the port again after closing it.
const EXCLUSIVE_RESET: Duration = Duration::from_secs(1);

/// The terminals this process serves as virtual serial ports, and the paths
/// programs reach them through, resolved.
static SERVED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn served() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    SERVED.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Whether `path` leads to a virtual serial port: one this process serves,
/// or the USB serial device RustyFunPlayer creates. A serial output on it
/// would play the motion it sends back into the app, so outputs refuse it.
pub fn own_port(path: &Path) -> bool {
    let Ok(target) = path.canonicalize() else {
        return false;
    };
    served().contains(&target) || made_by_gadget(&target)
}

#[cfg(target_os = "linux")]
fn made_by_gadget(target: &Path) -> bool {
    super::usb_gadget::made_here(target)
}

/// macOS has no USB gadget to make a device with.
#[cfg(not(target_os = "linux"))]
fn made_by_gadget(_: &Path) -> bool {
    false
}

/// The open device. Dropping it closes the port and removes its path.
#[derive(Debug)]
pub struct VirtualSerial {
    path: PathBuf,
    device: PathBuf,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
    /// The pseudo-terminal's link, which this port owns.
    link: Option<Link>,
    /// Holds the lock that keeps a second instance off the port.
    _lock: File,
}

#[derive(Debug)]
struct Link {
    lock: PathBuf,
    watchdog: Option<process::Child>,
}

impl VirtualSerial {
    /// Opens a pseudo-terminal behind the link `path`. A link left by an
    /// instance that has exited is replaced; one that another running
    /// instance holds is refused.
    pub fn open(path: &Path, sink: Arc<dyn MotionSink>) -> io::Result<Self> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)?;
        }
        let lock = lock_path(path);
        let lock_file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(&lock)?;
        claim(&lock_file, path)?;

        let master = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
        rustix::pty::grantpt(&master)?;
        rustix::pty::unlockpt(&master)?;
        let device = PathBuf::from(OsString::from(
            rustix::pty::ptsname(&master, Vec::new())?
                .to_string_lossy()
                .into_owned(),
        ));
        rustix::io::ioctl_fionbio(&master, true)?;
        // Holding the terminal open keeps its settings, and the master readable,
        // between the programs that use it.
        let terminal = rustix::fs::open(
            &device,
            OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        // The terminal's settings apply to the programs that open it, so no
        // echo or line editing reaches them or comes back. Linux also takes
        // them through the master, which macOS refuses.
        make_raw(&terminal)?;

        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => fs::remove_file(path)?,
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} exists and is not a link", path.display()),
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        std::os::unix::fs::symlink(&device, path)?;
        let watchdog = watch_link(path, &device)
            .inspect_err(|error| {
                log::warn!("The virtual serial port cannot watch its path: {error}")
            })
            .ok();
        let (stop, worker) = match start(File::from(master), Some(terminal), sink) {
            Ok(started) => started,
            Err(error) => {
                let _ = fs::remove_file(path);
                return Err(error);
            }
        };
        Ok(Self {
            path: path.to_path_buf(),
            device,
            stop,
            worker: Some(worker),
            link: Some(Link { lock, watchdog }),
            _lock: lock_file,
        }
        .registered())
    }

    /// Serves `device`, a terminal that programs reach through `port`, such
    /// as the gadget end of a [`super::usb_gadget::UsbGadget`].
    pub fn open_device(device: &Path, port: &Path, sink: Arc<dyn MotionSink>) -> io::Result<Self> {
        let terminal = File::options()
            .read(true)
            .write(true)
            .custom_flags((OFlags::NOCTTY | OFlags::NONBLOCK).bits() as i32)
            .open(device)?;
        claim(&terminal, port)?;
        make_raw(&terminal)?;
        let lock = terminal.try_clone()?;
        let (stop, worker) = start(terminal, None, sink)?;
        Ok(Self {
            path: port.to_path_buf(),
            device: device.to_path_buf(),
            stop,
            worker: Some(worker),
            link: None,
            _lock: lock,
        }
        .registered())
    }

    fn registered(self) -> Self {
        served().extend(self.resolved());
        self
    }

    fn resolved(&self) -> impl Iterator<Item = PathBuf> {
        [&self.device, &self.path]
            .into_iter()
            .filter_map(|path| path.canonicalize().ok())
    }

    /// The path programs open.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The terminal this port reads.
    pub fn device(&self) -> &Path {
        &self.device
    }
}

impl Drop for VirtualSerial {
    fn drop(&mut self) {
        let resolved: Vec<PathBuf> = self.resolved().collect();
        served().retain(|path| !resolved.contains(path));
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let Some(link) = &mut self.link else {
            return;
        };
        if fs::read_link(&self.path).is_ok_and(|target| target == self.device) {
            let _ = fs::remove_file(&self.path);
        }
        let _ = fs::remove_file(&link.lock);
        if let Some(mut watchdog) = link.watchdog.take() {
            drop(watchdog.stdin.take());
            let _ = watchdog.wait();
        }
    }
}

/// Takes the lock on `file` that keeps a second instance off `port`.
fn claim(file: &File, port: &Path) -> io::Result<()> {
    rustix::fs::flock(file, FlockOperation::NonBlockingLockExclusive).map_err(|_| {
        io::Error::new(
            io::ErrorKind::AddrInUse,
            format!("{} is in use by another RustyFunPlayer", port.display()),
        )
    })
}

fn make_raw(terminal: impl rustix::fd::AsFd) -> io::Result<()> {
    let mut settings = rustix::termios::tcgetattr(&terminal)?;
    settings.make_raw();
    settings.set_speed(115_200)?;
    rustix::termios::tcsetattr(&terminal, OptionalActions::Now, &settings)?;
    Ok(())
}

fn start(
    port: File,
    terminal: Option<OwnedFd>,
    sink: Arc<dyn MotionSink>,
) -> io::Result<(Arc<AtomicBool>, thread::JoinHandle<()>)> {
    let stop = Arc::new(AtomicBool::new(false));
    let worker = thread::Builder::new()
        .name("virtual-serial".into())
        .spawn({
            let stop = stop.clone();
            move || serve(port, terminal.as_ref(), &*sink, &stop)
        })?;
    Ok((stop, worker))
}
/// Removes the link once this process has ended, however it ends, so that a
/// program that reconnects cannot reach an unrelated terminal that reuses
/// the number. A shell waits for the pipe from this process to close, then
/// removes the link if it still leads to `device`.
fn watch_link(link: &Path, device: &Path) -> io::Result<process::Child> {
    process::Command::new("/bin/sh")
        .args([
            "-c",
            "trap '' HUP INT TERM; while read -r _; do :; done; \
             [ \"$(readlink -- \"$1\")\" = \"$2\" ] && rm -f -- \"$1\"",
            "sh",
        ])
        .arg(link)
        .arg(device)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Away from the terminal's process group and its Ctrl+C.
        .process_group(0)
        .spawn()
}

fn lock_path(link: &Path) -> PathBuf {
    let mut lock = link.as_os_str().to_owned();
    lock.push(".lock");
    PathBuf::from(lock)
}

/// Reads `master` until `stop`. `terminal`, the other end of a pseudo-terminal,
/// is held open and kept out of exclusive mode.
fn serve(mut master: File, terminal: Option<&OwnedFd>, sink: &dyn MotionSink, stop: &AtomicBool) {
    let mut reader = CommandReader::default();
    // The held terminal hides a program closing the port, so what programs
    // moved stops only as the port closes.
    let owners = Owners::default();
    let mut program = Program::new(sink, &owners);
    let mut bytes = [0; 4096];
    let mut exclusive_reset = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        // Node serialport opens ports in exclusive mode.
        if let Some(terminal) = terminal
            && exclusive_reset.elapsed() >= EXCLUSIVE_RESET
        {
            let _ = rustix::termios::ioctl_tiocnxcl(terminal);
            exclusive_reset = Instant::now();
        }
        let mut fds = [PollFd::new(&master, PollFlags::IN)];
        if let Err(error) = rustix::event::poll(&mut fds, Some(&POLL_INTERVAL)) {
            if error == rustix::io::Errno::INTR {
                continue;
            }
            log::warn!("Virtual serial port stopped: {error}");
            return;
        }
        let count = match master.read(&mut bytes) {
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            // No program has the port open.
            Err(error) if error.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error()) => {
                thread::sleep(IDLE_INTERVAL);
                continue;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                log::warn!("Virtual serial port stopped: {error}");
                return;
            }
        };
        reader.read(&bytes[..count], |command| {
            if let Some(reply) = program.play(command) {
                reply_with(&mut master, &reply);
            }
        });
    }
}

/// Answers without waiting: a program that never reads its replies must not
/// hold up the motion it sends.
fn reply_with(master: &mut File, reply: &str) {
    let mut reply = reply.as_bytes();
    while !reply.is_empty() {
        match master.write(reply) {
            Ok(0) => return,
            Ok(written) => reply = &reply[written..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// Writes an `udevadm` to `directory` that also lists the device at `link`.
/// Programs that only offer the ports `udevadm info -e` reports, such as
/// those built on Node's `serialport`, see the device when this directory
/// leads their `PATH`.
pub fn write_port_listing(directory: &Path, link: &Path) -> io::Result<PathBuf> {
    let link = link
        .to_str()
        .filter(|link| !link.contains(['\n', '\0']))
        .ok_or_else(|| io::Error::other("The device path cannot be listed"))?;
    let real = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .chain([
            "/run/current-system/sw/bin".into(),
            "/usr/bin".into(),
            "/bin".into(),
        ])
        .filter(|candidate| candidate != directory)
        .map(|candidate| candidate.join("udevadm"))
        .find(|candidate| {
            candidate.metadata().is_ok_and(|metadata| {
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            })
        });
    let run_real = real
        .as_deref()
        .and_then(Path::to_str)
        .map_or_else(String::new, |real| {
            let real = quote(real);
            format!("if [ -x {real} ]; then {real} \"$@\" || status=$?; fi\n")
        });
    let link = quote(link);
    let script = format!(
        "#!/bin/sh\n\
         # Written by RustyFunPlayer: lists its virtual TCode device for programs\n\
         # that find serial ports with `udevadm info -e`.\n\
         status=0\n\
         {run_real}\
         if [ \"$1\" = info ] && [ \"$2\" = -e ] && [ -e {link} ]; then\n\
         \tprintf 'P: /devices/virtual/tty/ttyUSB-RustyFunPlayer\\nN: ttyUSB-RustyFunPlayer\\nE: DEVNAME=%s\\nE: SUBSYSTEM=tty\\nE: ID_VENDOR_ENC=RustyFunPlayer\\nE: ID_MODEL=Virtual TCode device\\n\\n' {link}\n\
         fi\n\
         exit $status\n"
    );
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    let path = directory.join("udevadm");
    let staged = directory.join(".udevadm.new");
    fs::write(&staged, script)?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
    fs::rename(&staged, &path)?;
    Ok(path)
}

/// `text` as one single-quoted shell word.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use std::process::Command as Process;

    use super::*;
    use crate::inputs::test_sink::Recorder;

    fn wait_for(mut done: impl FnMut() -> bool) -> bool {
        for _ in 0..100 {
            if done() {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn programs_open_the_path_move_axes_and_read_answers() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let link = directory.path().join("ports").join("tcode");
        let sink = Arc::new(Recorder::new(&["L0", "R0", "V0"]));
        let port = VirtualSerial::open(&link, sink.clone())?;
        assert_eq!(fs::read_link(&link)?, port.device());

        let mut client = File::options().read(true).write(true).open(&link)?;
        client.write_all(b"D1\nL0999I250 R0500 X0 L9500\n")?;
        let mut answer = [0; 12];
        client.read_exact(&mut answer)?;
        assert_eq!(&answer, b"TCode v0.3\r\n");
        assert!(wait_for(|| sink
            .moves
            .lock()
            .map_or(0, |moves| moves.len())
            == 2));
        assert_eq!(
            sink.take(),
            [
                ("L0".into(), 9990.0 / 9999.0, 0.25),
                ("R0".into(), 5000.0 / 9999.0, 0.0)
            ]
        );

        // A program that closes the port and opens it again carries on.
        drop(client);
        thread::sleep(Duration::from_millis(250));
        let mut client = File::options().read(true).write(true).open(&link)?;
        client.write_all(b"V05S5000\nDSTOP\n")?;
        let mut answer = [0; 6];
        client.read_exact(&mut answer)?;
        assert_eq!(&answer, b"STOP\r\n");
        let moves = sink.take();
        // Half a step at five ranges a second takes a tenth of a microsecond; the
        // stop then holds L0 and R0 and silences V0.
        assert_eq!((moves[0].0.as_str(), moves[0].1), ("V0", 5000.0 / 9999.0));
        assert!((moves[0].2 - 0.5 / 9999.0 / (50_000.0 / 9999.0)).abs() < 1e-12);
        assert_eq!(
            moves[1..],
            [
                ("L0".into(), 0.5, 0.0),
                ("R0".into(), 0.5, 0.0),
                ("V0".into(), 0.0, 0.0)
            ]
        );
        drop(client);
        drop(port);
        assert!(link.symlink_metadata().is_err());
        Ok(())
    }

    #[test]
    fn a_program_that_opened_the_port_exclusively_can_open_it_again() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let link = directory.path().join("tcode");
        let _port = VirtualSerial::open(&link, Arc::new(Recorder::new(&["L0"])))?;
        let client = File::options().read(true).write(true).open(&link)?;
        rustix::termios::ioctl_tiocexcl(&client)?;
        drop(client);
        assert!(wait_for(|| File::options().write(true).open(&link).is_ok()));
        Ok(())
    }

    #[test]
    fn an_existing_terminal_is_served_in_place() -> io::Result<()> {
        // A pseudo-terminal stands in for a USB gadget end: the test plays the
        // program on the master.
        let master = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
        rustix::pty::grantpt(&master)?;
        rustix::pty::unlockpt(&master)?;
        let device = PathBuf::from(
            rustix::pty::ptsname(&master, Vec::new())?
                .to_string_lossy()
                .into_owned(),
        );
        let sink = Arc::new(Recorder::new(&["L0"]));
        let port = VirtualSerial::open_device(&device, Path::new("/dev/ttyACM9"), sink.clone())?;
        assert_eq!(port.path(), Path::new("/dev/ttyACM9"));
        let error =
            VirtualSerial::open_device(&device, Path::new("/dev/ttyACM9"), sink.clone()).err();
        assert_eq!(
            error.map(|error| error.kind()),
            Some(io::ErrorKind::AddrInUse)
        );

        let mut program = File::from(master);
        program.write_all(b"D0\nL0999I100\n")?;
        let mut answer = [0; 16];
        program.read_exact(&mut answer)?;
        assert_eq!(&answer, b"RustyFunPlayer\r\n");
        assert!(wait_for(|| sink
            .moves
            .lock()
            .map_or(0, |moves| moves.len())
            == 1));
        assert_eq!(sink.take(), [("L0".into(), 9990.0 / 9999.0, 0.1)]);
        drop(port);
        assert!(device.exists(), "the device is not the port's to remove");
        Ok(())
    }

    #[test]
    fn serial_outputs_refuse_the_port_while_it_is_open() -> io::Result<()> {
        use crate::outputs::serial::{BlockingSerialConnection, SerialError, SerialSettings};

        let directory = tempfile::tempdir()?;
        let link = directory.path().join("tcode");
        let port = VirtualSerial::open(&link, Arc::new(Recorder::new(&["L0"])))?;
        for path in [link.clone(), port.device().to_path_buf()] {
            assert!(own_port(&path));
            let refused = BlockingSerialConnection::open(&SerialSettings::new(path.clone()));
            assert!(
                matches!(&refused, Err(SerialError::OwnPort(refused)) if *refused == path),
                "{refused:?}"
            );
        }
        let device = port.device().to_path_buf();
        drop(port);
        assert!(!own_port(&device));
        assert!(!own_port(Path::new("/dev/null")));
        Ok(())
    }

    #[test]
    fn the_link_goes_when_the_process_ends_without_closing_the_port() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let link = directory.path().join("tcode");
        let mut port = VirtualSerial::open(&link, Arc::new(Recorder::new(&["L0"])))?;
        // The pipe closes as it would if this process were killed.
        let watchdog = port
            .link
            .as_mut()
            .and_then(|link| link.watchdog.as_mut())
            .ok_or_else(|| io::Error::other("no watchdog"))?;
        drop(watchdog.stdin.take());
        assert!(wait_for(|| link.symlink_metadata().is_err()));
        drop(port);

        // A link that leads elsewhere by then belongs to a newer instance.
        let mut port = VirtualSerial::open(&link, Arc::new(Recorder::new(&["L0"])))?;
        fs::remove_file(&link)?;
        std::os::unix::fs::symlink("/dev/null", &link)?;
        let watchdog = port
            .link
            .as_mut()
            .and_then(|link| link.watchdog.as_mut())
            .ok_or_else(|| io::Error::other("no watchdog"))?;
        drop(watchdog.stdin.take());
        watchdog.wait()?;
        assert_eq!(fs::read_link(&link)?, Path::new("/dev/null"));
        Ok(())
    }

    #[test]
    fn a_running_instance_keeps_its_path_and_a_stale_link_is_replaced() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let link = directory.path().join("tcode");
        std::os::unix::fs::symlink("/dev/null", &link)?;
        let sink: Arc<dyn MotionSink> = Arc::new(Recorder::new(&["L0"]));
        let port = VirtualSerial::open(&link, sink.clone())?;
        assert_eq!(fs::read_link(&link)?, port.device());
        let error = VirtualSerial::open(&link, sink.clone()).err();
        assert_eq!(
            error.map(|error| error.kind()),
            Some(io::ErrorKind::AddrInUse)
        );
        assert_eq!(fs::read_link(&link)?, port.device());
        drop(port);

        fs::write(&link, "")?;
        let error = VirtualSerial::open(&link, sink).err();
        assert_eq!(
            error.map(|error| error.kind()),
            Some(io::ErrorKind::AlreadyExists)
        );
        Ok(())
    }

    #[test]
    fn the_port_listing_adds_the_device_to_udevadm() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let link = directory.path().join("it's here");
        let bin = directory.path().join("bin");
        let script = write_port_listing(&bin, &link)?;
        let listed = |arguments: &[&str]| -> io::Result<String> {
            // A test thread that forks while the script is written leaves it
            // open for writing in that child until it execs: "Text file busy".
            let mut attempts = 0;
            let output = loop {
                match Process::new(&script)
                    .args(arguments)
                    .env("PATH", "")
                    .output()
                {
                    Err(error)
                        if attempts < 50
                            && error.raw_os_error()
                                == Some(rustix::io::Errno::TXTBSY.raw_os_error()) =>
                    {
                        attempts += 1;
                        thread::sleep(Duration::from_millis(10));
                    }
                    result => break result?,
                }
            };
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        };
        // A real RustyFunPlayer gadget may be attached; only the injected entry counts.
        assert!(!listed(&["info", "-e"])?.contains("ttyUSB-RustyFunPlayer"));
        fs::write(&link, "")?;
        let listing = listed(&["info", "-e"])?;
        assert!(listing.contains("N: ttyUSB-RustyFunPlayer\n"), "{listing}");
        assert!(
            listing.contains(&format!("E: DEVNAME={}\n", link.display())),
            "{listing}"
        );
        assert!(!listed(&["info", "--version"])?.contains("ttyUSB-RustyFunPlayer"));
        Ok(())
    }
}
