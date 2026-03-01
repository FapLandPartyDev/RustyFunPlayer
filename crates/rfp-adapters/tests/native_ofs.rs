//! The published OFS Linux build must already have the native fixture open.
#![cfg(unix)]

use std::{
    env, fs, io,
    io::{BufRead, BufReader, Write},
    sync::Arc,
    time::{Duration, Instant},
};

use rfp_adapters::{
    outputs::serial::{
        FixedSerialState, SerialPacing, SerialSettings, SerialWorker, SerialWorkerState,
    },
    playback::{PlaybackClient, PlaybackDispatch, PlaybackOwner},
    sources::ofs::{OfsControl, OfsEvent, OfsPlayback, OfsSession, normalize_endpoint},
};
use rfp_core::{
    axis::AxisId,
    device,
    keyframes::Keyframe,
    math::Interpolation,
    number::culture::NumberSymbols,
    output::FixedOutputSettings,
    playback::{CadenceEvent, Engine, ScriptChange, providers::ProviderBank},
    script::Origin,
    tcode::{TCode, input::Gesture},
    time::TimeSpan,
};
use serialport::SerialPort;
use tokio::{sync::mpsc, time::timeout};

const DEADLINE: Duration = Duration::from_secs(15);

#[derive(Debug)]
struct Project {
    bridge: OfsPlayback,
    playback: PlaybackClient<io::Error>,
    events: mpsc::Receiver<OfsEvent>,
}

impl Project {
    async fn observe(
        &mut self,
        mut find: impl FnMut(&OfsEvent) -> bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        timeout(DEADLINE, async {
            while let Some(event) = self.events.recv().await {
                let matched = find(&event);
                if let Some(action) = self.bridge.action(event, true)? {
                    self.playback
                        .queue(action)
                        .map_err(io::Error::other)?
                        .wait()
                        .await
                        .map_err(io::Error::other)?;
                }
                if matched {
                    return Ok(());
                }
            }
            Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "OFS disconnected",
            ))
        })
        .await??;
        Ok(())
    }
}

#[derive(Debug)]
struct Dispatch;

impl PlaybackDispatch for Dispatch {
    type Error = io::Error;

    fn script_changed(&self, _: &mut Engine, _: ScriptChange) -> io::Result<()> {
        Ok(())
    }
    fn reload_scripts(&self, _: &mut Engine) -> io::Result<()> {
        Err(io::Error::other("OFS media must use the streamed script"))
    }
    fn duration_changed(&self, _: &mut Engine) -> io::Result<()> {
        Ok(())
    }
    fn play_pause(&self, _: &mut Engine, _: bool, _: Option<u64>) -> io::Result<()> {
        Ok(())
    }
    fn change_speed(&self, _: &mut Engine, _: f64, _: Option<u64>) -> Result<(), Self::Error> {
        Ok(())
    }

    fn effect(&self, _: &mut Engine, _: CadenceEvent, _: Option<u64>) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
struct Output {
    playback: PlaybackClient<io::Error>,
    symbols: Arc<NumberSymbols>,
}

impl FixedSerialState for Output {
    type Error = io::Error;

