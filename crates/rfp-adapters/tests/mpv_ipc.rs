#![cfg(any(unix, windows))]

use std::{
    error::Error,
    path::{Path, PathBuf},
    time::Duration,
};

use rfp_adapters::sources::{
    media::MediaEvent,
    mpv::{MpvError, MpvSession},
};
use rfp_core::{number::culture::NumberSymbols, text::ClrString, time::TimeSpan};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    sync::oneshot,
    time::timeout,
};

#[cfg(windows)]
use tokio::net::windows::named_pipe::{NamedPipeServer as PeerStream, ServerOptions};
#[cfg(unix)]
use tokio::net::{UnixListener as PeerListener, UnixStream as PeerStream};
#[cfg(windows)]
type PeerListener = PeerStream;

#[cfg(unix)]
fn endpoint(directory: &Path) -> PathBuf {
    directory.join("mpv.sock")
}
#[cfg(windows)]
fn endpoint(directory: &Path) -> PathBuf {
    PathBuf::from(format!(
        r"\\.\pipe\rfp-test-{}-{}",
        std::process::id(),
        directory.file_name().unwrap_or_default().to_string_lossy()
    ))
}
#[cfg(unix)]
fn bind(path: &Path) -> std::io::Result<PeerListener> {
    PeerListener::bind(path)
}
#[cfg(windows)]
fn bind(path: &Path) -> std::io::Result<PeerListener> {
    ServerOptions::new().first_pipe_instance(true).create(path)
}
#[cfg(unix)]
async fn accept(listener: PeerListener) -> std::io::Result<PeerStream> {
    Ok(listener.accept().await?.0)
}

async fn event(reader: &mut BufReader<PeerStream>, value: Value) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(&value)?;
    bytes.push(b'\n');
    reader.get_mut().write_all(&bytes).await
}
#[cfg(windows)]
async fn accept(listener: PeerListener) -> std::io::Result<PeerStream> {
    listener.connect().await?;
    Ok(listener)
}

async fn request(
    reader: &mut BufReader<PeerStream>,
) -> Result<Value, Box<dyn Error + Send + Sync>> {
    let mut line = String::new();
    let count = reader.read_line(&mut line).await?;
    if count == 0 {
        return Err("IPC peer closed before a request".into());
    }
    Ok(serde_json::from_str(&line)?)
}

async fn reply(
    reader: &mut BufReader<PeerStream>,
    request: &Value,
    value: Value,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let mut data = serde_json::to_vec(
        &json!({ "request_id": request["request_id"], "error": "success", "data": value }),
    )?;
    data.push(b'\n');
    reader.get_mut().write_all(&data).await?;
    Ok(())
}

async fn observe(reader: &mut BufReader<PeerStream>) -> Result<(), Box<dyn Error + Send + Sync>> {
    for (id, property) in ["pause", "duration", "time-pos", "path", "speed"]
        .into_iter()
        .enumerate()
    {
        let request = request(reader).await?;
        assert_eq!(request["command"][0], "observe_property_string");
        assert_eq!(request["command"][1], id + 1);
        assert_eq!(request["command"][2], property);
        reply(reader, &request, Value::Null).await?;
    }
    Ok(())
}

