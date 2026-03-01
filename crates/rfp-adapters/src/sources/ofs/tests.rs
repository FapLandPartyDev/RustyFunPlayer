use rfp_core::axis::AxisId;
use serde_json::json;
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;

use super::*;

#[test]
fn edited_ofs_endpoint_keeps_path_and_port() -> Result<(), OfsError> {
    for (input, expected) in [
        ("127.0.0.1:8080", DEFAULT_ENDPOINT),
        ("ws://localhost:9010", "ws://localhost:9010/ofs"),
        ("[::1]:8234", "ws://[::1]:8234/ofs"),
        (
            "wss://[2001:db8::5]:65535/proxy/ofs?k=1%20and%202",
            "wss://[2001:db8::5]:65535/proxy/ofs?k=1%20and%202",
        ),
        (
            "wss://ofs.example.test/remote/ofs?instance=1",
            "wss://ofs.example.test/remote/ofs?instance=1",
        ),
    ] {
        assert_eq!(normalize_endpoint(input)?, expected);
    }
    for input in [
        "",
        "https://127.0.0.1:8080/ofs",
        "user@localhost:8080",
        "ws://host/ofs#ignored",
        "ws://127.0.0.1:65536/ofs",
        "ws://[zzz::bad]:9010/ofs",
        "ws://::1:9010/ofs",
        "ws://localhost:two/ofs",
    ] {
        assert!(matches!(
            normalize_endpoint(input),
            Err(OfsError::InvalidEndpoint)
        ));
    }
    Ok(())
}