    fn value(&self, axis: AxisId) -> io::Result<f64> {
        self.playback
            .axis_value(axis)
            .ok_or_else(|| io::Error::other("unknown OFS output axis"))
    }
    fn range(&self, _: AxisId) -> (f64, f64) {
        (0.2, 0.8)
    }
    fn enabled(&self, _: AxisId) -> bool {
        true
    }
    fn publish(&self, _: Gesture<'_>) -> io::Result<()> {
        Ok(())
    }
    fn parse_input_integer(&self, text: &str) -> io::Result<i32> {
        text.parse().map_err(io::Error::other)
    }
    fn update_settings(&self) -> FixedOutputSettings {
        FixedOutputSettings {
            offload_elapsed_time: true,
            send_dirty_values_only: false,
            additional_elapsed_ms: 0.0,
        }
    }
    fn output_symbols(&self) -> Arc<NumberSymbols> {
        self.symbols.clone()
    }
}

impl SerialWorkerState for Output {
    fn synchronize(&self) -> io::Result<()> {
        Ok(())
    }
    fn pacing(&self) -> SerialPacing {
        SerialPacing::default()
    }
}

#[tokio::test]
#[ignore = "requires a running original OFS 3.2 peer with the native test fixture"]
async fn native_ofs_release_streams_project_commands_and_outputs_tcode()
-> Result<(), Box<dyn std::error::Error>> {
    let endpoint = normalize_endpoint(&env::var("RFP_OFS_ENDPOINT")?)?;
    let expected_video = env::var("RFP_OFS_VIDEO")?;
    let [_, device] = device::presets();
    let definitions = device.active_axes()?;
    let bridge = OfsPlayback::new(&endpoint, definitions.iter().map(|(id, axis)| (*id, *axis)));
    let axes = definitions
        .iter()
        .map(|(id, axis)| (*id, axis.default_value))
        .collect::<Vec<_>>();
    let mut engine = Engine::new(axes.iter().copied())?;
    engine.sync.duration = 0.0;
    for &(axis, _) in &axes {
        if let Some(axis) = engine.axis_mut(axis) {
            axis.settings.auto_home_enabled = false;
            axis.settings.selected_motion_provider = None;
            axis.settings.interpolation = Interpolation::Step;
        }
    }
    let providers = ProviderBank::new(axes.iter().map(|(axis, _)| (*axis, 0)))?;
    let owner = PlaybackOwner::start(engine, providers, Dispatch)?;
    let (session, events) = OfsSession::connect(&endpoint).await?;
    let client = session.client();
    let mut project = Project {
        bridge,
        events,
        playback: owner.client(),
    };

    let mut media = false;
    let mut duration = false;
    let mut script = false;
    project
        .observe(|event| {
            match event {
                OfsEvent::Path(path) => media |= path == &expected_video,
                OfsEvent::Duration(time) => duration |= (time.seconds() - 30.0).abs() < 0.1,
                OfsEvent::Script { name, .. } => script |= name == "fixture.funscript",
                _ => {}
            }
            media && duration && script
        })
        .await?;
    let snapshot = project.playback.snapshot();
    let assigned = snapshot
        .axis(AxisId::STROKE)
        .and_then(|axis| axis.script.as_ref())
        .ok_or("OFS script was not assigned to L0")?;
    assert_eq!(
        assigned.origin,
        Origin::new(Some("fixture.funscript"), Some(&endpoint))
    );
    let frames = assigned
        .keyframes
        .as_deref()
        .ok_or("OFS script has no keyframes")?;
    assert_eq!(
        &**frames,
        &[
            Keyframe::new(0.0, 0.2),
            Keyframe::new(15.0, 0.8),
            Keyframe::new(29.0, 0.8),
        ]
    );

    client.queue(OfsControl::Play(true))?.wait().await?;
    project
        .observe(|event| matches!(event, OfsEvent::Playing(true)))
        .await?;
    client
        .queue(OfsControl::Seek(TimeSpan::from_seconds(10.0)?))?
        .wait()
        .await?;
    project
        .observe(|event| match event {
            OfsEvent::Position(time) => (10.0..10.5).contains(&time.seconds()),
            _ => false,
        })
        .await?;
    client.queue(OfsControl::Speed(0.5))?.wait().await?;
    project
        .observe(|event| matches!(event, OfsEvent::Speed(0.5)))
        .await?;
    client.queue(OfsControl::Play(false))?.wait().await?;
    project
        .observe(|event| matches!(event, OfsEvent::Playing(false)))
        .await?;

    timeout(DEADLINE, async {
        while project.playback.axis_value(AxisId::STROKE) != Some(0.2) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await?;
    let playback = project.playback.clone();
    let mut wire = tokio::task::spawn_blocking(move || {
        let mut wire = WireCapture::start(playback, axes)?;
        wire.expect(3200, None)?;
        Ok::<_, io::Error>(wire)
    })
    .await??;
    client
        .queue(OfsControl::Seek(TimeSpan::from_seconds(20.0)?))?
        .wait()
        .await?;
    project
        .observe(|event| match event {
            OfsEvent::Position(time) => (20.0..20.5).contains(&time.seconds()),
            _ => false,
        })
        .await?;
    tokio::task::spawn_blocking(move || {
        wire.expect(6799, Some(3200))?;
        wire.worker.shutdown().map_err(io::Error::other)
    })
    .await??;
    session.shutdown().await?;
    assert!(client.queue(OfsControl::Play(true)).is_err());
    owner.shutdown()?;
    Ok(())
}

struct WireCapture {
    peer: BufReader<serialport::TTYPort>,
    worker: SerialWorker,
    capture: Option<fs::File>,
    started: Instant,
}

impl WireCapture {
    fn start(playback: PlaybackClient<io::Error>, axes: Vec<(AxisId, f64)>) -> io::Result<Self> {
        let (mut peer, slave) = serialport::TTYPort::pair()?;
        peer.set_timeout(Duration::from_secs(1))?;
        let mut settings = SerialSettings::new(
            slave
                .name()
                .ok_or_else(|| io::Error::other("missing PTY"))?
                .into(),
        );
        settings.dtr = None;
        settings.rts = None;
        drop(slave);
        let output = Arc::new(Output {
            playback,
            symbols: Arc::new(NumberSymbols::default()),
        });
        let worker = SerialWorker::start(
            settings,
            axes,
            TCode::new(4).map_err(io::Error::other)?,
            output,
        )
        .map_err(io::Error::other)?;
        let status = worker.subscribe();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !matches!(
            *status.borrow(),
            rfp_adapters::outputs::serial::SerialWorkerStatus::Connected { .. }
        ) {
            if Instant::now() >= deadline {
                return Err(io::Error::other("serial did not connect"));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let capture = env::var_os("RFP_CAPTURE_DIR")
            .map(|directory| {
                fs::File::create(std::path::PathBuf::from(directory).join("ofs-serial-wire.jsonl"))
            })
            .transpose()?;
        Ok(Self {
            peer: BufReader::new(peer),
            worker,
            capture,
            started: Instant::now(),
        })
    }

    fn expect(&mut self, code: u16, previous: Option<u16>) -> io::Result<()> {
        let frame_for = |code| format!("L0{code:04} L15000 L25000 R05000 R15000 R25000\n");
        let expected = frame_for(code);
        let previous = previous.map(frame_for);
        let mut reached = 0;
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut frame = String::new();
        while reached < 12 {
            if Instant::now() >= deadline {
                return Err(io::Error::other("OFS wire did not reach the new target"));
            }
            frame.clear();
            self.peer.read_line(&mut frame)?;
            if reached != 0 || previous.as_ref() != Some(&frame) {
                assert_eq!(frame, expected);
                reached += 1;
            }
            if let Some(capture) = &mut self.capture {
                let packet = serde_json::json!({
                    "time": self.started.elapsed().as_secs_f64(),
                    "data": frame
                });
                writeln!(capture, "{packet}")?;
            }
        }
        println!(
            "Observed 12 exact six-axis TCode frames: {}",
            expected.trim_end()
        );
        Ok(())
    }
}