#[tokio::test]
async fn connection_waits_for_a_starting_native_peer() -> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let peer_path = path.clone();
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(75)).await;
        let listener = bind(&peer_path)?;
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn synchronous_enqueue_preserves_event_order_and_bounds_memory()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let stream = accept(listener).await?;
        let mut reader = BufReader::new(stream);
        observe(&mut reader).await?;
        for index in 0..32 {
            let received = request(&mut reader).await?;
            assert_eq!(received["command"], json!(["fixture", index]));
            reply(&mut reader, &received, json!(index)).await?;
        }
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    let client = session.client();
    // No await between these UI-like submissions. The single-thread test runtime
    // cannot drain the queue until every event has taken its ordered slot.
    let replies = (0..32)
        .map(|index| client.try_command(vec![json!("fixture"), json!(index)]))
        .collect::<Result<Vec<_>, _>>()?;
    assert!(matches!(
        client.try_command(vec![json!("overflow")]),
        Err(MpvError::Busy)
    ));
    for (index, reply) in replies.into_iter().enumerate() {
        assert_eq!(reply.wait().await?, json!(index));
    }
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn legacy_bursts_preserve_fifo_without_consuming_query_capacity()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        for index in 0..512 {
            let control = request(&mut reader).await?;
            assert_eq!(
                control["command"],
                json!(["set_property", "speed", format!("{index}.0000")])
            );
            assert!(control.get("request_id").is_none());
            if index % 16 == 15 {
                let query = request(&mut reader).await?;
                assert_eq!(query["command"], json!(["marker", index]));
                reply(&mut reader, &query, json!(index)).await?;
            }
        }
        let last = request(&mut reader).await?;
        assert_eq!(last["command"], json!(["set_property", "pause", "yes"]));
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    let client = session.client();
    let mut replies = Vec::new();
    // Submit the entire burst before the single-thread runtime can drain it.
    for index in 0..512 {
        replies.push((client.queue_speed(f64::from(index))?, Value::Null));
        if index % 16 == 15 {
            replies.push((
                client.try_command(vec![json!("marker"), json!(index)])?,
                json!(index),
            ));
        }
    }
    assert!(matches!(
        client.try_command(vec![json!("overflow")]),
        Err(MpvError::Busy)
    ));
    replies.push((client.queue_pause(true)?, Value::Null));
    for (reply, expected) in replies {
        assert_eq!(reply.wait().await?, expected);
    }
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn accepted_legacy_controls_survive_a_write_blocked_beyond_query_timeout()
-> Result<(), Box<dyn Error + Send + Sync>> {
    blocked_write_retains_controls(false).await
}

#[tokio::test]
async fn a_timed_out_partial_query_cannot_discard_later_legacy_controls()
-> Result<(), Box<dyn Error + Send + Sync>> {
    blocked_write_retains_controls(true).await
}

