use super::*;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[test]
fn rounded_linear_commands_stay_inside_range_and_reachable_from_the_origin() -> TestResult {
    assert_eq!(
        bounded_linear_target(0.9, [0.2, 0.8], Some(0.0), 0.5005, 100, 999),
        None
    );
    let limited = bounded_linear_target(0.8, [0.2, 0.8], Some(1.0), 0.2, 500, 999)
        .ok_or("reachable target missing")?;
    assert!((limited * 999.0).ceil() / 999.0 <= 0.5);
    assert!((limited * 999.0).floor() / 999.0 >= 0.2);
    let minimum = bounded_linear_target(0.2, [0.2, 0.8], None, f64::NAN, 50, 999)
        .ok_or("safe lower-range position missing")?;
    assert!((minimum * 999.0).floor() / 999.0 >= 0.2);
    assert_eq!(
        bounded_linear_target(0.6, [0.2, 0.8], None, 0.5, 50, 0),
        None
    );
    assert_eq!(duration_ms(0.0995), Some(100));
    assert_eq!(duration_ms(f64::NAN), None);
    Ok(())
}

#[test]
fn speed_limited_linear_moves_slow_down_instead_of_dropping() -> TestResult {
    // A cap covering less than half the stroke still advances toward the
    // target from the origin, in either direction.
    let upward = bounded_linear_target(0.8, [0.2, 0.8], Some(0.1), 0.2, 1000, 1000)
        .ok_or("upward capped move dropped")?;
    assert!((upward - 0.26).abs() <= 1e-3);
    let downward = bounded_linear_target(0.2, [0.2, 0.8], Some(0.25), 0.7, 1000, 1000)
        .ok_or("downward capped move dropped")?;
    assert!((downward - 0.55).abs() <= 1e-3);
    let near = bounded_linear_target(0.3, [0.2, 0.8], Some(0.1), 0.25, 1000, 1000)
        .ok_or("reachable move dropped")?;
    assert!((near - 0.3).abs() <= 1e-3);
    // An origin outside a narrowed range starts from its nearest bound.
    let narrowed = bounded_linear_target(0.8, [0.5, 0.8], Some(0.5), 0.1, 200, 1000)
        .ok_or("move from outside the range dropped")?;
    assert!((narrowed - 0.53).abs() <= 1e-3);
    Ok(())
}

#[test]
fn only_effective_motion_edits_invalidate_pending_polled_movements() -> TestResult {
    let mapped = AxisId::STROKE;
    let unmapped = "R0".parse()?;
    let mapping = Mapping {
        destination: Destination {
            device_index: 4,
            actuator: Actuator {
                index: 0,
                kind: ActuatorType::Linear,
            },
        },
        device_name: "Open fixture".into(),
        axis: mapped,
        mode: UpdateMode::Polled,
    };
    let mut next = MotionSettings {
        interval: Duration::from_millis(50),
        axes: BTreeMap::new(),
        mappings: vec![mapping],
    };
    let (settings, mut updates) = watch::channel(next.clone());
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let session = Session {
        task: SourceTask::spawn_on(runtime.handle(), |_| async { Ok(()) }),
        scan: mpsc::channel(1).0,
        settings,
        feedback: watch::channel(Feedback::default()).1,
    };

    next.axes.insert(
        unmapped,
        AxisOutputSettings {
            enabled: true,
            minimum: 0.25,
            maximum: 0.75,
        },
    );
    session.set_motion(next.clone());
    assert!(!updates.has_changed()?);

    next.axes.insert(mapped, AxisOutputSettings::default());
    session.set_motion(next.clone());
    assert!(!updates.has_changed()?);

    next.axes.entry(mapped).or_default().minimum = 0.125;
    session.set_motion(next.clone());
    assert!(updates.has_changed()?);
    assert_eq!(updates.borrow_and_update().axis(mapped).minimum, 0.125);

    next.axes.entry(mapped).or_default().enabled = false;
    session.set_motion(next.clone());
    assert!(updates.has_changed()?);
    assert!(!updates.borrow_and_update().axis(mapped).enabled);

    next.axes.entry(mapped).or_default().maximum = 0.625;
    session.set_motion(next.clone());
    assert!(!updates.has_changed()?);

    next.axes.entry(mapped).or_default().enabled = true;
    session.set_motion(next.clone());
    assert!(updates.has_changed()?);
    assert_eq!(updates.borrow_and_update().axis(mapped).maximum, 0.625);

    next.mappings[0].axis = unmapped;
    session.set_motion(next);
    assert!(updates.has_changed()?);
    assert_eq!(updates.borrow_and_update().axis(unmapped).maximum, 0.75);

    Ok(())
}