#[test]
fn messages_preserve_times_and_script_edits() -> Result<(), Box<dyn std::error::Error>> {
    let seek = OfsControl::Seek(TimeSpan::from_seconds(12.5)?).encode()?;
    assert_eq!(
        seek.into_text()?.as_str(),
        r#"{ "type": "command", "name": "change_time", "data": { "time": 12.5000 } }"#
    );
    assert!(OfsControl::Speed(f64::NAN).encode().is_err());
    for (name, data, event) in [
        ("project_change", json!({}), OfsEvent::Reset),
        ("media_change", json!({"path": ""}), OfsEvent::Reset),
        (
            "duration_change",
            json!({"duration": 1.5}),
            OfsEvent::Duration(TimeSpan::from_seconds(1.5)?),
        ),
        (
            "time_change",
            json!({"time": 0.2}),
            OfsEvent::Position(TimeSpan::from_seconds(0.2)?),
        ),
        (
            "playbackspeed_change",
            json!({"speed": 0.75}),
            OfsEvent::Speed(0.75),
        ),
        (
            "funscript_remove",
            json!({"name": "movie.surge.FUNSCRIPT"}),
            OfsEvent::RemoveScript {
                name: "movie.surge.FUNSCRIPT".into(),
            },
        ),
        (
            "script_source",
            json!({"url": "https://discuss.eroscripts.com/uploads/a.funscript"}),
            OfsEvent::ScriptSource("https://discuss.eroscripts.com/uploads/a.funscript".into()),
        ),
        (
            "funscript_remove",
            json!({"name": "áíéíóúì"}),
            OfsEvent::RemoveScript {
                name: "áíéíóúì.funscript".into(),
            },
        ),
    ] {
        assert_eq!(
            decode_event(&json!({"type": "event", "name": name, "data": data}).to_string()),
            Some(event)
        );
    }
    assert!(
        decode_event(r#"{"type":"event","name":"time_change","data":{"time":-1.0}}"#).is_none()
    );
    assert!(
        decode_event(r#"{"type":"event","name":"script_source","data":{"url":" "}}"#).is_none()
    );
    assert!(
        decode_event(
            r#"{"type":"event","name":"funscript_change","data":{"name":"movie","funscript":[]}}"#
        )
        .is_none()
    );
    Ok(())
}

#[test]
fn extension_decodes_peer_and_range_requests_under_both_names()
-> Result<(), Box<dyn std::error::Error>> {
    let decode = |name: &str, data: Value| {
        decode_event(&json!({"type": "event", "name": name, "data": data}).to_string())
    };
    assert_eq!(
        decode(
            "fapland_hello",
            json!({"protocol": 1, "application": "FapLand", "version": "0.6.31"})
        ),
        Some(OfsEvent::Peer(native::NativePeer {
            application: "FapLand".into(),
            version: Some("0.6.31".into()),
            protocol: 1,
            dialect: native::Dialect::Legacy,
        }))
    );
    assert_eq!(
        decode(
            "device_hello",
            json!({"protocol": 1, "application": "FapLand", "version": "0.6.32"})
        ),
        Some(OfsEvent::Peer(native::NativePeer {
            application: "FapLand".into(),
            version: Some("0.6.32".into()),
            protocol: 1,
            dialect: native::Dialect::Current,
        }))
    );
    for name in ["device_set_range", "fapland_set_range"] {
        assert_eq!(
            decode(
                name,
                json!({"output": "serial:0", "axis": "R1", "minimum": 0.25, "maximum": 0.75})
            ),
            Some(OfsEvent::SetRange(native::RangeRequest {
                output: "serial:0".into(),
                axis: "R1".parse()?,
                minimum: 0.25,
                maximum: 0.75,
            }))
        );
    }
    for data in [
        json!({"output": "serial:0", "axis": "R1", "minimum": 0.8, "maximum": 0.2}),
        json!({"output": "serial:0", "axis": "R1", "minimum": -0.1, "maximum": 0.2}),
        json!({"output": "serial:0", "axis": "r1", "minimum": 0.1, "maximum": 0.2}),
    ] {
        assert_eq!(decode("device_set_range", data.clone()), None);
        assert_eq!(decode("fapland_set_range", data), None);
    }
    for name in ["device_hello", "fapland_hello"] {
        assert_eq!(
            decode(name, json!({"protocol": 0, "application": "x"})),
            None
        );
    }
    // The player's own commands are not peer events.
    assert_eq!(
        decode_event(
            &json!({"type": "command", "name": "device_hello", "data": {"protocol": 1, "application": "x"}})
                .to_string()
        ),
        None
    );

    let state = native::NativeState {
        outputs: vec![native::OutputState {
            id: "serial:0".into(),
            kind: "Serial".into(),
            detail: Some("/dev/ttyUSB0".into()),
            status: native::OutputStatus::Connected,
            error: None,
            rate: Some(60),
            axes: vec![native::OutputAxisState {
                axis: AxisId::STROKE,
                enabled: true,
                minimum: 0.1,
                maximum: 0.9,
            }],
        }],
        axes: vec![native::AxisState {
            axis: AxisId::STROKE,
            name: "Up/Down".into(),
            script: Some("F-Land.funscript".into()),
            motion_provider: None,
            link: None,
            syncing: false,
        }],
        playback: native::PlaybackState {
            media: Some("round.mp4".into()),
            playing: true,
            position: Some(1.5),
            duration: Some(30.0),
            speed: 1.0,
        },
    };
    let legacy: Value = serde_json::from_str(
        native::state(&state, native::Dialect::Legacy)
            .into_text()?
            .as_str(),
    )?;
    assert_eq!(legacy["name"], "rfp_state");
    let json: Value = serde_json::from_str(
        native::state(&state, native::Dialect::Current)
            .into_text()?
            .as_str(),
    )?;
    assert_eq!(json["type"], "command");
    assert_eq!(json["name"], "device_state");
    assert_eq!(json["data"], legacy["data"]);
    assert_eq!(json["data"]["outputs"][0]["status"], "connected");
    assert_eq!(json["data"]["outputs"][0]["axes"][0]["axis"], "L0");
    assert_eq!(json["data"]["axes"][0]["link"], Value::Null);
    let mut moved = state.clone();
    moved.playback.position = Some(2.0);
    assert!(state.same_except_position(&moved));
    moved.outputs[0].axes[0].minimum = 0.2;
    assert!(!state.same_except_position(&moved));
    Ok(())
}

#[tokio::test]
async fn native_ofs_handles_ordered_updates_and_writes_controls()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let endpoint = listener.local_addr()?.to_string();
    let peer = tokio::spawn(async move {
        let (stream, _) = listener.accept().await?;
        let mut socket = accept_async(stream).await?;
        for text in [
            "{malformed",
            r#"{"type":"event","name":"media_change","data":{"path":"movie.mp4"}}"#,
            r#"{"type":"event","name":"play_change","data":{"playing":true}}"#,
        ] {
            socket.send(Message::Text(text.into())).await?;
        }
        for expected in [
            r#"{ "type": "command", "name": "change_play", "data": { "playing": false } }"#,
            r#"{ "type": "command", "name": "change_playbackspeed", "data": { "speed": 0.5000 } }"#,
            r#"{ "type": "command", "name": "change_playbackspeed", "data": { "speed": -0.0000 } }"#,
            r#"{ "type": "command", "name": "change_playbackspeed", "data": { "speed": NaN } }"#,
        ] {
            let frame = socket
                .next()
                .await
                .transpose()?
                .ok_or(WebSocketError::ConnectionClosed)?;
            assert_eq!(frame.into_text()?.as_str(), expected);
        }
        socket.close(None).await
    });

    let (session, mut events) = OfsSession::connect(&endpoint).await?;
    let client = session.client();
    assert_eq!(
        timeout(IO_TIMEOUT, events.recv()).await?,
        Some(OfsEvent::Path("movie.mp4".into()))
    );
    assert_eq!(
        timeout(IO_TIMEOUT, events.recv()).await?,
        Some(OfsEvent::Playing(true))
    );
    let pause = client.queue(OfsControl::Play(false))?;
    let speed = client.queue(OfsControl::Speed(0.5))?;
    let zero = client.queue_media_message(OfsControl::Speed(-0.0))?;
    let nan = client.queue_media_message(OfsControl::Speed(f64::NAN))?;
    pause.wait().await?;
    speed.wait().await?;
    zero.wait().await?;
    nan.wait().await?;
    timeout(IO_TIMEOUT, peer).await???;
    assert_eq!(timeout(IO_TIMEOUT, events.recv()).await?, None);
    session.shutdown().await?;
    assert!(client.queue(OfsControl::Play(true)).is_err());
    Ok(())
}

#[tokio::test]
async fn ofs_can_send_controls_while_events_wait_for_the_consumer()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let endpoint = listener.local_addr()?.to_string();
    let peer = tokio::spawn(async move {
        let (stream, _) = listener.accept().await?;
        let mut socket = accept_async(stream).await?;
        for _ in 0..EVENT_CAPACITY + 2 {
            socket
                .send(Message::Text(
                    r#"{"type":"event","name":"time_change","data":{"time":3.0}}"#.into(),
                ))
                .await?;
        }
        let control = socket
            .next()
            .await
            .transpose()?
            .ok_or(WebSocketError::ConnectionClosed)?;
        let json: Value = serde_json::from_str(control.into_text()?.as_str()).map_err(|error| {
            WebSocketError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, error))
        })?;
        assert_eq!(json["name"], "change_play");
        socket.close(None).await
    });
    let (session, events) = OfsSession::connect(&endpoint).await?;
    timeout(IO_TIMEOUT, async {
        while events.len() < EVENT_CAPACITY {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    // Keep the receiver full while the read loop reaches the next event.
    tokio::time::sleep(Duration::from_millis(50)).await;
    timeout(
        IO_TIMEOUT,
        session.client().queue(OfsControl::Play(true))?.wait(),
    )
    .await??;
    timeout(IO_TIMEOUT, peer).await???;
    session.shutdown().await?;
    Ok(())
}

#[tokio::test]
async fn dropping_the_event_consumer_closes_an_idle_ofs_session()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let endpoint = listener.local_addr()?.to_string();
    let peer = tokio::spawn(async move {
        let (stream, _) = listener.accept().await?;
        let mut socket = accept_async(stream).await?;
        let message = socket.next().await.transpose()?;
        assert!(matches!(message, Some(Message::Close(_))));
        Ok::<_, WebSocketError>(())
    });
    let (session, events) = OfsSession::connect(&endpoint).await?;
    let client = session.client();
    drop(events);

    timeout(IO_TIMEOUT, peer).await???;
    assert!(matches!(
        client.queue(OfsControl::Play(true)),
        Err(OfsError::Disconnected)
    ));
    session.shutdown().await?;
    Ok(())
}

fn idle_state() -> native::NativeState {
    native::NativeState {
        outputs: Vec::new(),
        axes: Vec::new(),
        playback: native::PlaybackState {
            media: None,
            playing: false,
            position: None,
            duration: None,
            speed: 1.0,
        },
    }
}

async fn next_json(
    socket: &mut (impl futures_util::Stream<Item = Result<Message, WebSocketError>> + Unpin),
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let frame = socket
        .next()
        .await
        .transpose()?
        .ok_or(WebSocketError::ConnectionClosed)?;
    Ok(serde_json::from_str(frame.into_text()?.as_str())?)
}

/// Runs a peer that checks both hellos, then for each step answers with the
/// named hello event and, when given, expects the next state under that name.
async fn extension_peer(
    steps: &'static [(&'static str, Option<&'static str>)],
) -> Result<
    (
        String,
        tokio::task::JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>,
    ),
    std::io::Error,
> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let endpoint = listener.local_addr()?.to_string();
    let peer = tokio::spawn(async move {
        let (stream, _) = listener.accept().await?;
        let mut socket = accept_async(stream).await?;
        let current = next_json(&mut socket).await?;
        let earlier = next_json(&mut socket).await?;
        assert_eq!(current["type"], "command");
        assert_eq!(current["name"], "device_hello");
        assert_eq!(earlier["name"], "rfp_hello");
        assert_eq!(current["data"]["features"], json!(["funscript_append"]));
        assert!(earlier["data"].get("features").is_none());
        let mut current_data = current["data"].clone();
        if let Some(data) = current_data.as_object_mut() {
            data.remove("features");
        }
        assert_eq!(current_data, earlier["data"]);
        assert_eq!(current["data"]["protocol"], native::PROTOCOL);
        assert_eq!(current["data"]["application"], "RustyFunPlayer");
        for (answer, state) in steps {
            let hello = json!({
                "type": "event",
                "name": answer,
                "data": {"protocol": 1, "application": "FapLand", "version": "0.6.32"},
            });
            socket.send(Message::Text(hello.to_string().into())).await?;
            if let Some(state) = state {
                assert_eq!(next_json(&mut socket).await?["name"], *state);
            }
        }
        socket.close(None).await?;
        Ok(())
    });
    Ok((endpoint, peer))
}

