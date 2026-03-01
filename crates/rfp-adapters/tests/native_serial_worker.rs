//! Real kernel-PTY ownership, input, failure and reconnect boundaries.
#![cfg(unix)]

use rfp_adapters::outputs::serial::{
    FixedSerialState, SerialPacing, SerialSettings, SerialWorker, SerialWorkerState,
    SerialWorkerStatus,
};
use rfp_core::{
    axis::AxisId,
    number::culture::NumberSymbols,
    output::FixedOutputSettings,
    tcode::{TCode, input::Gesture},
};
use serialport::SerialPort;
use std::{
    error::Error,
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Debug)]
struct State {
    value: AtomicU64,
    sync: AtomicUsize,
    inputs: AtomicUsize,
    enabled: AtomicBool,
    symbols: Arc<NumberSymbols>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            value: AtomicU64::new(0.5_f64.to_bits()),
            sync: AtomicUsize::new(0),
            inputs: AtomicUsize::new(0),
            enabled: AtomicBool::new(true),
            symbols: Arc::new(NumberSymbols::default()),
        }
    }
}
impl FixedSerialState for State {
    type Error = io::Error;
    fn value(&self, _: AxisId) -> io::Result<f64> {
        if self.sync.load(Ordering::Acquire) == 0 {
            return Err(io::Error::other("sample before sync"));
        }
        Ok(f64::from_bits(self.value.load(Ordering::Acquire)))
    }
    fn range(&self, _: AxisId) -> (f64, f64) {
        (0.0, 1.0)
    }
    fn enabled(&self, _: AxisId) -> bool {
        self.enabled.load(Ordering::Acquire)
    }
    fn publish(&self, _: Gesture<'_>) -> io::Result<()> {
        self.inputs.fetch_add(1, Ordering::Release);
        Ok(())
    }
    fn parse_input_integer(&self, text: &str) -> io::Result<i32> {
        text.parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
    fn update_settings(&self) -> FixedOutputSettings {
        FixedOutputSettings {
            offload_elapsed_time: true,
            ..FixedOutputSettings::default()
        }
    }
    fn output_symbols(&self) -> Arc<NumberSymbols> {
        self.symbols.clone()
    }
}
impl SerialWorkerState for State {
    fn synchronize(&self) -> io::Result<()> {
        self.sync.fetch_add(1, Ordering::Release);
        Ok(())
    }
    fn pacing(&self) -> SerialPacing {
        SerialPacing::default()
    }
}
fn wait(mut predicate: impl FnMut() -> bool) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !predicate() {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "serial worker observation",
            ));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}
fn frame(peer: &mut serialport::TTYPort) -> io::Result<Vec<u8>> {
    let mut frame = Vec::new();
    while frame.last() != Some(&b'\n') {
        let mut byte = [0];
        peer.read_exact(&mut byte)?;
        frame.push(byte[0]);
        if frame.len() > 100 {
            return Err(io::Error::other("unterminated frame"));
        }
    }
    Ok(frame)
}

#[test]
fn actual_worker_sync_input_dirty_silence_and_fresh_reconnect() -> Result<(), Box<dyn Error>> {
    let (mut peer, slave) = serialport::TTYPort::pair()?;
    peer.set_timeout(Duration::from_secs(2))?;
    let mut settings = SerialSettings::new(slave.name().ok_or("missing slave path")?.into());
    settings.dtr = None;
    settings.rts = None;
    drop(slave);
    let state = Arc::new(State::default());
    let axes = vec![(AxisId::STROKE, 0.5)];
    let worker = SerialWorker::start(
        settings.clone(),
        axes.clone(),
        TCode::new(4)?,
        state.clone(),
    )?;
    let status = worker.subscribe();
    wait(|| matches!(*status.borrow(), SerialWorkerStatus::Connected { .. }))?;
    assert_eq!(frame(&mut peer)?, b"L05000\n");
    peer.write_all(b"#button:")?;
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(state.inputs.load(Ordering::Acquire), 0);
    peer.write_all(b"1\n")?;
    wait(|| state.inputs.load(Ordering::Acquire) == 1)?;
    state.value.store(0.75_f64.to_bits(), Ordering::Release);
    assert_eq!(frame(&mut peer)?, b"L07499\n");
    wait(
        || matches!(*status.borrow(), SerialWorkerStatus::Connected { updates, bytes, .. } if updates > 3 && bytes == 14),
    )?;
    worker.shutdown()?;
    assert_eq!(*status.borrow(), SerialWorkerStatus::Disconnected);
    assert_eq!(state.sync.load(Ordering::Acquire), 1);
    let worker = SerialWorker::start(settings, axes, TCode::new(4)?, state.clone())?;
    let status = worker.subscribe();
    wait(|| matches!(*status.borrow(), SerialWorkerStatus::Connected { .. }))?;
    assert_eq!(
        frame(&mut peer)?,
        b"L07499\n",
        "reconnect must not reuse the dirty cache"
    );
    worker.shutdown()?;
    assert_eq!(state.sync.load(Ordering::Acquire), 2);
    // Linux masters report EIO once every owned slave descriptor has closed.
    let mut byte = [0];
    let result = peer.read(&mut byte);
    assert!(matches!(result, Ok(0)) || result.is_err());
    Ok(())
}

#[test]
fn unplug_and_invalid_port_publish_failure_and_release_the_worker() -> Result<(), Box<dyn Error>> {
    let (peer, slave) = serialport::TTYPort::pair()?;
    let mut settings = SerialSettings::new(slave.name().ok_or("missing path")?.into());
    settings.dtr = None;
    settings.rts = None;
    drop(slave);
    let state = Arc::new(State::default());
    let worker = SerialWorker::start(
        settings.clone(),
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        state.clone(),
    )?;
    let status = worker.subscribe();
    wait(|| matches!(*status.borrow(), SerialWorkerStatus::Connected { .. }))?;
    drop(peer);
    let verify_failure = |worker: SerialWorker| -> io::Result<()> {
        let status = worker.subscribe();
        wait(|| matches!(*status.borrow(), SerialWorkerStatus::Failed(_)))?;
        let SerialWorkerStatus::Failed(published) = status.borrow().clone() else {
            return Err(io::Error::other("missing serial failure status"));
        };
        let joined = worker
            .shutdown()
            .err()
            .ok_or_else(|| io::Error::other("missing serial shutdown error"))?;
        assert_eq!(&*published, joined.to_string());
        Ok(())
    };
    verify_failure(worker)?;
    settings.path = "/nonexistent/rfp-serial-port".into();
    let worker = SerialWorker::start(settings, vec![(AxisId::STROKE, 0.5)], TCode::new(4)?, state)?;
    verify_failure(worker)?;
    Ok(())
}