async fn blocked_write_retains_controls(query: bool) -> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (writing, started) = oneshot::channel();
    let (resume, resumed) = oneshot::channel();
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        assert!(!reader.fill_buf().await?.is_empty());
        writing.send(()).map_err(|_| "test stopped before write")?;
        event(
            &mut reader,
            json!({"event":"property-change","name":"speed","data":"1.25"}),
        )
        .await?;
        resumed.await?;
        let control = request(&mut reader).await?;
        assert_eq!(
            control["command"][0],
            if query { "fixture" } else { "loadfile" }
        );
        assert_eq!(
            control["command"][1].as_str().map(str::len),
            Some(1024 * 1024)
        );
        let pause = request(&mut reader).await?;
        assert_eq!(pause["command"], json!(["set_property", "pause", "yes"]));
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let (session, mut events) = MpvSession::connect_ordered(&path).await?;
    let client = session.client();
    let loader = client.clone();
    let first = tokio::spawn(async move {
        let text = "x".repeat(1024 * 1024);
        if query {
            loader
                .command(vec![json!("fixture"), json!(text)])
                .await
                .map(|_| ())
        } else {
            loader.load(&text).await
        }
    });
    started.await?;
    assert_eq!(
        timeout(Duration::from_secs(2), events.recv()).await?,
        Some(MediaEvent::Speed(1.25)),
    );
    let reply = client.queue_pause(true)?;
    let mut completion = Box::pin(reply.wait());
    assert!(
        timeout(Duration::from_millis(3200), completion.as_mut())
            .await
            .is_err()
    );
    assert_eq!(first.is_finished(), query);
    resume.send(()).map_err(|_| "peer closed before resume")?;
    timeout(Duration::from_secs(2), completion).await??;
    let result = first.await?;
    if query {
        assert!(matches!(result, Err(MpvError::Timeout)));
    } else {
        result?;
    }
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn partial_events_and_out_of_order_replies_preserve_request_identity()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let stream = accept(listener).await?;
        let mut reader = BufReader::new(stream);
        observe(&mut reader).await?;
        let first = request(&mut reader).await?;
        let second = request(&mut reader).await?;
        let mut event = serde_json::to_vec(
            &json!({ "event": "property-change", "name": "path", "data": "α quoted \" path.wav" }),
        )?;
        event.push(b'\n');
        for chunk in event.chunks(3) {
            reader.get_mut().write_all(chunk).await?;
            tokio::task::yield_now().await;
        }
        reply(&mut reader, &second, second["command"][1].clone()).await?;
        reply(&mut reader, &first, first["command"][1].clone()).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    let client = session.client();
    let (speed, pause) = tokio::join!(client.get("speed"), client.get("pause"));
    assert_eq!(speed?, json!("speed"));
    assert_eq!(pause?, json!("pause"));
    assert_eq!(
        client.subscribe().borrow().path.as_deref(),
        Some("α quoted \" path.wav")
    );
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn expired_request_does_not_poison_the_live_connection()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let stream = accept(listener).await?;
        let mut reader = BufReader::new(stream);
        observe(&mut reader).await?;
        let unanswered = request(&mut reader).await?;
        assert_eq!(unanswered["command"][1], "duration");
        let next = request(&mut reader).await?;
        reply(&mut reader, &next, json!(true)).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    let client = session.client();
    assert!(matches!(
        client.get("duration").await,
        Err(MpvError::Timeout)
    ));
    assert_eq!(client.get("pause").await?, json!(true));
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn large_original_lines_and_final_unterminated_lines_are_delivered()
-> Result<(), Box<dyn Error + Send + Sync>> {
    for newline in [true, false] {
        let directory = tempfile::tempdir()?;
        let path = endpoint(directory.path());
        let listener = bind(&path)?;
        let (written, writing) = oneshot::channel();
        let peer = tokio::spawn(async move {
            let mut reader = BufReader::new(accept(listener).await?);
            observe(&mut reader).await?;
            let mut frame = serde_json::to_vec(&json!({
                "event": "property-change", "name": "path", "data": "large.mp4"
            }))?;
            frame.resize(frame.len() + 2 * 1024 * 1024, b' ');
            if newline {
                frame.push(b'\n');
            }
            reader.get_mut().write_all(&frame).await?;
            written.send(()).map_err(|_| "test stopped before write")?;
            let control = request(&mut reader).await?;
            assert_eq!(control["command"][0], "set_property");
            assert_eq!(control["command"][1], "speed");
            Ok::<_, Box<dyn Error + Send + Sync>>(())
        });
        let (session, mut events) = MpvSession::connect_ordered(&path).await?;
        writing.await?;
        session.client().queue_speed(1.25)?.wait().await?;
        assert_eq!(
            timeout(Duration::from_secs(2), events.recv()).await?,
            Some(MediaEvent::Path("large.mp4".into()))
        );
        assert_eq!(events.recv().await, Some(MediaEvent::Reset));
        assert_eq!(events.recv().await, None);
        assert!(matches!(
            session.shutdown().await,
            Err(MpvError::Disconnected)
        ));
        peer.await??;
    }
    Ok(())
}

