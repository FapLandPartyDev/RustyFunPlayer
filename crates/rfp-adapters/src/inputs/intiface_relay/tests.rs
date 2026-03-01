use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest, http::HeaderValue},
};

use super::*;
use crate::inputs::{
    test_sink::Recorder,
    web_pages::{RefusePages, tests::Answers},
};

fn refuse() -> Arc<dyn PageGate> {
    Arc::new(RefusePages)
}

fn open(axes: &[&str]) -> (Session, Arc<Recorder>) {
    let sink = Arc::new(Recorder::new(axes));
    let devices: Arc<[AxisId]> = sink.axes.clone().into();
    (Session::new(devices, sink.clone(), false), sink)
}

/// The replies to `messages`, one value for each frame.
fn exchange(session: &mut Session, messages: Value) -> Vec<Value> {
    session
        .receive(&messages.to_string())
        .iter()
        .map(|frame| serde_json::from_str(frame).unwrap_or(Value::Null))
        .collect()
}

#[test]
fn version_4_lists_devices_as_intiface_engine_5_does() {
    let (mut session, sink) = open(&["L0", "V0"]);
    let frames = exchange(
        &mut session,
        json!([
            {"RequestServerInfo": {"Id": 1, "ClientName": "FunSync Player", "ProtocolVersionMajor": 4, "ProtocolVersionMinor": 0}},
            {"StartScanning": {"Id": 2}},
            {"RequestDeviceList": {"Id": 3}},
        ]),
    );
    assert_eq!(
        frames,
        [
            json!([
                {"ServerInfo": {"Id": 1, "MaxPingTime": 0, "ProtocolVersionMajor": 4, "ProtocolVersionMinor": 0, "ServerName": "RustyFunPlayer"}},
                {"Ok": {"Id": 2}},
                {"DeviceList": {"Id": 3, "Devices": {
                    "0": {
                        "DeviceFeatures": {"0": {"FeatureDescription": "L0", "FeatureIndex": 0, "Output": {
                            "HwPositionWithDuration": {"Duration": [0, 99999], "Value": [0, 9999]},
                            "Position": {"Value": [0, 9999]},
                        }}},
                        "DeviceIndex": 0, "DeviceMessageTimingGap": 0, "DeviceName": "RustyFunPlayer L0",
                    },
                    "1": {
                        "DeviceFeatures": {"0": {"FeatureDescription": "V0", "FeatureIndex": 0, "Output": {
                            "Vibrate": {"Value": [0, 9999]},
                        }}},
                        "DeviceIndex": 1, "DeviceMessageTimingGap": 0, "DeviceName": "RustyFunPlayer V0",
                    },
                }}},
            ]),
            json!([{"ScanningFinished": {"Id": 0}}]),
        ]
    );
    assert_eq!(session.client.as_deref(), Some("FunSync Player"));

    let frames = exchange(
        &mut session,
        json!([
            {"OutputCmd": {"Id": 4, "DeviceIndex": 0, "FeatureIndex": 0, "Command": {"HwPositionWithDuration": {"Value": 7000, "Duration": 500}}}},
            {"OutputCmd": {"Id": 5, "DeviceIndex": 1, "FeatureIndex": 0, "Command": {"Vibrate": {"Value": 9999}}}},
            {"OutputCmd": {"Id": 6, "DeviceIndex": 1, "FeatureIndex": 0, "Command": {"Rotate": {"Value": 1}}}},
            {"OutputCmd": {"Id": 7, "DeviceIndex": 0, "FeatureIndex": 0, "Command": {"Position": {"Value": 10000}}}},
            {"InputCmd": {"Id": 8, "DeviceIndex": 0, "FeatureIndex": 0, "Type": "Battery", "Command": "Read"}},
            {"StopCmd": {"Id": 9, "DeviceIndex": 1}},
        ]),
    );
    let codes: Vec<Value> = frames[0]
        .as_array()
        .into_iter()
        .flatten()
        .map(|reply| {
            reply
                .get("Error")
                .map_or(json!("Ok"), |error| error["ErrorCode"].clone())
        })
        .collect();
    assert_eq!(
        codes,
        [
            json!("Ok"),
            json!("Ok"),
            json!(4),
            json!(4),
            json!(4),
            json!("Ok")
        ]
    );
    assert_eq!(
        sink.take(),
        [
            ("L0".into(), 7000.0 / 9999.0, 0.5),
            ("V0".into(), 1.0, 0.0),
            ("V0".into(), 0.0, 0.0)
        ]
    );
}

