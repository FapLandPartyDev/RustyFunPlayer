//! Isolate OS port enumeration so an unresponsive system query cannot hold the GUI open.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
    process::Stdio,
    time::Duration,
};

use rfp_adapters::outputs::serial::{SerialDevice, SerialPortType};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    runtime::Handle,
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

use crate::i18n::tr;

pub(crate) const ARGUMENT: &str = "--internal-list-serial-ports";
const DEADLINE: Duration = Duration::from_secs(10);
const REAP_DEADLINE: Duration = Duration::from_secs(1);

type Ports = io::Result<Vec<Port>>;

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Port {
    pub(crate) path: OsString,
    pub(crate) name: String,
    pub(crate) manufacturer: Option<String>,
    pub(crate) device_id: String,
}

pub(crate) fn find_device<'a>(ports: &'a [Port], device_id: &str) -> Option<&'a Port> {
    let mut exact = ports.iter().filter(|port| port.device_id == device_id);
    if let Some(port) = exact.next() {
        return exact.next().is_none().then_some(port);
    }

    let requested = OsStr::new(device_id);
    let mut aliases = ports.iter().filter(|port| {
        let path = Path::new(&port.path);
        path.parent() == Some(Path::new("/dev/serial/by-id"))
            && (path.as_os_str() == requested || path.file_name() == Some(requested))
    });
    let port = aliases.next()?;
    aliases.next().is_none().then_some(port)
}

