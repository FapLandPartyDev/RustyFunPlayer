use std::error::Error;

use super::*;

#[tokio::test]
async fn unrelated_and_partial_peers_cannot_consume_the_startup_attempt()
-> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let address = listener.local_addr()?;
    let token = [42; 32];
    let task = tokio::spawn(async move { authenticate(&listener, token).await });
    let mut wrong = TcpStream::connect(address).await?;
    wrong.write_all(&[0; 32]).await?;
    let mut partial = TcpStream::connect(address).await?;
    partial.write_all(&[42]).await?;
    let mut real = TcpStream::connect(address).await?;
    real.write_all(&token).await?;
    let accepted = timeout(Duration::from_secs(2), task).await???;
    assert_eq!(accepted.peer_addr()?, real.local_addr()?);
    let error = timeout(Duration::from_secs(2), partial.read_u8())
        .await?
        .err()
        .ok_or("partial peer remained open")?;
    assert!(matches!(
        error.kind(),
        std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
    ));
    Ok(())
}

#[tokio::test]
async fn stalled_authentication_slots_expire_before_global_startup_timeout()
-> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let address = listener.local_addr()?;
    let token = [73; 32];
    let task = tokio::spawn(async move { authenticate(&listener, token).await });
    let mut stalled = Vec::new();
    for _ in 0..16 {
        let mut peer = TcpStream::connect(address).await?;
        peer.write_all(&[73]).await?;
        stalled.push(peer);
    }
    let mut real = TcpStream::connect(address).await?;
    real.write_all(&token).await?;
    let accepted = timeout(Duration::from_secs(5), task).await???;
    assert_eq!(accepted.peer_addr()?, real.local_addr()?);
    drop(stalled);
    Ok(())
}

#[tokio::test]
async fn cancelling_a_control_request_closes_the_sequential_connection()
-> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let stream = TcpStream::connect(listener.local_addr()?).await?;
    let (mut peer, _) = listener.accept().await?;
    let mut control = RuntimeControl {
        stream: Some(stream),
        next_request: 1,
    };
    {
        let request = control.request("plugin.inspect", Value::Null);
        tokio::pin!(request);
        let frame = tokio::select! {
            result = &mut request => return Err(format!("request completed before peer reply: {result:?}").into()),
            frame = wire::read(&mut peer) => frame?,
        };
        assert!(matches!(frame, Some(Frame::Request { id: 1, .. })));
    }
    assert_eq!(
        timeout(Duration::from_secs(2), peer.read(&mut [0; 1])).await??,
        0
    );
    assert!(matches!(
        control.request("runtime.describe", Value::Null).await,
        Err(HostError::Protocol("runtime control connection is closed"))
    ));
    Ok(())
}

#[tokio::test]
async fn a_slow_plugin_action_does_not_stop_the_helper() -> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let stream = TcpStream::connect(listener.local_addr()?).await?;
    let (mut peer, _) = listener.accept().await?;
    let child = Command::new("sleep").arg("60").kill_on_drop(true).spawn()?;
    let mut host = PluginHost {
        child,
        control: RuntimeControl {
            stream: Some(stream),
            next_request: 1,
        },
        runtime: RuntimeInfo {
            protocol: 1,
            upstream: UPSTREAM.into(),
            framework_version: MIN_RUNTIME.into(),
            architecture: "x64".into(),
            operating_system: "linux".into(),
            capabilities: Vec::new(),
        },
        _application: None,
        notification_lifetime: None,
        shortcut_changes: None,
    };
    let plugin = tokio::spawn(async move {
        let Some(Frame::Request { id, method, .. }) = wire::read(&mut peer).await? else {
            return Err(HostError::Protocol("missing request"));
        };
        // The action runs longer than a control request may take.
        tokio::time::sleep(EXIT_TIMEOUT + Duration::from_millis(500)).await;
        let value = Value::Bool(method == "plugin.action-invoke");
        wire::write(&mut peer, &Frame::Result { id, value }).await?;
        Ok(peer)
    });
    assert!(host.invoke_shortcut("Slow", None).await?);
    let _peer = plugin.await??;
    assert!(host.child.try_wait()?.is_none());
    assert!(host.control.stream.is_some());
    Ok(())
}