#[tokio::test]
async fn string_properties_preserve_seek_markers_and_ignore_invalid_updates()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        let barrier = request(&mut reader).await?;
        // Real mpv uses string-valued events for observe_property_string. A seek
        // survives ignored properties until its first valid position update.
        reader.get_mut().write_all(concat!(
            "not JSON\n",
            "{\"event\":\"PROPERTY-CHANGE\",\"name\":\"path\",\"data\":\"native α.wav\"}\n",
            "{\"event\":\"property-change\",\"name\":\"pause\",\"data\":\"yes\"}\n",
            "{\"event\":\"property-change\",\"name\":\"duration\",\"data\":\"30\"}\n",
            "{\"event\":\"SeEk\"}\n",
            "{\"event\":\"property-change\",\"name\":\"time-pos\",\"data\":\"-1\"}\n",
            "{\"event\":\"property-change\",\"name\":\"time-pos\",\"data\":\"1.23456789\"}\n",
            "{\"event\":\"property-change\",\"name\":\"speed\",\"data\":\"1.5\"}\n",
            "{\"event\":\"property-change\",\"name\":\"speed\",\"data\":\"0\"}\n",
        ).as_bytes()).await?;
        reply(&mut reader, &barrier, Value::Null).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    let client = session.client();
    client.get("fixture-barrier").await?;
    let state = client.subscribe().borrow().clone();
    assert!(state.connected);
    assert_eq!(state.path.as_deref(), Some("native α.wav"));
    assert!(state.paused);
    assert_eq!(state.duration, Some(30.0));
    assert_eq!(
        state.position.map(f64::to_bits),
        Some(0x3ff3_c0ca_2a5b_1d5d)
    );
    assert_eq!(state.speed, 1.5);
    assert_eq!(state.seek_sequence, 1);
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn non_utf8_media_paths_still_announce_the_media() -> Result<(), Box<dyn Error + Send + Sync>>
{
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        // mpv copies a Latin-1 file name into its JSON string unchanged.
        reader
            .get_mut()
            .write_all(
                b"{\"event\":\"property-change\",\"name\":\"path\",\"data\":\"caf\xe9.mp4\"}\n",
            )
            .await?;
        event(
            &mut reader,
            json!({"event":"property-change","name":"duration","data":"30"}),
        )
        .await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let (session, mut events) = MpvSession::connect_ordered(&path).await?;
    for expected in [
        MediaEvent::Path("caf\u{fffd}.mp4".into()),
        MediaEvent::Duration(TimeSpan::from_ticks(300_000_000)),
    ] {
        assert_eq!(
            timeout(Duration::from_secs(2), events.recv()).await?,
            Some(expected)
        );
    }
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn disconnect_clears_media_and_notifies_a_reset() -> Result<(), Box<dyn Error + Send + Sync>>
{
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        let barrier = request(&mut reader).await?;
        for (name, data) in [
            ("path", "file.mp4"),
            ("duration", "30"),
            ("time-pos", "7"),
            ("pause", "no"),
            ("speed", "2"),
        ] {
            let mut message =
                serde_json::to_vec(&json!({"event":"property-change", "name":name, "data":data}))?;
            message.push(b'\n');
            reader.get_mut().write_all(&message).await?;
        }
        reply(&mut reader, &barrier, Value::Null).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    let client = session.client();
    client.get("fixture-barrier").await?;
    let mut updates = client.subscribe();
    let before = updates.borrow_and_update().clone();
    assert_eq!(before.path.as_deref(), Some("file.mp4"));
    assert_eq!(before.position, Some(7.0));
    assert_eq!(before.duration, Some(30.0));
    assert!(!before.paused);
    assert_eq!(before.speed, 2.0);
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    timeout(Duration::from_secs(2), async {
        while updates.borrow_and_update().connected {
            updates.changed().await?;
        }
        Ok::<_, tokio::sync::watch::error::RecvError>(())
    })
    .await??;
    let after = updates.borrow().clone();
    assert_eq!(after.path, None);
    assert_eq!(after.position, None);
    assert_eq!(after.duration, None);
    assert!(after.paused);
    assert_eq!(after.speed, 1.0);
    assert_eq!(after.reset_sequence, before.reset_sequence + 1);
    assert!(matches!(
        session.shutdown().await,
        Err(MpvError::Disconnected)
    ));
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn control_commands_use_original_string_properties()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        // Values follow the unchanged upstream WriteAsync switch; numeric F4
        // conversion has its own independent .NET fixture.
        for command in [
            json!(["set_property", "pause", "yes"]),
            json!(["set_property", "pause", "no"]),
            json!(["set_property", "time-pos", "1.2346"]),
            json!(["set_property", "time-pos", "0.0000"]),
            json!(["set_property", "speed", "1.5000"]),
            json!(["set_property", "speed", "-0.0000"]),
            json!(["loadfile", "C:/media/native α.mp4"]),
        ] {
            let received = request(&mut reader).await?;
            assert_eq!(received["command"], command);
            reply(&mut reader, &received, Value::Null).await?;
        }
        let barrier = request(&mut reader).await?;
        reply(&mut reader, &barrier, Value::Null).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    let client = session.client();
    client.queue_pause(true)?.wait().await?;
    client.queue_pause(false)?.wait().await?;
    client.queue_seek(1.23456789)?.wait().await?;
    client.queue_seek(-0.0)?.wait().await?;
    client.queue_speed(1.5)?.wait().await?;
    client.queue_speed(-0.0)?.wait().await?;
    client.load(r"C:\media\native α.mp4").await?;
    assert!(matches!(
        client.queue_seek(f64::NAN),
        Err(MpvError::MediaTime(_))
    ));
    assert!(matches!(
        client.queue_seek(f64::INFINITY),
        Err(MpvError::MediaTime(_))
    ));
    client.get("fixture-barrier").await?;
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn legacy_controls_preserve_raw_path_and_explicit_culture_bytes()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        // These are original-source byte observations, including the deliberately
        // unescaped quote/LF and localized fixed-point text.
        for line in [
            "{ \"command\": [\"set_property\", \"pause\", \"yes\"] }",
            "{ \"command\": [\"set_property\", \"speed\", \"−0٫0000\"] }",
            "{ \"command\": [\"set_property\", \"time-pos\", \"1٫2346\"] }",
            "{ \"command\": [\"loadfile\", \"a\"b\nc.mp4\"] }",
        ] {
            let expected = format!("{line}{}", if cfg!(windows) { "\r\n" } else { "\n" });
            let mut actual = vec![0; expected.len()];
            reader.read_exact(&mut actual).await?;
            assert_eq!(actual, expected.as_bytes());
        }
        let barrier = request(&mut reader).await?;
        reply(&mut reader, &barrier, Value::Null).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect_with_format(
        &path,
        NumberSymbols {
            negative_sign: "−".into(),
            decimal_separator: "٫".into(),
            ..NumberSymbols::default()
        },
    )
    .await?;
    let client = session.client();
    client.queue_pause(true)?.wait().await?;
    client.queue_speed(-0.0)?.wait().await?;
    client.seek_time(TimeSpan::from_ticks(12345678)).await?;
    client.load("a\"b\nc.mp4").await?;
    client.get("fixture-barrier").await?;
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn legacy_utf16_failures_preserve_disposal_bytes_and_close_the_connection()
-> Result<(), Box<dyn Error + Send + Sync>> {
    use rfp_adapters::sources::mpv::wire::WireError;
    let mut boundary: Vec<u16> = "A/".repeat(498).encode_utf16().collect();
    boundary.push(0xd800);
    boundary.extend(".x".encode_utf16());
    for (input, expected, error) in [
        (None, String::new(), WireError::NullPath),
        (
            Some(ClrString::from_utf16(vec![0xd800])),
            String::new(),
            WireError::InvalidUtf16,
        ),
        (
            Some(ClrString::from_utf16(boundary)),
            format!(
                "{{ \"command\": [\"loadfile\", \"{}.x\"] }}{}",
                "A/".repeat(498),
                if cfg!(windows) { "\r\n" } else { "\n" }
            ),
            WireError::InvalidUtf16,
        ),
    ] {
        let directory = tempfile::tempdir()?;
        let path = endpoint(directory.path());
        let listener = bind(&path)?;
        let peer = tokio::spawn(async move {
            let mut reader = BufReader::new(accept(listener).await?);
            observe(&mut reader).await?;
            let barrier = request(&mut reader).await?;
            reply(&mut reader, &barrier, Value::Null).await?;
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await?;
            assert_eq!(bytes, expected.as_bytes());
            Ok::<_, Box<dyn Error + Send + Sync>>(())
        });
        let (session, mut events) = MpvSession::connect_ordered(&path).await?;
        session.client().get("fixture-barrier").await?;
        assert!(
            matches!(session.client().load_text(input).await, Err(MpvError::Wire(actual)) if actual == error)
        );
        assert!(matches!(
            timeout(Duration::from_secs(2), events.recv()).await?,
            Some(MediaEvent::Reset)
        ));
        assert!(events.recv().await.is_none());
        assert!(matches!(session.shutdown().await, Err(MpvError::Wire(actual)) if actual == error));
        peer.await??;
    }
    Ok(())
}

#[tokio::test]
async fn direct_tick_seeks_use_original_timespan_total_seconds()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../parity/fixtures/upstream-mpv.json"))?;
    let cases = fixture["SeekTimes"]
        .as_array()
        .ok_or("missing original direct-tick seek cases")?;
    assert_eq!(cases.len(), 4104);
    let mut inputs = Vec::with_capacity(cases.len());
    let mut expected = Vec::with_capacity(cases.len());
    for case in cases {
        let time = TimeSpan::from_ticks(case["Ticks"].as_i64().ok_or("invalid tick input")?);
        assert_eq!(
            format!("{:016x}", time.seconds().to_bits()),
            case["Seconds"]
        );
        inputs.push(time);
        expected.push(case["Text"].clone());
    }

    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        for text in expected {
            for _ in 0..2 {
                let received = request(&mut reader).await?;
                assert_eq!(
                    received["command"],
                    json!(["set_property", "time-pos", text])
                );
                assert!(received.get("request_id").is_none());
            }
        }
        let barrier = request(&mut reader).await?;
        reply(&mut reader, &barrier, Value::Null).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let session = MpvSession::connect(&path).await?;
    let client = session.client();
    for time in inputs {
        client.queue_seek_time(time)?.wait().await?;
        client.seek_time(time).await?;
    }
    client.get("fixture-barrier").await?;
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn ordered_events_retain_initial_values_repeats_and_seek_order()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        for value in [
            json!({"event":"property-change","name":"path","data":"native α.wav"}),
            json!({"event":"property-change","name":"speed","data":"1"}),
            json!({"event":"property-change","name":"speed","data":"1"}),
            json!({"event":"seek"}),
            json!({"event":"property-change","name":"time-pos","data":"-1"}),
            json!({"event":"property-change","name":"duration","data":"30"}),
            json!({"event":"property-change","name":"time-pos","data":"1.23456789"}),
            json!({"event":"property-change","name":"time-pos","data":"1.23456789"}),
        ] {
            event(&mut reader, value).await?;
        }
        let barrier = request(&mut reader).await?;
        reply(&mut reader, &barrier, Value::Null).await?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let (session, mut events) = MpvSession::connect_ordered(&path).await?;
    session.client().get("fixture-barrier").await?;
    for expected in [
        MediaEvent::Path("native α.wav".into()),
        MediaEvent::Speed(1.0),
        MediaEvent::Speed(1.0),
        MediaEvent::Duration(TimeSpan::from_ticks(300_000_000)),
        MediaEvent::Position {
            time: TimeSpan::from_ticks(12_345_678),
            force_seek: true,
        },
        MediaEvent::Position {
            time: TimeSpan::from_ticks(12_345_678),
            force_seek: false,
        },
    ] {
        assert_eq!(
            timeout(Duration::from_secs(2), events.recv()).await?,
            Some(expected)
        );
    }
    session.shutdown().await?;
    assert_eq!(events.recv().await, Some(MediaEvent::Reset));
    assert_eq!(events.recv().await, None);
    assert_eq!(events.recv().await, None);
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn event_backpressure_preserves_every_value_and_does_not_block_controls()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let (received, control_received) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        for value in 1..=96 {
            event(
                &mut reader,
                json!({"event":"property-change","name":"speed","data":value.to_string()}),
            )
            .await?;
        }
        let control = request(&mut reader).await?;
        assert_eq!(control["command"], json!(["set_property", "pause", "yes"]));
        assert!(control.get("request_id").is_none());
        // Deliberately withhold a reply. Original controls must complete on write.
        received
            .send(())
            .map_err(|_| "test ended before control arrival")?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let (session, mut events) = MpvSession::connect_ordered(&path).await?;
    let client = session.client();
    let mut state = client.subscribe();
    timeout(Duration::from_secs(2), async {
        while state.borrow_and_update().speed != 64.0 {
            state.changed().await?;
        }
        Ok::<_, tokio::sync::watch::error::RecvError>(())
    })
    .await??;
    timeout(Duration::from_secs(2), client.queue_pause(true)?.wait()).await??;
    control_received.await?;
    for value in 1..=96 {
        assert_eq!(
            timeout(Duration::from_secs(2), events.recv()).await?,
            Some(MediaEvent::Speed(f64::from(value)))
        );
    }
    session.shutdown().await?;
    assert_eq!(events.recv().await, Some(MediaEvent::Reset));
    assert_eq!(events.recv().await, None);
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn full_event_queue_cannot_block_shutdown_or_hide_the_final_reset()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        for value in 1..=96 {
            event(
                &mut reader,
                json!({"event":"property-change","name":"speed","data":value.to_string()}),
            )
            .await?;
        }
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let (session, mut events) = MpvSession::connect_ordered(&path).await?;
    let mut state = session.client().subscribe();
    timeout(Duration::from_secs(2), async {
        while state.borrow_and_update().speed != 64.0 {
            state.changed().await?;
        }
        Ok::<_, tokio::sync::watch::error::RecvError>(())
    })
    .await??;
    timeout(Duration::from_secs(2), session.shutdown()).await??;
    for value in 1..=64 {
        assert_eq!(
            events.recv().await,
            Some(MediaEvent::Speed(f64::from(value)))
        );
    }
    assert_eq!(events.recv().await, Some(MediaEvent::Reset));
    assert_eq!(events.recv().await, None);
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn socket_eof_preserves_every_buffered_observation()
-> Result<(), Box<dyn Error + Send + Sync>> {
    for _ in 0..100 {
        let directory = tempfile::tempdir()?;
        let path = endpoint(directory.path());
        let listener = bind(&path)?;
        let peer = tokio::spawn(async move {
            let mut reader = BufReader::new(accept(listener).await?);
            observe(&mut reader).await?;
            for value in 1..=8 {
                event(
                    &mut reader,
                    json!({"event":"property-change","name":"speed","data":value.to_string()}),
                )
                .await?;
            }
            Ok::<_, Box<dyn Error + Send + Sync>>(())
        });
        let (session, mut events) = MpvSession::connect_ordered(&path).await?;
        for value in 1..=8 {
            assert_eq!(
                timeout(Duration::from_secs(2), events.recv()).await?,
                Some(MediaEvent::Speed(f64::from(value)))
            );
        }
        assert_eq!(events.recv().await, Some(MediaEvent::Reset));
        assert_eq!(events.recv().await, None);
        assert!(matches!(
            session.shutdown().await,
            Err(MpvError::Disconnected)
        ));
        peer.await??;
    }
    Ok(())
}

#[tokio::test]
async fn dropping_an_idle_event_consumer_closes_its_owner()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (close, closed) = oneshot::channel();
    let (ready, readied) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        ready
            .send(())
            .map_err(|_| "test stopped before idle observation")?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let (session, events) = MpvSession::connect_ordered(&path).await?;
    readied.await?;
    let mut state = session.client().subscribe();
    drop(events);
    timeout(Duration::from_secs(2), async {
        while state.borrow_and_update().connected {
            state.changed().await?;
        }
        Ok::<_, tokio::sync::watch::error::RecvError>(())
    })
    .await??;
    assert!(matches!(
        session.shutdown().await,
        Err(MpvError::EventConsumerClosed)
    ));
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn dropping_control_completion_does_not_retract_the_queued_command()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (received, control_received) = oneshot::channel();
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        let control = request(&mut reader).await?;
        assert_eq!(control["command"], json!(["set_property", "pause", "yes"]));
        assert!(control.get("request_id").is_none());
        received
            .send(())
            .map_err(|_| "test stopped before control arrival")?;
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let (session, _events) = MpvSession::connect_ordered(&path).await?;
    drop(session.client().queue_pause(true)?);
    timeout(Duration::from_secs(2), control_received).await??;
    session.shutdown().await?;
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn consumer_drop_interrupts_a_blocked_write() -> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let path = endpoint(directory.path());
    let listener = bind(&path)?;
    let (ready, readied) = oneshot::channel();
    let (started, writing) = oneshot::channel();
    let (close, closed) = oneshot::channel();
    let peer = tokio::spawn(async move {
        let mut reader = BufReader::new(accept(listener).await?);
        observe(&mut reader).await?;
        ready
            .send(())
            .map_err(|_| "test stopped before observation")?;
        let mut byte = [0_u8];
        reader.read_exact(&mut byte).await?;
        started.send(()).map_err(|_| "test stopped before write")?;
        // Hold the connection without draining the large command.
        closed.await?;
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let (session, events) = MpvSession::connect_ordered(&path).await?;
    readied.await?;
    let client = session.client();
    let mut state = client.subscribe();
    let reply = client.try_command(vec![json!("fixture"), json!("x".repeat(1024 * 1024))])?;
    writing.await?;
    drop(events);
    timeout(Duration::from_secs(2), async {
        while state.borrow_and_update().connected {
            state.changed().await?;
        }
        Ok::<_, tokio::sync::watch::error::RecvError>(())
    })
    .await??;
    assert!(matches!(reply.wait().await, Err(MpvError::Disconnected)));
    assert!(matches!(
        session.shutdown().await,
        Err(MpvError::EventConsumerClosed)
    ));
    close.send(()).map_err(|_| "peer closed unexpectedly")?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn an_already_requested_owner_stop_prevents_queued_control_writes()
-> Result<(), Box<dyn Error + Send + Sync>> {
    for drop_owner in [false, true] {
        for _ in 0..100 {
            let directory = tempfile::tempdir()?;
            let path = endpoint(directory.path());
            let listener = bind(&path)?;
            let peer = tokio::spawn(async move {
                let mut reader = BufReader::new(accept(listener).await?);
                let mut observers = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).await? == 0 {
                        break;
                    }
                    let frame: Value = serde_json::from_str(&line)?;
                    assert_eq!(
                        frame["command"][0], "observe_property_string",
                        "control written after owner stop: {frame}"
                    );
                    observers += 1;
                }
                assert_eq!(observers, 5);
                Ok::<_, Box<dyn Error + Send + Sync>>(())
            });
            let (session, mut events) = MpvSession::connect_ordered(&path).await?;
            let replies = (0..32)
                .map(|_| session.client().queue_speed(1.5))
                .collect::<Result<Vec<_>, _>>()?;
            // No await after enqueue until stop is requested. The current-thread
            // runtime cannot poll the worker between these operations.
            if drop_owner {
                drop(session);
            } else {
                session.shutdown().await?;
            }
            assert_eq!(events.recv().await, Some(MediaEvent::Reset));
            assert_eq!(events.recv().await, None);
            drop(replies);
            peer.await??;
        }
    }
    Ok(())
}
