//! This test starts a real native mpv process; absence of mpv is an error when explicitly run.

#![cfg(unix)]

use std::{error::Error, fs::File, io::Write, path::Path, process::Stdio, time::Duration};

use rfp_adapters::sources::{
    media::{MediaEvent, MediaEvents, PlaybackState},
    mpv::{MpvError, MpvSession},
};
use rfp_core::{text::ClrString, time::TimeSpan};
use serde_json::json;
use tokio::{
    process::Command,
    sync::watch,
    time::{Instant, sleep, timeout},
};

fn wave(path: &Path) -> std::io::Result<()> {
    const RATE: u32 = 8_000;
    const BYTES: u32 = RATE * 8 * 2;
    let mut file = File::create(path)?;
    file.write_all(b"RIFF")?;
    file.write_all(&(BYTES + 36).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16_u32.to_le_bytes())?;
    for value in [1_u16, 1] {
        file.write_all(&value.to_le_bytes())?;
    }
    file.write_all(&RATE.to_le_bytes())?;
    file.write_all(&(RATE * 2).to_le_bytes())?;
    for value in [2_u16, 16] {
        file.write_all(&value.to_le_bytes())?;
    }
    file.write_all(b"data")?;
    file.write_all(&BYTES.to_le_bytes())?;
    file.write_all(&vec![0; BYTES as usize])
}

fn spawn_mpv(endpoint: &Path) -> std::io::Result<tokio::process::Child> {
    let executable = std::env::var_os("RFP_MPV").unwrap_or_else(|| "mpv".into());
    let mut command = Command::new(executable);
    command
        .args([
            "--idle=yes",
            "--no-config",
            "--ao=null",
            "--vo=null",
            "--no-terminal",
            "--pause",
            "--keep-open=yes",
        ])
        .arg(format!("--input-ipc-server={}", endpoint.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    command.spawn()
}

async fn wait_state(
    updates: &mut watch::Receiver<PlaybackState>,
    condition: impl Fn(&PlaybackState) -> bool,
) -> Result<(), Box<dyn Error>> {
    timeout(Duration::from_secs(5), async {
        loop {
            if condition(&updates.borrow_and_update()) {
                return Ok::<_, watch::error::RecvError>(());
            }
            updates.changed().await?;
        }
    })
    .await??;
    Ok(())
}

#[tokio::test]
#[ignore = "starts native mpv; CI runs this explicitly after installing mpv"]
async fn native_source_launches_without_media_and_player_survives_disconnect()
-> Result<(), Box<dyn Error>> {
    use rfp_adapters::sources::mpv::source::MpvSource;

    struct PlayerCleanup<'a>(&'a Path);
    impl Drop for PlayerCleanup<'_> {
        fn drop(&mut self) {
            if let Ok(mut socket) = std::os::unix::net::UnixStream::connect(self.0) {
                let _ = socket.set_write_timeout(Some(Duration::from_secs(1)));
                let _ = socket.write_all(b"{\"command\":[\"quit\"]}\n");
            }
        }
    }

    let temporary = tempfile::tempdir()?;
    let endpoint = temporary.path().join("source with spaces.sock");
    // The independent cleanup socket also runs during assertion unwinding.
    let _cleanup = PlayerCleanup(&endpoint);
    let mut source = MpvSource::default();
    source.executable = std::env::var_os("RFP_MPV").map(Into::into);
    let mut arguments: Vec<u16> = "--no-config --no-terminal --ao=null --vo=null --keep-open --pause --title=\"before\0after\" --force-media-title=\"x".encode_utf16().collect();
    arguments.push(0xd800);
    arguments.extend("y\"".encode_utf16());
    source.arguments = ClrString::from_utf16(arguments);
    async {
        let (session, mut events) = source.connect(&endpoint, Default::default()).await?;
        let consumer = tokio::spawn(async move { while events.recv().await.is_some() {} });
        let client = session.client();
        let pid = client.get("pid").await?;
        assert!(pid.as_u64().is_some_and(|pid| pid > 0));
        assert_eq!(client.get("pause").await?, json!(true));
        assert_eq!(client.get("idle-active").await?, json!(true));
        assert_eq!(client.get("options/title").await?, json!("before"));
        assert_eq!(
            client.get("options/force-media-title").await?,
            json!("x\u{fffd}y")
        );
        assert!(
            source
                .executable
                .as_ref()
                .is_some_and(|path| path.is_absolute())
        );
        session.shutdown().await?;
        consumer.await?;

        // Reconnection is independent evidence that dropping the source session
        // did not terminate the launched player. Auto-start is disabled here.
        source.set_auto_start(false);
        let (session, mut events) = source.connect(&endpoint, Default::default()).await?;
        let consumer = tokio::spawn(async move { while events.recv().await.is_some() {} });
        assert_eq!(session.client().get("pid").await?, pid);
        session.shutdown().await?;
        consumer.await?;
        Ok::<_, Box<dyn Error>>(())
    }
    .await
}