impl From<SerialDevice> for Port {
    fn from(device: SerialDevice) -> Self {
        let path = device.stable_path.as_ref().unwrap_or(&device.path);
        let short_name = device
            .path
            .file_name()
            .unwrap_or(device.path.as_os_str())
            .to_string_lossy();
        let mut name = short_name.into_owned();
        let mut manufacturer = None;
        let device_id = device.device_id();
        if let SerialPortType::UsbPort(usb) = device.kind {
            manufacturer = usb.manufacturer.filter(|name| !name.trim().is_empty());
            if let Some(product) = usb
                .product
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
            {
                name = format!("{product} ({name})");
            }
        }
        Self {
            path: path.as_os_str().to_owned(),
            name,
            manufacturer,
            device_id,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Discovery {
    queries: mpsc::UnboundedSender<Query>,
    worker: JoinHandle<()>,
    next: u64,
}

#[derive(Debug)]
pub(crate) struct Refresh {
    pub(crate) id: u64,
    _cancel_on_drop: oneshot::Sender<()>,
}

struct Query {
    cancelled: oneshot::Receiver<()>,
    result: oneshot::Sender<Ports>,
}

impl Discovery {
    pub(crate) fn start(runtime: &Handle) -> Self {
        let (queries, mut receiver) = mpsc::unbounded_channel::<Query>();
        let worker = runtime.spawn(async move {
            while let Some(Query {
                mut cancelled,
                result,
            }) = receiver.recv().await
            {
                if matches!(
                    cancelled.try_recv(),
                    Err(oneshot::error::TryRecvError::Empty)
                ) {
                    let _ = result.send(list_ports(cancelled).await);
                }
            }
        });
        Self {
            queries,
            worker,
            next: 0,
        }
    }

    pub(crate) fn refresh(&mut self) -> (Refresh, oneshot::Receiver<Ports>) {
        self.next = self.next.wrapping_add(1);
        let (_cancel_on_drop, cancelled) = oneshot::channel();
        let (result, completed) = oneshot::channel();
        let _ = self.queries.send(Query { cancelled, result });
        (
            Refresh {
                id: self.next,
                _cancel_on_drop,
            },
            completed,
        )
    }

    pub(crate) async fn finish(self) -> io::Result<()> {
        drop(self.queries);
        self.worker.await.map_err(io::Error::other)
    }
}

pub(crate) fn write_ports() -> io::Result<()> {
    let ports: Vec<Port> = rfp_adapters::outputs::serial::discover()
        .map_err(io::Error::other)?
        .into_iter()
        .map(Port::from)
        .collect();
    serde_json::to_writer(io::stdout().lock(), &ports).map_err(io::Error::other)
}

async fn list_ports(cancelled: oneshot::Receiver<()>) -> Ports {
    let mut command = Command::new(std::env::current_exe()?);
    command.arg(ARGUMENT);
    list_using(command, cancelled, DEADLINE).await
}

async fn list_using(
    mut command: Command,
    mut cancelled: oneshot::Receiver<()>,
    deadline: Duration,
) -> Ports {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("Missing port list pipe"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("Missing discovery diagnostic pipe"))?;
    let completed = tokio::select! {
        _ = &mut cancelled => Err(io::Error::new(
            io::ErrorKind::Interrupted,
            tr().msg_output_serial_refresh_cancelled(),
        )),
        result = tokio::time::timeout(deadline, async {
            tokio::try_join!(child.wait(), read_all(stdout), read_all(stderr))
        }) => result.unwrap_or_else(|_| Err(io::Error::new(
            io::ErrorKind::TimedOut,
            tr().msg_output_serial_refresh_timed_out(),
        ))),
    };
    let (status, stdout, stderr) = match completed {
        Ok(output) => output,
        Err(error) => {
            // Reap explicitly before accepting another query or letting the
            // application runtime shut down.
            let _ = tokio::time::timeout(REAP_DEADLINE, child.kill()).await;
            return Err(error);
        }
    };
    if !status.success() {
        let diagnostic = String::from_utf8_lossy(&stderr);
        return Err(io::Error::other(tr().msg_output_serial_refresh_failed(
            status.to_string(),
            diagnostic.trim(),
        )));
    }
    serde_json::from_slice(&stdout).map_err(io::Error::other)
}

async fn read_all(mut pipe: impl AsyncRead + Unpin) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    pipe.read_to_end(&mut data).await?;
    Ok(data)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn port(path: &str, device_id: &str) -> Port {
        Port {
            path: path.into(),
            name: String::new(),
            manufacturer: None,
            device_id: device_id.into(),
        }
    }

    #[test]
    fn device_id_matches_exactly_or_resolves_a_unique_by_id_alias() {
        let ports = [
            port("/dev/ttyUSB12", "USB 0403:6001 / Alpha"),
            port("/dev/serial/by-id/usb-Beta", "/dev/serial/by-id/usb-Beta"),
            port("/dev/serial/by-id/usb-Gamma", "USB 0403:6001 / Gamma"),
        ];
        assert!(find_device(&ports, "USB 0403:6001 / Alpha").is_some());
        assert!(find_device(&ports, "USB 0403:6001 / alpha").is_none());
        assert!(find_device(&ports, "/dev/ttyUSB12").is_none());
        assert_eq!(
            find_device(&ports, "usb-Beta").map(|port| &port.path),
            Some(&ports[1].path)
        );
        assert_eq!(
            find_device(&ports, "/dev/serial/by-id/usb-Beta").map(|port| &port.path),
            Some(&ports[1].path)
        );
        assert!(find_device(&ports, "/dev/serial/by-id/usb-Gamma").is_some());
        assert!(find_device(&ports, "/dev/serial/by-id/usb-missing").is_none());
    }

    #[test]
    fn ambiguous_devices_are_never_selected() {
        let repeated = "USB 0403:6001 / repeated";
        let ports = [
            port("/dev/ttyUSB12", repeated),
            port("/dev/ttyUSB13", repeated),
            port("/dev/serial/by-id/usb-duplicate", "First"),
            port("/dev/serial/by-id/usb-duplicate", "Second"),
        ];
        assert!(find_device(&ports, repeated).is_none());
        assert!(find_device(&ports, "usb-duplicate").is_none());
    }

    #[tokio::test]
    async fn an_unresponsive_discovery_process_releases_its_deadline()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut command = Command::new("sleep");
        command.arg("10");
        let (_keep_running, cancelled) = oneshot::channel();
        match list_using(command, cancelled, Duration::from_millis(50)).await {
            Err(error) => assert_eq!(error.kind(), io::ErrorKind::TimedOut),
            Ok(_) => return Err("stalled discovery unexpectedly completed".into()),
        }
        Ok(())
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[tokio::test]
    async fn cancelled_discovery_reaps_the_process_before_completing()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let pid_file = directory.path().join("pid");
        let mut command = Command::new("sh");
        command
            .args(["-c", r#"printf '%s\n' "$$" > "$1"; exec sleep 10"#, "sh"])
            .arg(&pid_file);
        let (cancel, cancelled) = oneshot::channel();
        let task = tokio::spawn(list_using(command, cancelled, Duration::from_secs(10)));
        let pid = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Ok(text) = std::fs::read_to_string(&pid_file)
                    && let Ok(pid) = text.trim().parse::<u32>()
                {
                    return pid;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        drop(cancel);
        let result = tokio::time::timeout(Duration::from_secs(3), task).await??;
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Interrupted));
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
        Ok(())
    }
}
