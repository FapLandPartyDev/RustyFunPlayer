//! Drive an actual VideoLAN peer. Set RFP_VLC to override the executable.

use std::{
    error::Error, fs::File, io::Write, net::TcpListener, path::Path, process::Stdio, time::Duration,
};

use rfp_adapters::sources::{
    media::{MediaEvent, MediaEvents},
    vlc::{VlcControl, VlcError, VlcSession},
};
use tokio::{
    process::Command,
    time::{Instant, sleep, timeout},
};

fn write_wave(path: &Path) -> std::io::Result<()> {
    const RATE: u32 = 8000;
    const LENGTH: u32 = RATE * 30;
    let mut file = File::create(path)?;
    file.write_all(b"RIFF")?;
    file.write_all(&(LENGTH + 36).to_le_bytes())?;
    file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0")?;
    file.write_all(&RATE.to_le_bytes())?;
    file.write_all(&RATE.to_le_bytes())?;
    file.write_all(b"\x01\0\x08\0data")?;
    file.write_all(&LENGTH.to_le_bytes())?;
    file.write_all(&vec![128; LENGTH as usize])
}

async fn observe(
    events: &mut MediaEvents,
    description: &str,
    condition: impl Fn(&MediaEvent) -> bool,
) -> Result<(), Box<dyn Error>> {
    let mut tail = std::collections::VecDeque::with_capacity(12);
    let result = timeout(Duration::from_secs(5), async {
        while let Some(event) = events.recv().await {
            if condition(&event) {
                return Ok(());
            }
            if tail.len() == 12 {
                tail.pop_front();
            }
            tail.push_back(event);
        }
        Err("VLC stream stopped before the expected event")
    })
    .await;
    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            return Err(format!("{description}: {error}; recent events {tail:?}").into());
        }
        Err(_) => {
            return Err(
                format!("timed out waiting for {description}; recent events {tail:?}").into(),
            );
        }
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires a native VLC installation with the HTTP Lua interface"]
async fn real_vlc_reports_current_media_and_accepts_ordered_controls() -> Result<(), Box<dyn Error>>
{
    let directory = tempfile::tempdir()?;
    let initial = directory.path().join("start & café.wav");
    let replacement = directory.path().join("next + clip.wav");
    write_wave(&initial)?;
    write_wave(&replacement)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    drop(listener);
    let endpoint = address.to_string();
    let password = "native-witness";
    let mut peer = Command::new(std::env::var_os("RFP_VLC").unwrap_or_else(|| "cvlc".into()))
        .args([
            "--intf=dummy",
            "--extraintf=http",
            "--http-host=127.0.0.1",
            "--aout=dummy",
            "--vout=dummy",
            "--start-paused",
        ])
        .arg(format!("--http-port={}", address.port()))
        .arg(format!("--http-password={password}"))
        .arg(&initial)
        .env("XDG_CONFIG_HOME", directory.path())
        .env("XDG_CACHE_HOME", directory.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;

    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        match VlcSession::connect(&endpoint, "wrong", true).await {
            Err(VlcError::Authentication) => break,
            Err(VlcError::Request(_) | VlcError::Timeout) if Instant::now() < deadline => {
                if let Some(status) = peer.try_wait()? {
                    return Err(format!("VLC exited with {status}").into());
                }
                sleep(Duration::from_millis(50)).await;
            }
            Err(error) => return Err(error.into()),
            Ok(_) => return Err("VLC admitted an invalid password".into()),
        }
    }
    let (session, mut events) = VlcSession::connect(&endpoint, password, false).await?;
    let client = session.client();
    let expected = initial.to_string_lossy();
    observe(
        &mut events,
        "initial path",
        |event| matches!(event, MediaEvent::Path(path) if path.as_ref() == expected),
    )
    .await?;
    observe(
        &mut events,
        "initial duration",
        |event| matches!(event, MediaEvent::Duration(time) if time.seconds() == 30.0),
    )
    .await?;
    client.queue(VlcControl::Play(true))?.wait().await?;
    observe(&mut events, "play", |event| {
        matches!(event, MediaEvent::Playing(true))
    })
    .await?;
    client.queue(VlcControl::Play(false))?.wait().await?;
    observe(&mut events, "pause", |event| {
        matches!(event, MediaEvent::Playing(false))
    })
    .await?;
    let seek = rfp_core::time::TimeSpan::from_seconds(12.875)?;
    client.queue(VlcControl::Seek(seek))?.wait().await?;
    observe(&mut events, "seek", |event| matches!(event, MediaEvent::Position { time, .. } if (time.seconds() - 12.0).abs() < 0.1)).await?;
    client.queue(VlcControl::Speed(1.25))?.wait().await?;
    observe(
        &mut events,
        "rate",
        |event| matches!(event, MediaEvent::Speed(speed) if *speed == 1.25),
    )
    .await?;
    let path = replacement.to_string_lossy().into_owned();
    client.queue(VlcControl::Path(path.clone()))?.wait().await?;
    observe(
        &mut events,
        "replacement path",
        |event| matches!(event, MediaEvent::Path(current) if current.as_ref() == path),
    )
    .await?;
    observe(
        &mut events,
        "replacement duration",
        |event| matches!(event, MediaEvent::Duration(time) if time.seconds() == 30.0),
    )
    .await?;
    client
        .queue(VlcControl::Path(String::new()))?
        .wait()
        .await?;
    observe(&mut events, "stopped media reset", |event| {
        *event == MediaEvent::Reset
    })
    .await?;
    session.shutdown().await?;
    assert_eq!(events.recv().await, Some(MediaEvent::Reset));
    assert_eq!(events.recv().await, None);
    assert!(matches!(
        client.queue(VlcControl::Play(true)),
        Err(VlcError::Disconnected)
    ));
    // A stopped player may publish no further events. Losing the consumer
    // still closes the session and its clones before explicit shutdown.
    let (idle, observer) = VlcSession::connect(&endpoint, password, false).await?;
    let idle_client = idle.client();
    drop(observer);
    timeout(Duration::from_secs(1), async {
        while idle_client.queue(VlcControl::Play(false)).is_ok() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    idle.shutdown().await?;
    peer.kill().await?;
    Ok(())
}