fn assert_reset(state: &PlaybackState, previous_sequence: u64) {
    assert!(!state.connected);
    assert!(state.path.is_none());
    assert!(state.position.is_none());
    assert!(state.duration.is_none());
    assert!(state.paused);
    assert_eq!(state.speed, 1.0);
    assert_eq!(state.reset_sequence, previous_sequence + 1);
}

#[tokio::test]
#[ignore = "starts native mpv; CI runs this explicitly after installing mpv"]
async fn native_mpv_preserves_legacy_path_failures_and_utf16_disposal_side_effect()
-> Result<(), Box<dyn Error>> {
    use rfp_adapters::sources::mpv::wire::WireError;
    let temporary = tempfile::tempdir()?;
    let endpoint = temporary.path().join("wire.sock");
    let mut child = spawn_mpv(&endpoint)?;
    let observer = MpvSession::connect(&endpoint).await?;
    let client = observer.client();
    let mut state = client.subscribe();
    for name in ["quoted\"native.wav", "line\nnative.wav"] {
        let media = temporary.path().join(name);
        wave(&media)?;
        let filename = media.to_str().ok_or("fixture path is not UTF-8")?;
        client.load(filename).await?;
        assert!(matches!(
            client.get("path").await,
            Err(MpvError::Rejected(_))
        ));
        // Independent structured IPC proves the same real file is playable;
        // compatibility controls must retain the original malformed raw text.
        client
            .command(vec![json!("loadfile"), json!(filename)])
            .await?;
        wait_state(&mut state, |value| {
            value.path.as_deref() == Some(filename) && value.duration == Some(8.0)
        })
        .await
        .map_err(|error| {
            let observed = state.borrow();
            format!(
                "structured loading of {filename:?}: {error}; observed {:?} at duration {:?}",
                observed.path, observed.duration
            )
        })?;
        client.command(vec![json!("stop")]).await?;
        wait_state(&mut state, |value| {
            value.path.is_none() && value.duration.is_none()
        })
        .await?;
    }
    // Preserve the writer's exact UTF-16 boundary while using an absolute
    // path that works with a sandboxed peer's process-directory reporting.
    const PREFIX_UNITS: usize = 996;
    let base = temporary
        .path()
        .to_str()
        .ok_or("fixture directory is not UTF-8")?;
    let prefix = format!("{base}/");
    let remaining = PREFIX_UNITS
        .checked_sub(prefix.encode_utf16().count())
        .ok_or("fixture directory is too long")?;
    let prefix = format!(
        "{}{}{}",
        prefix,
        "A/".repeat(remaining / 2),
        if remaining % 2 == 1 { "A" } else { "" }
    );
    let recovered = format!("{prefix}.x");
    let media = Path::new(&recovered);
    std::fs::create_dir_all(media.parent().ok_or("missing fixture parent")?)?;
    wave(media)?;
    let mut path: Vec<u16> = prefix.encode_utf16().collect();
    path.push(0xd800);
    path.extend(".x".encode_utf16());
    let failed = MpvSession::connect(&endpoint).await?;
    assert!(matches!(
        failed
            .client()
            .load_text(Some(ClrString::from_utf16(path)))
            .await,
        Err(MpvError::Wire(WireError::InvalidUtf16))
    ));
    assert!(matches!(
        failed.shutdown().await,
        Err(MpvError::Wire(WireError::InvalidUtf16))
    ));
    // The original writer clears its pending high surrogate on fallback. Its
    // disposal flush completes this particular command and mpv loads the file.
    wait_state(&mut state, |value| {
        value.path.as_deref() == Some(recovered.as_str()) && value.duration == Some(8.0)
    })
    .await
    .map_err(|error| {
        format!(
            "disposal recovery load: {error}; last {:?}",
            state.borrow().path
        )
    })?;
    observer.shutdown().await?;
    child.kill().await?;
    child.wait().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "starts native mpv; CI runs this explicitly after installing mpv"]