#[test]
fn versions_3_and_2_use_their_own_device_lists_and_commands() {
    let (mut session, sink) = open(&["L0", "V0"]);
    let frames = exchange(
        &mut session,
        json!([
            {"RequestServerInfo": {"Id": 1, "ClientName": "", "MessageVersion": 3}},
            {"RequestDeviceList": {"Id": 2}},
            {"LinearCmd": {"Id": 3, "DeviceIndex": 0, "Vectors": [{"Index": 0, "Duration": 250, "Position": 0.25}]}},
            {"ScalarCmd": {"Id": 4, "DeviceIndex": 1, "Scalars": [{"Index": 0, "Scalar": 0.5, "ActuatorType": "Vibrate"}]}},
            {"ScalarCmd": {"Id": 5, "DeviceIndex": 1, "Scalars": [{"Index": 0, "Scalar": 0.5, "ActuatorType": "Position"}]}},
            {"LinearCmd": {"Id": 6, "DeviceIndex": 0, "Vectors": [{"Index": 1, "Duration": 250, "Position": 0.25}]}},
            {"StopAllDevices": {"Id": 7}},
        ]),
    );
    let replies = frames[0].as_array().cloned().unwrap_or_default();
    assert_eq!(
        replies[..2],
        [
            json!({"ServerInfo": {"Id": 1, "MaxPingTime": 0, "MessageVersion": 3, "ServerName": "RustyFunPlayer"}}),
            json!({"DeviceList": {"Id": 2, "Devices": [
                {"DeviceIndex": 0, "DeviceMessageTimingGap": 0, "DeviceName": "RustyFunPlayer L0", "DeviceMessages": {
                    "LinearCmd": [{"ActuatorType": "Position", "FeatureDescriptor": "L0", "StepCount": 9999}],
                    "ScalarCmd": [{"ActuatorType": "Position", "FeatureDescriptor": "L0", "StepCount": 9999}],
                    "StopDeviceCmd": {},
                }},
                {"DeviceIndex": 1, "DeviceMessageTimingGap": 0, "DeviceName": "RustyFunPlayer V0", "DeviceMessages": {
                    "ScalarCmd": [{"ActuatorType": "Vibrate", "FeatureDescriptor": "V0", "StepCount": 9999}],
                    "StopDeviceCmd": {},
                }},
            ]}}),
        ]
    );
    assert_eq!(
        replies[2..5],
        [
            json!({"Ok": {"Id": 3}}),
            json!({"Ok": {"Id": 4}}),
            replies[4].clone()
        ]
    );
    assert_eq!(replies[4]["Error"]["ErrorCode"], 4);
    assert_eq!(replies[5]["Error"]["ErrorCode"], 4);
    assert_eq!(session.client.as_deref(), Some("A program"));
    assert_eq!(
        sink.take(),
        [
            ("L0".into(), 0.25, 0.25),
            ("V0".into(), 0.5, 0.0),
            ("L0".into(), 0.25, 0.0),
            ("V0".into(), 0.0, 0.0)
        ]
    );

    let (mut session, sink) = open(&["L0", "V1"]);
    let frames = exchange(
        &mut session,
        json!([
            {"RequestServerInfo": {"Id": 1, "ClientName": "Old", "MessageVersion": 2}},
            {"RequestDeviceList": {"Id": 2}},
            {"VibrateCmd": {"Id": 3, "DeviceIndex": 1, "Speeds": [{"Index": 0, "Speed": 0.75}]}},
        ]),
    );
    assert_eq!(
        frames[0][1],
        json!({"DeviceList": {"Id": 2, "Devices": [
            {"DeviceIndex": 0, "DeviceName": "RustyFunPlayer L0", "DeviceMessages": {
                "LinearCmd": {"FeatureCount": 1, "StepCount": [9999]}, "StopDeviceCmd": {}}},
            {"DeviceIndex": 1, "DeviceName": "RustyFunPlayer V1", "DeviceMessages": {
                "VibrateCmd": {"FeatureCount": 1, "StepCount": [9999]}, "StopDeviceCmd": {}}},
        ]}})
    );
    assert_eq!(sink.take(), [("V1".into(), 0.75, 0.0)]);
}