async fn receive(peer: &mut WebSocketStream<TcpStream>) -> TestResult<Value> {
    Ok(serde_json::from_str(
        peer.next().await.ok_or("unexpected EOF")??.to_text()?,
    )?)
}

async fn reply(peer: &mut WebSocketStream<TcpStream>, value: Value) -> TestResult {
    peer.send(Message::Text(value.to_string().into())).await?;
    Ok(())
}

fn device() -> Value {
    json!({
        "DeviceIndex": 4,
        "DeviceName": "Open fixture",
        "DeviceMessages": {
            "ScalarCmd": [{"ActuatorType": "Vibrate"}, {"ActuatorType": "Oscillate"}],
            "RotateCmd": [{}],
            "LinearCmd": [{"StepCount": 999}]
        }
    })
}

#[tokio::test]
async fn retire_preempts_a_pending_motion_ack_and_stops_only_a_controlled_device() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let uri = endpoint_uri(&format!("ws://{}", listener.local_addr()?))?;
    let cancelled = CancellationToken::new();
    let peer_cancelled = cancelled.clone();
    let peer = tokio::spawn(async move {
        let mut peer = accept_async(listener.accept().await?.0).await?;
        let version = receive(&mut peer).await?;
        assert_eq!(version[0]["RequestServerInfo"]["MessageVersion"], 3);
        reply(
            &mut peer,
            json!([{"ServerInfo": {
                "Id": version[0]["RequestServerInfo"]["Id"],
                "MaxPingTime": 0, "MessageVersion": 3
            }}]),
        )
        .await?;
        let list = receive(&mut peer).await?;
        reply(
            &mut peer,
            json!([{"DeviceList": {
                "Id": list[0]["RequestDeviceList"]["Id"], "Devices": [device()]
            }}]),
        )
        .await?;
        let motion = receive(&mut peer).await?;
        let frames = motion.as_array().ok_or("missing command list")?;
        assert_eq!(frames.len(), 3);
        assert_eq!(
            frames[0]["ScalarCmd"]["Scalars"],
            json!([
                {"Index": 1, "ActuatorType": "Oscillate", "Scalar": 0.375}
            ])
        );
        assert_eq!(
            frames[1]["RotateCmd"]["Rotations"],
            json!([
                {"Index": 0, "Clockwise": false, "Speed": 0.25}
            ])
        );
        assert_eq!(
            frames[2]["LinearCmd"]["Vectors"],
            json!([
                {"Index": 0, "Duration": 100, "Position": 0.375}
            ])
        );
        peer_cancelled.cancel();
        let stop = receive(&mut peer).await?;
        assert_eq!(stop.as_array().ok_or("missing stop list")?.len(), 1);
        assert_eq!(stop[0]["StopDeviceCmd"]["DeviceIndex"], 4);
        reply(
            &mut peer,
            json!([
                {"Ok": {"Id": frames[0]["ScalarCmd"]["Id"]}},
                {"Ok": {"Id": stop[0]["StopDeviceCmd"]["Id"]}}
            ]),
        )
        .await?;
        assert!(matches!(peer.next().await, Some(Ok(Message::Close(_)))));
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    });
    let (reports, _) = watch::channel(Feedback::default());
    let socket =
        WebSocketOutputConnection::connect(uri, TcpOutputConnector::default(), Some(IO_TIMEOUT))
            .await?;
    let mut client = Client::open(socket, reports).await?;
    let registered = client.devices.get(&4).ok_or("missing registered device")?;
    let registration = registered.registration;
    let names = registered.actuators.clone();
    let rows: Vec<_> = names[1..]
        .iter()
        .cloned()
        .map(|actuator| Mapping {
            destination: Destination {
                device_index: 4,
                actuator,
            },
            device_name: "Open fixture".into(),
            axis: AxisId::STROKE,
            mode: UpdateMode::Polled,
        })
        .collect();
    let samples: Vec<_> = rows
        .iter()
        .map(|mapping| Sample {
            mapping,
            value: 0.375,
            duration: 100,
            range: [0.0, 1.0],
            registration,
        })
        .collect();
    client.send_motion(&samples, &cancelled, || false).await?;
    assert!(client.controlled.is_empty());
    client.send_motion(&samples, &cancelled, || true).await?;
    assert!(client.controlled.contains(&4));
    client.retire().await?;
    peer.await??;
    Ok(())
}