async fn native_mpv_load_pause_seek_rate_disconnect_and_reconnect() -> Result<(), Box<dyn Error>> {
    let temporary = tempfile::tempdir()?;
    let endpoint = temporary.path().join("mpv.sock");
    // Quote/LF failure parity has its own native regression below. Ordinary
    // playback must not rely on correcting the original raw JSON formatter.
    let media = temporary.path().join("native α.wav");
    wave(&media)?;
    let mut child = spawn_mpv(&endpoint)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let session = loop {
        match MpvSession::connect(&endpoint).await {
            Ok(session) => break session,
            Err(MpvError::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) && Instant::now() < deadline =>
            {
                sleep(Duration::from_millis(20)).await;
            }
            Err(error) => return Err(error.into()),
        }
    };
    let client = session.client();
    let mut state = client.subscribe();
    let path = media.to_str().ok_or("fixture path is not UTF-8")?;
    client.load(path).await?;
    wait_state(&mut state, |s| {
        s.path.as_deref() == Some(path) && s.duration.is_some()
    })
    .await?;
    assert_eq!(state.borrow().duration, Some(8.0));
    client.queue_pause(true)?.wait().await?;
    client.seek(1.25).await?;
    wait_state(&mut state, |s| s.position == Some(1.25)).await?;
    client.queue_speed(1.5)?.wait().await?;
    wait_state(&mut state, |s| s.speed == 1.5).await?;
    client.queue_pause(false)?.wait().await?;
    wait_state(&mut state, |s| {
        !s.paused && s.position.is_some_and(|p| p > 1.3)
    })
    .await?;
    client.queue_pause(true)?.wait().await?;
    wait_state(&mut state, |s| s.paused).await?;
    assert!(matches!(
        client.get("rfp-nonexistent-property").await,
        Err(MpvError::Rejected(_))
    ));

    let previous_reset = state.borrow().reset_sequence;
    session.shutdown().await?;
    wait_state(&mut state, |s| !s.connected).await?;
    assert_reset(&state.borrow(), previous_reset);
    assert!(matches!(
        client.get("pause").await,
        Err(MpvError::Disconnected)
    ));
    let session = MpvSession::connect(&endpoint).await?;
    let client = session.client();
    assert_eq!(client.get("pause").await?, json!(true));
    assert_eq!(client.get("speed").await?, json!(1.5));
    let mut state = client.subscribe();
    let previous_reset = state.borrow().reset_sequence;
    child.kill().await?;
    wait_state(&mut state, |s| !s.connected).await?;
    assert_reset(&state.borrow(), previous_reset);
    assert!(matches!(
        session.shutdown().await,
        Err(MpvError::Disconnected)
    ));
    Ok(())
}

async fn wait_event(
    events: &mut MediaEvents,
    condition: impl Fn(&MediaEvent) -> bool,
) -> Result<MediaEvent, Box<dyn Error>> {
    timeout(Duration::from_secs(5), async {
        loop {
            let event = events.recv().await.ok_or("mpv event stream ended early")?;
            eprintln!("Native mpv event: {event:?}");
            if condition(&event) {
                return Ok::<_, Box<dyn Error>>(event);
            }
        }
    })
    .await?
}