#[test]
fn programs_introduce_themselves_first_with_a_known_version() {
    let (mut session, sink) = open(&["L0"]);
    let codes = |frames: Vec<Value>| frames[0][0]["Error"]["ErrorCode"].clone();
    assert_eq!(
        codes(exchange(
            &mut session,
            json!([{"RequestDeviceList": {"Id": 1}}])
        )),
        1
    );
    assert_eq!(
        codes(exchange(
            &mut session,
            json!([{"RequestServerInfo": {"Id": 2, "ProtocolVersionMajor": 5}}])
        )),
        1
    );
    assert_eq!(
        codes(exchange(
            &mut session,
            json!([{"RequestServerInfo": {"Id": 3, "MessageVersion": 0}}])
        )),
        1
    );
    let replies = exchange(&mut session, json!({"Ping": {"Id": 4}}));
    assert_eq!(replies[0][0]["Error"]["ErrorCode"], 3);
    assert_eq!(
        exchange(
            &mut session,
            json!([{"RequestServerInfo": {"Id": 5, "MessageVersion": 1}}, {"Bogus": {"Id": 6}}])
        )[0][1]["Error"]["ErrorCode"],
        3
    );
    // A program that leaves before introducing itself stops nothing.
    let (unintroduced, sink_of_unintroduced) = open(&["L0"]);
    unintroduced.stop_all();
    assert!(sink_of_unintroduced.take().is_empty());
    session.stop_all();
    assert_eq!(sink.take(), [("L0".into(), 0.5, 0.0)]);
}

#[tokio::test]
async fn programs_connect_over_websocket_and_leaving_stops_their_devices()
-> Result<(), Box<dyn std::error::Error>> {
    let sink = Arc::new(Recorder::new(&["L0", "V0"]));
    let relay =
        IntifaceRelay::start_with(0, sink.axes.clone(), sink.clone(), refuse(), |_| false).await?;
    let mut clients = relay.subscribe();
    let (mut socket, _) = connect_async(format!("ws://127.0.0.1:{}", relay.port())).await?;
    let mut send = async |message: Value| -> Result<Value, Box<dyn std::error::Error>> {
        socket
            .send(Message::Text(message.to_string().into()))
            .await?;
        let reply = tokio::time::timeout(Duration::from_secs(5), socket.next()).await?;
        match reply {
            Some(Ok(Message::Text(text))) => Ok(serde_json::from_str(&text)?),
            other => Err(format!("unexpected {other:?}").into()),
        }
    };
    let reply =
        send(json!([{"RequestServerInfo": {"Id": 1, "ClientName": "Test", "MessageVersion": 3}}]))
            .await?;
    assert_eq!(reply[0]["ServerInfo"]["ServerName"], "RustyFunPlayer");
    let reply = send(json!([{"ScalarCmd": {"Id": 2, "DeviceIndex": 1, "Scalars": [{"Index": 0, "Scalar": 1.0, "ActuatorType": "Vibrate"}]}}])).await?;
    assert_eq!(reply, json!([{"Ok": {"Id": 2}}]));
    tokio::time::timeout(
        Duration::from_secs(5),
        clients.wait_for(|clients| *clients == ["Test"]),
    )
    .await??;
    drop(send);
    socket.close(None).await?;
    tokio::time::timeout(Duration::from_secs(5), clients.wait_for(Vec::is_empty)).await??;
    assert_eq!(
        sink.take(),
        [
            ("V0".into(), 1.0, 0.0),
            ("L0".into(), 0.5, 0.0),
            ("V0".into(), 0.0, 0.0)
        ]
    );

    let taken = IntifaceRelay::start(relay.port(), Vec::new(), sink, refuse())
        .await
        .err();
    assert!(matches!(taken, Some(RelayError::InUse(port)) if port == relay.port()));
    Ok(())
}