/// Receives each answer of the peer, with the dialect it carries, and sends a
/// state after those that expect one, checking the session's dialect.
async fn run_extension_client(
    endpoint: &str,
    answers: &[(native::Dialect, Option<native::Dialect>)],
) -> Result<(), Box<dyn std::error::Error>> {
    let (session, mut events) = OfsSession::connect(endpoint).await?;
    let client = session.client();
    assert_eq!(client.dialect(), native::Dialect::Legacy);
    client.queue_hello("0.2.0")?.wait().await?;
    for (answered, expected) in answers {
        let Some(OfsEvent::Peer(peer)) = timeout(IO_TIMEOUT, events.recv()).await? else {
            return Err("expected a peer".into());
        };
        assert_eq!(peer.dialect, *answered);
        if let Some(expected) = expected {
            assert_eq!(client.dialect(), *expected);
            client.queue_state(&idle_state())?.wait().await?;
        }
    }
    assert_eq!(timeout(IO_TIMEOUT, events.recv()).await?, None);
    session.shutdown().await?;
    Ok(())
}

#[tokio::test]
async fn a_legacy_peer_gets_the_earlier_state_name_until_it_answers_device_hello()
-> Result<(), Box<dyn std::error::Error>> {
    use native::Dialect::{Current, Legacy};
    let (endpoint, peer) = extension_peer(&[
        ("fapland_hello", Some("rfp_state")),
        ("device_hello", Some("device_state")),
    ])
    .await?;
    run_extension_client(
        &endpoint,
        &[(Legacy, Some(Legacy)), (Current, Some(Current))],
    )
    .await?;
    timeout(IO_TIMEOUT, peer)
        .await?
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tokio::test]
async fn a_peer_answering_both_hellos_keeps_the_current_names()
-> Result<(), Box<dyn std::error::Error>> {
    use native::Dialect::{Current, Legacy};
    let (endpoint, peer) = extension_peer(&[
        ("device_hello", None),
        ("fapland_hello", Some("device_state")),
    ])
    .await?;
    run_extension_client(&endpoint, &[(Current, None), (Legacy, Some(Current))]).await?;
    timeout(IO_TIMEOUT, peer)
        .await?
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[test]
fn appends_decode_their_valid_actions_in_order() {
    let decode = |data: Value| {
        decode_event(
            &json!({"type": "event", "name": "funscript_append", "data": data}).to_string(),
        )
    };
    assert_eq!(
        decode(json!({
            "name": "live",
            "actions": [
                {"at": 12500, "pos": 80},
                {"at": 12400, "pos": 10},
                {"at": -5, "pos": 10},
                {"at": 12600, "pos": 101},
                {"at": 12600, "pos": "50"},
                {"pos": 50},
                7,
                {"at": 12750.5, "pos": 0},
                {"at": 12750.5, "pos": 100},
            ],
        })),
        Some(OfsEvent::AppendScript {
            name: "live.funscript".into(),
            actions: vec![Keyframe::new(12.5, 0.8), Keyframe::new(12.7505, 0.0)],
        })
    );
    let action = json!({"at": 1, "pos": 1});
    for data in [
        json!({"name": "live", "actions": []}),
        json!({"name": "live", "actions": vec![action.clone(); 1001]}),
        json!({"name": "live", "actions": action.clone()}),
        json!({"name": "", "actions": [action.clone()]}),
        json!({"actions": [action.clone()]}),
        json!({"name": "live", "actions": [{"at": -1, "pos": 50}]}),
    ] {
        assert_eq!(decode(data.clone()), None, "{data}");
    }
    assert!(decode(json!({"name": "live", "actions": vec![action; 1000]})).is_some());
}

#[test]
fn playhound_live_snapshots_continue_until_reset_or_video() -> Result<(), Box<dyn std::error::Error>>
{
    use crate::playback::PlaybackAction;
    let [_, device] = rfp_core::device::presets();
    let definitions = device.active_axes()?;
    let bridge = OfsPlayback::new(
        DEFAULT_ENDPOINT,
        definitions.iter().map(|(id, axis)| (*id, *axis)),
    );
    let snapshot = |at| {
        bridge.action(
            OfsEvent::Script {
                name: "playhound.funscript".into(),
                contents: serde_json::from_value(json!({"actions": [{"at": 0, "pos": 0}, {"at": 100, "pos": 100}, {"at": at, "pos": 0}]}))?,
            },
            false,
        )
    };
    for end in [OfsEvent::Reset, OfsEvent::Path("playhound.mp4".into())] {
        bridge.action(OfsEvent::Path("playhound".into()), false)?;
        for at in [150, 400] {
            assert!(matches!(
                snapshot(at)?,
                Some(PlaybackAction::ExtendScripts(_))
            ));
        }
        assert!(matches!(
            bridge.action(
                OfsEvent::RemoveScript {
                    name: "playhound.funscript".into()
                },
                false
            )?,
            Some(PlaybackAction::ChangeScripts(_))
        ));
        bridge.action(end, false)?;
        assert!(matches!(
            snapshot(650)?,
            Some(PlaybackAction::ChangeScripts(_))
        ));
    }
    Ok(())
}

#[test]
fn appends_extend_the_live_script_and_changes_replace_it() -> Result<(), Box<dyn std::error::Error>>
{
    use crate::playback::PlaybackAction;
    let [_, device] = rfp_core::device::presets();
    let definitions = device.active_axes()?;
    let bridge = OfsPlayback::new(
        DEFAULT_ENDPOINT,
        definitions.iter().map(|(id, axis)| (*id, *axis)),
    );
    let append = |actions: &[(f64, f64)]| {
        bridge.action(
            OfsEvent::AppendScript {
                name: "live.funscript".into(),
                actions: actions
                    .iter()
                    .map(|&(at, pos)| Keyframe::new(at, pos))
                    .collect(),
            },
            false,
        )
    };
    let frames = |action: Option<PlaybackAction>| match action {
        Some(PlaybackAction::ExtendScripts(assignments)) => assignments
            .iter()
            .map(|(axis, script)| {
                let frames = script.keyframes.as_deref().map(|frames| {
                    frames
                        .iter()
                        .map(|frame| (frame.position, frame.value))
                        .collect::<Vec<_>>()
                });
                (axis.to_string(), frames.unwrap_or_default())
            })
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    // An unknown name starts a script.
    assert_eq!(
        frames(append(&[(1.0, 0.5)])?),
        [("L0".to_owned(), vec![(1.0, 0.5)])]
    );
    // Actions not later than the last one are ignored.
    assert_eq!(
        frames(append(&[(0.5, 0.0), (1.0, 0.1), (1.5, 1.0)])?),
        [("L0".to_owned(), vec![(1.0, 0.5), (1.5, 1.0)])]
    );
    assert!(append(&[(1.5, 0.0)])?.is_none());

    // A whole script replaces the live one, which appends then extend.
    let Value::Object(contents) =
        json!({"actions": [{"at": 0, "pos": 0}, {"at": 2000, "pos": 100}]})
    else {
        return Err("not an object".into());
    };
    let changed = bridge.action(
        OfsEvent::Script {
            name: "live.funscript".into(),
            contents,
        },
        false,
    )?;
    assert!(matches!(changed, Some(PlaybackAction::ChangeScripts(_))));
    let Some(PlaybackAction::ExtendScripts(extended)) = append(&[(3.0, 0.0)])? else {
        return Err("not extended".into());
    };
    assert_eq!(
        extended[0].1.origin.name.as_ref().map(ToString::to_string),
        Some("live.funscript".to_owned())
    );
    assert_eq!(
        extended[0].1.keyframes.as_ref().map(|frames| frames.len()),
        Some(3)
    );

    // Removing the script forgets it; the next append starts again.
    bridge.action(
        OfsEvent::RemoveScript {
            name: "live.funscript".into(),
        },
        false,
    )?;
    assert_eq!(
        frames(append(&[(0.25, 0.25)])?),
        [("L0".to_owned(), vec![(0.25, 0.25)])]
    );
    Ok(())
}

#[test]
fn long_live_scripts_drop_actions_well_behind_the_media() -> Result<(), Box<dyn std::error::Error>>
{
    use crate::playback::PlaybackAction;
    let [_, device] = rfp_core::device::presets();
    let definitions = device.active_axes()?;
    let bridge = OfsPlayback::new(
        DEFAULT_ENDPOINT,
        definitions.iter().map(|(id, axis)| (*id, *axis)),
    );
    let mut length = 0;
    let mut first = 0.0;
    // 25 actions per second for 1000 s, while the media follows.
    for batch in 0..25 {
        let start = f64::from(batch) * 40.0;
        bridge.action(OfsEvent::Position(TimeSpan::from_seconds(start)?), false)?;
        let actions = (0..1000)
            .map(|index| Keyframe::new(start + f64::from(index) * 0.04, 0.5))
            .collect();
        let action = bridge.action(
            OfsEvent::AppendScript {
                name: "live".into(),
                actions,
            },
            false,
        )?;
        let Some(PlaybackAction::ExtendScripts(assignments)) = action else {
            return Err("not extended".into());
        };
        let frames = assignments[0].1.keyframes.clone().ok_or("no frames")?;
        length = frames.len();
        first = frames.first().map_or(0.0, |frame| frame.position);
        assert!(length <= 21_000, "{length} actions kept");
    }
    // The append at 800 s, past 20000 actions, kept one action before
    // 740 s and everything after it.
    assert!((739.9..740.0).contains(&first), "{first}");
    assert_eq!(length, 6501);
    Ok(())
}