#[tokio::test]
#[ignore = "starts native mpv; CI runs this explicitly after installing mpv"]
async fn native_mpv_restores_unchanged_controls_after_stopping_and_loading_next_media()
-> Result<(), Box<dyn Error>> {
    let temporary = tempfile::tempdir()?;
    let endpoint = temporary.path().join("reload.sock");
    let first = temporary.path().join("first.wav");
    let second = temporary.path().join("next.wav");
    wave(&first)?;
    wave(&second)?;
    let mut child = spawn_mpv(&endpoint)?;
    let (session, mut events) = MpvSession::connect_ordered(&endpoint).await?;
    let consumer = tokio::spawn(async move { while events.recv().await.is_some() {} });
    let client = session.client();
    let mut state = client.subscribe();
    let first = first.to_str().ok_or("first fixture path is not UTF-8")?;
    let second = second.to_str().ok_or("second fixture path is not UTF-8")?;

    client.load(first).await?;
    client.queue_speed(1.25)?.wait().await?;
    client.queue_pause(false)?.wait().await?;
    wait_state(&mut state, |s| {
        s.path.as_deref() == Some(first) && !s.paused && s.speed == 1.25
    })
    .await?;
    client.command(vec![json!("stop")]).await?;
    wait_state(&mut state, |s| s.path.is_none() && s.position.is_none()).await?;
    assert!(state.borrow().paused, "an idle source must stop playback");
    assert_eq!(state.borrow().speed, 1.0);
    assert_eq!(client.get("pause").await?, json!(false));
    assert_eq!(client.get("speed").await?, json!(1.25));

    client.load(second).await?;
    wait_state(&mut state, |s| {
        s.path.as_deref() == Some(second) && s.position.is_some_and(|position| position > 0.1)
    })
    .await?;
    assert_eq!(client.get("pause").await?, json!(false));
    assert_eq!(client.get("speed").await?, json!(1.25));
    assert!(
        !state.borrow().paused,
        "reloaded media is playing in actual mpv"
    );
    assert_eq!(state.borrow().speed, 1.25);
    session.shutdown().await?;
    consumer.await?;
    child.kill().await?;
    child.wait().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "starts native mpv; CI runs this explicitly after installing mpv"]
async fn native_mpv_ordered_initial_events_controls_seek_and_terminal_reset()
-> Result<(), Box<dyn Error>> {
    let temporary = tempfile::tempdir()?;
    let endpoint = temporary.path().join("ordered.sock");
    let media = temporary.path().join("ordered α.wav");
    wave(&media)?;
    let mut child = spawn_mpv(&endpoint)?;
    let (session, mut events) = MpvSession::connect_ordered(&endpoint).await?;
    let client = session.client();
    // Initial values must survive even when the peer emits them before attachment.
    let mut initial_pause = false;
    let mut initial_speed = false;
    timeout(Duration::from_secs(5), async {
        while !(initial_pause && initial_speed) {
            let event = events.recv().await.ok_or("initial event stream ended")?;
            eprintln!("Initial native mpv event: {event:?}");
            match event {
                MediaEvent::Playing(false) => initial_pause = true,
                MediaEvent::Speed(1.0) => initial_speed = true,
                _ => {}
            }
        }
        Ok::<_, Box<dyn Error>>(())
    })
    .await??;
    let path = media.to_str().ok_or("fixture path is not UTF-8")?;
    client.load(path).await?;
    let mut loaded_path = false;
    let mut loaded_duration = false;
    timeout(Duration::from_secs(5), async {
        while !(loaded_path && loaded_duration) {
            match events.recv().await.ok_or("media event stream ended")? {
                MediaEvent::Path(value) if value.as_ref() == path => loaded_path = true,
                MediaEvent::Duration(value) if value == TimeSpan::from_ticks(80_000_000) => {
                    loaded_duration = true
                }
                _ => {}
            }
        }
        Ok::<_, Box<dyn Error>>(())
    })
    .await??;
    client.queue_seek(1.25)?.wait().await?;
    wait_event(&mut events, |event| matches!(event, MediaEvent::Position { time, force_seek: true } if *time == TimeSpan::from_ticks(12_500_000))).await?;
    client.queue_speed(1.5)?.wait().await?;
    wait_event(&mut events, |event| matches!(event, MediaEvent::Speed(1.5))).await?;
    client.queue_pause(false)?.wait().await?;
    wait_event(&mut events, |event| {
        matches!(event, MediaEvent::Playing(true))
    })
    .await?;
    client.queue_pause(true)?.wait().await?;
    wait_event(&mut events, |event| {
        matches!(event, MediaEvent::Playing(false))
    })
    .await?;
    client.command(vec![json!("stop")]).await?;
    wait_event(&mut events, |event| *event == MediaEvent::Reset).await?;
    assert!(
        client.subscribe().borrow().path.is_none(),
        "stop retained the previous media"
    );
    client.load(path).await?;
    wait_event(
        &mut events,
        |event| matches!(event, MediaEvent::Path(value) if value.as_ref() == path),
    )
    .await?;
    child.kill().await?;
    let mut last = None;
    timeout(Duration::from_secs(5), async {
        while let Some(event) = events.recv().await {
            last = Some(event);
        }
    })
    .await?;
    assert_eq!(last, Some(MediaEvent::Reset));
    assert!(matches!(
        session.shutdown().await,
        Err(MpvError::Disconnected)
    ));
    Ok(())
}