/// RustyFunPlayer's own Intiface output, pointed at its relay, would feed
/// its motion back into the axes.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn this_process_cannot_connect_to_its_own_relay() -> Result<(), Box<dyn std::error::Error>> {
    let sink = Arc::new(Recorder::new(&["L0"]));
    let relay = IntifaceRelay::start(0, sink.axes.clone(), sink.clone(), refuse()).await?;
    for host in ["127.0.0.1", "localhost"] {
        let (mut socket, _) = connect_async(format!("ws://{host}:{}", relay.port())).await?;
        for message in [
            json!([{"RequestServerInfo": {"Id": 1, "ClientName": "RustyFunPlayer", "MessageVersion": 3}}]),
            json!([{"LinearCmd": {"Id": 2, "DeviceIndex": 0, "Vectors": [{"Index": 0, "Duration": 0, "Position": 1.0}]}}]),
        ] {
            socket
                .send(Message::Text(message.to_string().into()))
                .await?;
            let reply = tokio::time::timeout(Duration::from_secs(5), socket.next()).await?;
            let Some(Ok(Message::Text(text))) = reply else {
                return Err(format!("unexpected {reply:?}").into());
            };
            let reply: Value = serde_json::from_str(&text)?;
            assert_eq!(reply[0]["Error"]["ErrorCode"], 1, "{host}: {reply}");
        }
    }
    assert!(sink.take().is_empty());
    assert!(relay.subscribe().borrow().is_empty());

    // A socket counts while this process holds it, and no longer once closed,
    // even while the process holds others.
    let _other = std::net::TcpListener::bind("127.0.0.1:0")?;
    let peer = std::net::TcpListener::bind("127.0.0.1:0")?;
    let address = peer.local_addr()?;
    assert!(from_this_process(address));
    drop(peer);
    assert!(!from_this_process(address));
    Ok(())
}

/// Browsers let any web page open a WebSocket to a loopback port, so a page
/// connects only once its origin is admitted.
#[tokio::test]
async fn web_pages_connect_only_once_admitted() -> Result<(), Box<dyn std::error::Error>> {
    let sink = Arc::new(Recorder::new(&["L0"]));
    let answers = Answers::admitting("https://allowed.example");
    let relay =
        IntifaceRelay::start_with(0, sink.axes.clone(), sink, answers.clone(), |_| false).await?;
    let open = async |origin: &str| {
        let mut request = format!("ws://127.0.0.1:{}", relay.port()).into_client_request()?;
        request
            .headers_mut()
            .insert("Origin", HeaderValue::from_str(origin)?);
        Ok::<_, Box<dyn std::error::Error>>(connect_async(request).await.is_ok())
    };
    assert!(open("https://allowed.example").await?);
    assert!(!open("https://other.example").await?);
    assert!(!open("null").await?);
    // Pages on this computer and browser extensions are not asked about.
    assert!(open("http://localhost:3000").await?);
    assert!(open("chrome-extension://abcdef").await?);
    assert_eq!(
        answers.asked(),
        ["https://allowed.example", "https://other.example"]
    );
    Ok(())
}