#[tokio::test]
async fn a_refused_device_command_does_not_end_the_session() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let uri = endpoint_uri(&format!("ws://{}", listener.local_addr()?))?;
    let peer = tokio::spawn(async move {
        let mut peer = accept_async(listener.accept().await?.0).await?;
        let version = receive(&mut peer).await?;
        // A newer Intiface reports its own spec version and still serves v3.
        reply(
            &mut peer,
            json!([{"ServerInfo": {
                "Id": version[0]["RequestServerInfo"]["Id"],
                "MaxPingTime": 0, "MessageVersion": 4
            }}]),
        )
        .await?;
        let list = receive(&mut peer).await?;
        reply(
            &mut peer,
            json!([{"DeviceList": {
                "Id": list[0]["RequestDeviceList"]["Id"], "Devices": [device()]
            }}]),
        )
        .await?;
        let refused = receive(&mut peer).await?;
        reply(
            &mut peer,
            json!([{"Error": {
                "Id": refused[0]["ScalarCmd"]["Id"],
                "ErrorMessage": "Device busy", "ErrorCode": 4
            }}]),
        )
        .await?;
        let accepted = receive(&mut peer).await?;
        assert_eq!(accepted[0]["ScalarCmd"]["Scalars"][0]["Scalar"], 0.625);
        reply(
            &mut peer,
            json!([{"Ok": {"Id": accepted[0]["ScalarCmd"]["Id"]}}]),
        )
        .await?;
        let stop = receive(&mut peer).await?;
        assert_eq!(stop[0]["StopDeviceCmd"]["DeviceIndex"], 4);
        reply(
            &mut peer,
            json!([{"Ok": {"Id": stop[0]["StopDeviceCmd"]["Id"]}}]),
        )
        .await?;
        assert!(matches!(peer.next().await, Some(Ok(Message::Close(_)))));
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    });
    let (reports, feedback) = watch::channel(Feedback::default());
    let socket =
        WebSocketOutputConnection::connect(uri, TcpOutputConnector::default(), Some(IO_TIMEOUT))
            .await?;
    let mut client = Client::open(socket, reports).await?;
    let registered = client.devices.get(&4).ok_or("missing registered device")?;
    let registration = registered.registration;
    let mapping = Mapping {
        destination: Destination {
            device_index: 4,
            actuator: registered.actuators[0].clone(),
        },
        device_name: "Open fixture".into(),
        axis: AxisId::STROKE,
        mode: UpdateMode::Fixed,
    };
    let sample = |value| Sample {
        mapping: &mapping,
        value,
        duration: 100,
        range: [0.0, 1.0],
        registration,
    };
    let stop = CancellationToken::new();
    client.send_motion(&[sample(0.375)], &stop, || true).await?;
    assert!(client.active.is_empty());
    assert!(client.controlled.contains(&4));
    assert_eq!(feedback.borrow().commands, 0);
    client.send_motion(&[sample(0.625)], &stop, || true).await?;
    assert_eq!(
        client
            .active
            .get(&mapping.destination)
            .map(|sent| sent.value),
        Some(0.625)
    );
    assert_eq!(feedback.borrow().commands, 1);
    // Errors that do not answer a device command still end the session.
    assert!(
        client
            .update(Incoming::Error {
                id: 9999,
                error_message: "Ping timeout".into(),
            })
            .is_err()
    );
    client.retire().await?;
    peer.await??;
    Ok(())
}
