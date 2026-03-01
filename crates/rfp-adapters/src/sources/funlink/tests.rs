use std::{error::Error, time::Duration};

use http_body_util::Full;
use hyper::{Request, StatusCode, body::Bytes, header};
use hyper_util::client::legacy::connect::HttpConnector;

use super::*;
use crate::http::{HttpClient, HttpError};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn announcement(id: &str) -> Announcement {
    Announcement {
        id: id.into(),
        session: "f3a91c0e5b7d".into(),
        name: "FapLand".into(),
        version: Some("0.6.31".into()),
        icon: None,
        services: vec![Service {
            protocol: OFS_PROTOCOL.into(),
            endpoint: "ws://127.0.0.1:8080/ofs".into(),
            features: vec!["fapland-native".into()],
        }],
        ext: Default::default(),
    }
}

async fn hub() -> std::io::Result<Hub> {
    Hub::start(
        HubInfo {
            id: "hub".into(),
            name: "RustyFunPlayer".into(),
            version: Some("0.1.0".into()),
        },
        vec![OFS_PROTOCOL.into()],
        &[0],
    )
    .await
}

async fn changed(peers: &mut tokio::sync::watch::Receiver<Vec<Peer>>) -> Vec<Peer> {
    tokio::time::timeout(Duration::from_secs(5), peers.changed())
        .await
        .ok();
    peers.borrow_and_update().clone()
}

async fn raw(port: u16, host: &str, origin: Option<&str>, body: &str) -> Result<Bytes, HttpError> {
    let client: HttpClient<Full<Bytes>, HttpConnector> = HttpClient::http();
    let mut request = Request::post(format!("http://127.0.0.1:{port}/funlink/v1/announce"))
        .header(header::HOST, host)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(origin) = origin {
        request = request.header(header::ORIGIN, origin);
    }
    let request = request
        .body(Full::new(Bytes::from(body.to_owned())))
        .map_err(|_| HttpError::Timeout)?;
    client.send(request, MAX_BODY, Duration::from_secs(5)).await
}

#[test]
fn the_port_range_yields_to_a_valid_override() {
    assert_eq!(ports_from(None), (37420..37430).collect::<Vec<_>>());
    assert_eq!(ports_from(Some("40000")), vec![40000]);
    assert_eq!(ports_from(Some("0")).len(), 10);
    assert_eq!(ports_from(Some("nope")).len(), 10);
}

#[test]
fn validation_names_the_first_broken_rule() {
    assert_eq!(announcement("install").validate(), Ok(()));
    let mut remote = announcement("install");
    remote.services[0].endpoint = "ws://192.168.1.2:8080/ofs".into();
    assert_eq!(
        remote.validate(),
        Err("services[0].endpoint must use a loopback host such as 127.0.0.1".into())
    );
    let mut named = announcement("install");
    named.services[0].endpoint = "ws://localhost:8080/ofs".into();
    assert!(named.validate().is_err());
    let mut ipv6 = announcement("install");
    ipv6.services[0].endpoint = "ws://[::1]:8080/ofs".into();
    assert_eq!(ipv6.validate(), Ok(()));
    let mut id = announcement("in stall");
    assert!(id.validate().is_err());
    id = announcement("install");
    id.session = "short".into();
    assert!(id.validate().is_err());
    let mut icon = announcement("install");
    icon.icon = Some("data:image/jpeg;base64,AAAA".into());
    assert_eq!(
        icon.validate(),
        Err("icon must be a data:image/png;base64 URI".into())
    );
    icon.icon = Some(png_icon(128, 128));
    assert_eq!(icon.validate(), Ok(()));
    // A tiny file can still claim a huge image; the header is checked first.
    icon.icon = Some(png_icon(100_000, 100_000));
    assert_eq!(
        icon.validate(),
        Err("icon must be at most 512 pixels wide and high".into())
    );
    icon.icon = Some("data:image/png;base64,iVBORw0KGgo=".into());
    assert!(icon.validate().is_err());
    let mut scheme = announcement("install");
    scheme.services[0].endpoint = "http://127.0.0.1:8080/ofs".into();
    assert_eq!(
        scheme.validate(),
        Err("services[0].endpoint must use ws or wss for ofs-ws".into())
    );
    for protocol in [OFS_EXTENDED_PROTOCOL, OFS_FAPLAND_PROTOCOL] {
        let mut extended = announcement("install");
        extended.services[0].protocol = protocol.into();
        extended.services[0].features.clear();
        assert_eq!(extended.validate(), Ok(()));
        extended.services[0].endpoint = "http://127.0.0.1:8080/ofs".into();
        assert_eq!(
            extended.validate(),
            Err(format!(
                "services[0].endpoint must use ws or wss for {protocol}"
            ))
        );
    }
    for (protocol, endpoint, wanted) in [
        (EDI_PROTOCOL, "ws://127.0.0.1:5000/", "http"),
        (VLC_PROTOCOL, "ws://127.0.0.1:8080/", "http"),
        (TCODE_TCP_PROTOCOL, "udp://127.0.0.1:8000", "tcp"),
        (TCODE_UDP_PROTOCOL, "tcp://127.0.0.1:8000", "udp"),
        ("whirligig-tcp", "udp://127.0.0.1:2000", "tcp"),
    ] {
        let mut wrong = announcement("install");
        wrong.services[0].protocol = protocol.into();
        wrong.services[0].endpoint = endpoint.into();
        wrong.services[0].features.clear();
        assert_eq!(
            wrong.validate(),
            Err(format!(
                "services[0].endpoint must use {wanted} for {protocol}"
            ))
        );
    }
    let mut empty = announcement("install");
    empty.services.clear();
    assert!(empty.validate().is_err());
}

/// A data URI holding only a PNG signature and header of the given size.
fn png_icon(width: u32, height: u32) -> String {
    use base64::Engine;
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend(width.to_be_bytes());
    png.extend(height.to_be_bytes());
    png.extend([8, 6, 0, 0, 0]);
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

#[test]
fn replies_from_newer_hubs_still_parse() -> TestResult {
    let reply: HubReply = serde_json::from_str(
        r#"{"hub":{"id":"h","name":"Hub"},"supported":[],"state":"paused","later":1}"#,
    )?;
    assert_eq!(reply.state, PeerState::Unknown);
    Ok(())
}

#[test]
fn unknown_fields_are_ignored() -> TestResult {
    let parsed: Announcement = serde_json::from_str(
        r#"{"id":"a","session":"abcdefgh","name":"A","future":1,
            "services":[{"protocol":"x-new","endpoint":"tcp://127.0.0.1:1","later":true}]}"#,
    )?;
    assert_eq!(parsed.validate(), Ok(()));
    Ok(())
}

#[tokio::test]
async fn announcements_publish_peers_and_bye_removes_them() -> TestResult {
    let hub = hub().await?;
    let mut peers = hub.subscribe();
    let announcer = Announcer::default();
    let first = announcement("install");
    let reply = announcer
        .announce(hub.port(), &first)
        .await
        .ok_or("no reply")?;
    assert_eq!(reply.hub.name, "RustyFunPlayer");
    assert_eq!(reply.supported, vec![OFS_PROTOCOL.to_owned()]);
    assert_eq!(reply.state, PeerState::Available);
    let live = changed(&mut peers).await;
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].announcement, first);

    hub.set_state(None, "install", Some(PeerState::Connected));
    tokio::time::sleep(Duration::from_millis(250)).await;
    let reply = announcer
        .announce(hub.port(), &first)
        .await
        .ok_or("no reply")?;
    assert_eq!(reply.state, PeerState::Connected);

    // A bye for another session leaves the peer in place.
    let mut other = first.clone();
    other.session = "0123456789".into();
    announcer.bye(hub.port(), &other).await;
    assert_eq!(hub.subscribe().borrow().len(), 1);
    announcer.bye(hub.port(), &first).await;
    assert!(changed(&mut peers).await.is_empty());
    Ok(())
}

#[tokio::test]
async fn peers_without_a_supported_protocol_are_unsupported() -> TestResult {
    let hub = hub().await?;
    let mut game = announcement("game");
    game.services[0].protocol = EDI_PROTOCOL.into();
    game.services[0].endpoint = "http://127.0.0.1:5000/".into();
    let reply = Announcer::default()
        .announce(hub.port(), &game)
        .await
        .ok_or("no reply")?;
    assert_eq!(reply.state, PeerState::Unsupported);
    Ok(())
}

/// A hub that knows the extension under one name supports both, and a peer
/// that announces only one of them is usable.
#[tokio::test]
async fn extended_ofs_peers_are_available_under_either_name() -> TestResult {
    let hub = Hub::start(
        HubInfo {
            id: "hub".into(),
            name: "RustyFunPlayer".into(),
            version: None,
        },
        vec![
            OFS_PROTOCOL.into(),
            OFS_EXTENDED_PROTOCOL.into(),
            OFS_FAPLAND_PROTOCOL.into(),
        ],
        &[0],
    )
    .await?;
    for protocol in [OFS_EXTENDED_PROTOCOL, OFS_FAPLAND_PROTOCOL] {
        let mut peer = announcement(protocol);
        peer.services[0].protocol = protocol.into();
        peer.services[0].features.clear();
        let reply = Announcer::default()
            .announce(hub.port(), &peer)
            .await
            .ok_or("no reply")?;
        assert_eq!(reply.state, PeerState::Available);
        assert!(reply.supported.iter().any(|name| name == protocol));
    }
    Ok(())
}

#[tokio::test]
async fn rapid_announcements_are_rate_limited() -> TestResult {
    let hub = hub().await?;
    let announcer = Announcer::default();
    let first = announcement("install");
    assert!(announcer.announce(hub.port(), &first).await.is_some());
    assert!(announcer.announce(hub.port(), &first).await.is_none());
    Ok(())
}

#[tokio::test]
async fn browsers_and_foreign_hosts_are_refused() -> TestResult {
    let hub = hub().await?;
    let port = hub.port();
    let body = serde_json::to_string(&announcement("install"))?;
    let forbidden = |result: Result<Bytes, HttpError>| {
        matches!(result, Err(HttpError::Status(StatusCode::FORBIDDEN)))
    };
    assert!(forbidden(
        raw(
            port,
            &format!("127.0.0.1:{port}"),
            Some("https://example.com"),
            &body
        )
        .await
    ));
    assert!(forbidden(
        raw(port, &format!("evil.example:{port}"), None, &body).await
    ));
    assert!(forbidden(raw(port, "127.0.0.1:1", None, &body).await));
    assert!(
        raw(port, &format!("localhost:{port}"), None, &body)
            .await
            .is_ok()
    );
    assert!(hub.subscribe().borrow().len() == 1);
    Ok(())
}

#[tokio::test]
async fn invalid_records_are_rejected() -> TestResult {
    let hub = hub().await?;
    let port = hub.port();
    let host = format!("127.0.0.1:{port}");
    let mut remote = announcement("install");
    remote.services[0].endpoint = "ws://10.0.0.1:8080/ofs".into();
    let result = raw(port, &host, None, &serde_json::to_string(&remote)?).await;
    assert!(matches!(
        result,
        Err(HttpError::Status(StatusCode::BAD_REQUEST))
    ));
    let result = raw(port, &host, None, "{").await;
    assert!(matches!(
        result,
        Err(HttpError::Status(StatusCode::BAD_REQUEST))
    ));
    assert!(hub.subscribe().borrow().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_second_hub_takes_the_next_free_port() -> TestResult {
    let first = hub().await?;
    let range = [first.port(), 0];
    let second = Hub::start(
        HubInfo {
            id: "second".into(),
            name: "Second".into(),
            version: None,
        },
        Vec::new(),
        &range,
    )
    .await?;
    assert_ne!(second.port(), first.port());
    Ok(())
}

#[test]
fn loopback_names_reach_the_same_endpoint() {
    assert!(same_endpoint(
        "ws://localhost:8080/ofs",
        "ws://127.0.0.1:8080/ofs"
    ));
    assert!(same_endpoint(
        "ws://localhost:8080/ofs",
        "ws://[::1]:8080/ofs"
    ));
    assert!(!same_endpoint(
        "ws://[::1]:8080/ofs",
        "ws://127.0.0.1:8080/ofs"
    ));
    assert!(!same_endpoint(
        "ws://127.0.0.1:8081/ofs",
        "ws://127.0.0.1:8080/ofs"
    ));
    assert!(!same_endpoint(
        "wss://127.0.0.1:8080/ofs",
        "ws://127.0.0.1:8080/ofs"
    ));
    assert!(!same_endpoint(
        "ws://127.0.0.1:8080/other",
        "ws://127.0.0.1:8080/ofs"
    ));
    assert!(!same_endpoint(
        "ws://10.0.0.2:8080/ofs",
        "ws://127.0.0.1:8080/ofs"
    ));
}

#[test]
fn every_peer_of_one_game_folder_shares_its_id() -> TestResult {
    let folder = tempfile::tempdir()?;
    let real = folder.path().join("Castle");
    std::fs::create_dir_all(&real)?;
    std::os::unix::fs::symlink(&real, folder.path().join("Linked"))?;
    assert_eq!(
        edi_game_id(&real),
        edi_game_id(&folder.path().join("Linked"))
    );
    let id = edi_game_id(std::path::Path::new("/games/Castle"));
    assert_eq!(id, edi_game_id(std::path::Path::new("/games/Castle")));
    assert_ne!(id, edi_game_id(std::path::Path::new("/games/Other")));
    assert!(id.starts_with("edi-") && id.len() == 20);
    Ok(())
}

#[tokio::test]
async fn a_restarted_peer_does_not_inherit_its_old_state() -> TestResult {
    let hub = hub().await?;
    let announcer = Announcer::default();
    let first = announcement("install");
    announcer
        .announce(hub.port(), &first)
        .await
        .ok_or("no reply")?;
    hub.set_state(None, "install", Some(PeerState::Dismissed));
    tokio::time::sleep(Duration::from_millis(250)).await;
    let mut restarted = first.clone();
    restarted.session = "0123456789".into();
    let reply = announcer
        .announce(hub.port(), &restarted)
        .await
        .ok_or("no reply")?;
    assert_eq!(reply.state, PeerState::Available);
    Ok(())
}

#[test]
fn never_ask_answers_apply_over_a_managed_list() -> TestResult {
    let never = |id: &str| NeverAsk {
        id: id.into(),
        name: id.to_uppercase(),
        address: None,
    };
    let managed = [never("fapland"), never("castle")];
    let mut changes = NeverAskChanges::default();
    // The profile already supplies it, and one answer is kept once.
    changes.add(never("fapland"), &managed);
    assert!(changes.added.is_empty());
    changes.add(never("other"), &managed);
    changes.add(never("other"), &managed);
    assert_eq!(changes.added.len(), 1);
    changes.remove("castle", &managed);
    changes.remove("castle", &managed);
    assert_eq!(changes.removed, ["castle"]);
    assert_eq!(changes.apply(&managed), [never("fapland"), never("other")]);
    // Added in the app and removed again: the profile may still supply it.
    changes.remove("other", &managed);
    assert!(changes.removed.iter().all(|id| id != "other"));
    // Asked never again after removing a managed entry, then removed again:
    // it stays removed.
    changes.add(never("castle"), &managed);
    assert_eq!(changes.apply(&managed), managed);
    changes.remove("castle", &managed);
    assert_eq!(changes.apply(&managed), [never("fapland")]);
    // Two instances answer one after the other; both answers stay.
    let folder = tempfile::tempdir()?;
    let path = NeverAskChanges::path(&folder.path().join("settings.json"));
    NeverAskChanges::update(&path, |changes| changes.add(never("a"), &managed))?;
    NeverAskChanges::update(&path, |changes| changes.add(never("b"), &managed))?;
    assert_eq!(
        NeverAskChanges::load(&path).apply(&managed),
        [never("fapland"), never("castle"), never("a"), never("b")]
    );
    Ok(())
}

#[test]
fn answers_about_a_peer_on_the_local_network_keep_its_address() -> TestResult {
    let local = NeverAsk {
        id: "sr6".into(),
        name: "SR6".into(),
        address: None,
    };
    let remote = NeverAsk {
        address: Some("192.168.1.20".parse()?),
        ..local.clone()
    };
    assert_eq!(remote.key(), "sr6@192.168.1.20");
    assert_eq!(local.key(), "sr6");
    // Saved files without an address stay valid and keep none.
    let saved: NeverAsk = serde_json::from_str(r#"{"id":"sr6","name":"SR6"}"#)?;
    assert_eq!(saved, local);
    assert_eq!(
        serde_json::to_value(&local)?,
        serde_json::json!({"id": "sr6", "name": "SR6"})
    );
    assert_eq!(serde_json::to_value(&remote)?["address"], "192.168.1.20");
    // One app on two machines is answered separately.
    let managed = [local.clone()];
    let mut changes = NeverAskChanges::default();
    changes.add(remote.clone(), &managed);
    assert_eq!(changes.apply(&managed), [local.clone(), remote.clone()]);
    changes.remove("sr6", &managed);
    assert_eq!(changes.apply(&managed), [remote]);
    Ok(())
}

/// A hub listening on the local network on free ports, so tests neither
/// need 5353 and 37420 nor hear real peers.
async fn lan_hub() -> Result<(Hub, LanPorts), Box<dyn Error + Send + Sync>> {
    let hub = hub().await?;
    assert!(!hub.lan_running());
    let ports = hub.start_lan(LanOptions {
        hosts: Vec::new(),
        beacon_port: 0,
        mdns_port: 0,
    })?;
    assert!(hub.lan_running());
    Ok((hub, ports))
}

/// A peer's socket on 127.0.0.1.
async fn peer_socket() -> std::io::Result<tokio::net::UdpSocket> {
    tokio::net::UdpSocket::bind("127.0.0.1:0").await
}

fn beacon(record: &Announcement) -> Vec<u8> {
    let mut value = serde_json::to_value(record).unwrap_or_default();
    value["funlink"] = 1.into();
    value["type"] = "announce".into();
    serde_json::to_vec(&value).unwrap_or_default()
}

fn lan_announcement(id: &str) -> Announcement {
    Announcement {
        id: id.into(),
        session: "f3a91c0e5b7d".into(),
        name: "SR6".into(),
        version: None,
        icon: None,
        services: vec![Service {
            protocol: TCODE_UDP_PROTOCOL.into(),
            endpoint: "udp://0.0.0.0:8000".into(),
            features: Vec::new(),
        }],
        ext: Default::default(),
    }
}

/// The peers until `test` holds for them, or the last ones after a while.
async fn until(
    peers: &mut tokio::sync::watch::Receiver<Vec<Peer>>,
    test: impl Fn(&[Peer]) -> bool,
) -> Vec<Peer> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let live = peers.borrow_and_update().clone();
        if test(&live) {
            return live;
        }
        if tokio::time::timeout_at(deadline, peers.changed())
            .await
            .is_err()
        {
            return live;
        }
    }
}

fn lan_peer<'a>(peers: &'a [Peer], id: &str) -> Option<&'a Peer> {
    peers
        .iter()
        .find(|peer| peer.announcement.id == id && peer.address.is_some())
}

#[tokio::test]
async fn a_beacon_announcement_is_heard_with_its_source_as_host() -> TestResult {
    let (hub, ports) = lan_hub().await?;
    let mut peers = hub.subscribe();
    let socket = peer_socket().await?;
    let mut record = lan_announcement("lan-beacon");
    record
        .ext
        .insert("org.example".into(), serde_json::json!({"a": 1}));
    socket
        .send_to(&beacon(&record), ("127.0.0.1", ports.beacon))
        .await?;
    let live = until(&mut peers, |live| lan_peer(live, "lan-beacon").is_some()).await;
    let peer = lan_peer(&live, "lan-beacon").ok_or("not heard")?;
    assert_eq!(peer.address, Some("127.0.0.1".parse()?));
    assert_eq!(
        peer.announcement.services[0].endpoint,
        "udp://127.0.0.1:8000"
    );
    assert_eq!(peer.announcement.ext["org.example"]["a"], 1);
    // The hub answers with a status to the announcing socket.
    let mut buffer = [0; 2048];
    let (length, _) =
        tokio::time::timeout(Duration::from_secs(5), socket.recv_from(&mut buffer)).await??;
    let status: serde_json::Value = serde_json::from_slice(&buffer[..length])?;
    assert_eq!(status["type"], "status");
    assert_eq!(status["id"], "lan-beacon");
    assert_eq!(status["session"], "f3a91c0e5b7d");
    assert_eq!(status["hub"]["name"], "RustyFunPlayer");
    assert_eq!(status["state"], "unsupported");
    // The owner's state reaches the peer by address and ID.
    hub.set_state(
        Some("127.0.0.1".parse()?),
        "lan-beacon",
        Some(PeerState::Dismissed),
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    socket
        .send_to(&beacon(&record), ("127.0.0.1", ports.beacon))
        .await?;
    let (length, _) =
        tokio::time::timeout(Duration::from_secs(5), socket.recv_from(&mut buffer)).await??;
    let status: serde_json::Value = serde_json::from_slice(&buffer[..length])?;
    assert_eq!(status["state"], "dismissed");
    // A bye from the same address and session removes it.
    let bye = serde_json::json!({"funlink": 1, "type": "bye", "id": "lan-beacon", "session": "f3a91c0e5b7d"});
    socket
        .send_to(&serde_json::to_vec(&bye)?, ("127.0.0.1", ports.beacon))
        .await?;
    let live = until(&mut peers, |live| lan_peer(live, "lan-beacon").is_none()).await;
    assert!(lan_peer(&live, "lan-beacon").is_none());
    Ok(())
}

#[tokio::test]
async fn an_mdns_response_is_heard_and_its_goodbye_removes_it() -> TestResult {
    let (hub, ports) = lan_hub().await?;
    let mut peers = hub.subscribe();
    let socket = peer_socket().await?;
    let txt = [
        "v=1",
        "id=lan-mdns",
        "s=f3a91c0e5b7d",
        "n=Player",
        "ver=2.0",
        "p0=ofs-ws ws://0.0.0.0:8080/ofs",
        "f0=fapland-native",
        "p1=mpv-ipc unix://127.0.0.1/run/mpv.sock",
    ];
    let response = lan::mdns_response("Player f3a91c0e", &txt, 15);
    socket.send_to(&response, ("127.0.0.1", ports.mdns)).await?;
    let live = until(&mut peers, |live| lan_peer(live, "lan-mdns").is_some()).await;
    let peer = lan_peer(&live, "lan-mdns").ok_or("not heard")?;
    assert_eq!(peer.announcement.name, "Player");
    assert_eq!(peer.announcement.version.as_deref(), Some("2.0"));
    // The unix socket names a file of the other machine and is dropped.
    assert_eq!(peer.announcement.services.len(), 1);
    assert_eq!(
        peer.announcement.services[0].endpoint,
        "ws://127.0.0.1:8080/ofs"
    );
    assert_eq!(peer.announcement.services[0].features, ["fapland-native"]);
    let goodbye = lan::mdns_response("Player f3a91c0e", &txt, 0);
    socket.send_to(&goodbye, ("127.0.0.1", ports.mdns)).await?;
    let live = until(&mut peers, |live| lan_peer(live, "lan-mdns").is_none()).await;
    assert!(lan_peer(&live, "lan-mdns").is_none());
    Ok(())
}

#[tokio::test]
async fn both_transports_make_one_entry_that_keeps_the_beacon_ext() -> TestResult {
    let (hub, ports) = lan_hub().await?;
    let mut peers = hub.subscribe();
    let socket = peer_socket().await?;
    let mut record = lan_announcement("lan-both");
    record
        .ext
        .insert("org.example".into(), serde_json::json!(true));
    socket
        .send_to(&beacon(&record), ("127.0.0.1", ports.beacon))
        .await?;
    until(&mut peers, |live| lan_peer(live, "lan-both").is_some()).await;
    let txt = [
        "v=1",
        "id=lan-both",
        "s=f3a91c0e5b7d",
        "n=SR6 renamed",
        "p0=tcode-udp udp://0.0.0.0:8000",
    ];
    socket
        .send_to(
            &lan::mdns_response("SR6 f3a91c0e", &txt, 15),
            ("127.0.0.1", ports.mdns),
        )
        .await?;
    let live = until(&mut peers, |live| {
        lan_peer(live, "lan-both").is_some_and(|peer| peer.announcement.name == "SR6 renamed")
    })
    .await;
    let entries: Vec<&Peer> = live
        .iter()
        .filter(|peer| peer.announcement.id == "lan-both")
        .collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].announcement.name, "SR6 renamed");
    assert_eq!(entries[0].announcement.ext["org.example"], true);
    Ok(())
}

// Needs 127.0.0.2, which macOS has only with an alias on lo0.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn records_closer_than_the_gap_and_beyond_the_caps_are_ignored() -> TestResult {
    let (hub, ports) = lan_hub().await?;
    let mut peers = hub.subscribe();
    let socket = peer_socket().await?;
    let first = lan_announcement("lan-gap");
    socket
        .send_to(&beacon(&first), ("127.0.0.1", ports.beacon))
        .await?;
    until(&mut peers, |live| lan_peer(live, "lan-gap").is_some()).await;
    let mut renamed = first.clone();
    renamed.name = "Too soon".into();
    socket
        .send_to(&beacon(&renamed), ("127.0.0.1", ports.beacon))
        .await?;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let live = hub.subscribe().borrow().clone();
    assert_eq!(
        lan_peer(&live, "lan-gap").map(|peer| peer.announcement.name.as_str()),
        Some("SR6")
    );
    // One address keeps at most eight entries.
    for index in 0..10 {
        let record = lan_announcement(&format!("lan-cap-{index}"));
        socket
            .send_to(&beacon(&record), ("127.0.0.1", ports.beacon))
            .await?;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let live = hub.subscribe().borrow().clone();
    assert_eq!(live.iter().filter(|peer| peer.address.is_some()).count(), 8);
    // All addresses together keep at most 64 entries.
    for host in 2..11 {
        let socket = tokio::net::UdpSocket::bind(format!("127.0.0.{host}:0")).await?;
        for index in 0..8 {
            let record = lan_announcement(&format!("lan-total-{host}-{index}"));
            socket
                .send_to(&beacon(&record), ("127.0.0.1", ports.beacon))
                .await?;
        }
    }
    until(&mut peers, |live| {
        live.iter().filter(|peer| peer.address.is_some()).count() >= 64
    })
    .await;
    // Wait for any entry beyond the cap.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        hub.subscribe()
            .borrow()
            .iter()
            .filter(|peer| peer.address.is_some())
            .count(),
        64
    );
    // Stopping forgets the local network.
    hub.stop_lan();
    assert!(!hub.lan_running());
    assert!(
        hub.subscribe()
            .borrow()
            .iter()
            .all(|peer| peer.address.is_none())
    );
    Ok(())
}

#[tokio::test]
async fn invalid_beacon_records_are_ignored() -> TestResult {
    let (hub, ports) = lan_hub().await?;
    let socket = peer_socket().await?;
    let mut serial = lan_announcement("lan-serial");
    serial.services[0] = Service {
        protocol: TCODE_SERIAL_PROTOCOL.into(),
        endpoint: "serial://127.0.0.1/dev/ttyUSB0".into(),
        features: Vec::new(),
    };
    socket
        .send_to(&beacon(&serial), ("127.0.0.1", ports.beacon))
        .await?;
    let mut blank = lan_announcement("lan-blank");
    blank.name = " ".into();
    socket
        .send_to(&beacon(&blank), ("127.0.0.1", ports.beacon))
        .await?;
    let mut large = lan_announcement("lan-large");
    large.ext.insert("pad".into(), "x".repeat(1200).into());
    socket
        .send_to(&beacon(&large), ("127.0.0.1", ports.beacon))
        .await?;
    // A valid record sent last shows the others were read and dropped.
    socket
        .send_to(
            &beacon(&lan_announcement("lan-valid")),
            ("127.0.0.1", ports.beacon),
        )
        .await?;
    let mut peers = hub.subscribe();
    let live = until(&mut peers, |live| lan_peer(live, "lan-valid").is_some()).await;
    assert!(lan_peer(&live, "lan-valid").is_some());
    assert_eq!(live.iter().filter(|peer| peer.address.is_some()).count(), 1);
    // None of them got a status.
    let mut buffer = [0; 2048];
    let (length, _) =
        tokio::time::timeout(Duration::from_secs(5), socket.recv_from(&mut buffer)).await??;
    let status: serde_json::Value = serde_json::from_slice(&buffer[..length])?;
    assert_eq!(status["id"], "lan-valid");
    Ok(())
}

#[tokio::test]
async fn a_lan_record_of_a_loopback_peer_is_ignored() -> TestResult {
    let (hub, ports) = lan_hub().await?;
    let mut peers = hub.subscribe();
    let announcer = Announcer::default();
    let local = announcement("twin");
    announcer
        .announce(hub.port(), &local)
        .await
        .ok_or("no reply")?;
    let socket = peer_socket().await?;
    let mut twin = lan_announcement("twin");
    twin.session = local.session.clone();
    socket
        .send_to(&beacon(&twin), ("127.0.0.1", ports.beacon))
        .await?;
    // Another ID from the same address is heard.
    let mut other = lan_announcement("other");
    other.session = local.session.clone();
    socket
        .send_to(&beacon(&other), ("127.0.0.1", ports.beacon))
        .await?;
    let live = until(&mut peers, |live| lan_peer(live, "other").is_some()).await;
    assert!(lan_peer(&live, "twin").is_none());
    assert_eq!(
        live.iter()
            .filter(|peer| peer.announcement.id == "twin")
            .count(),
        1
    );
    Ok(())
}

/// A peer on two networks, such as Wi-Fi and Ethernet, is heard from both
/// addresses: the same launch from the second one only keeps the first entry
/// alive, while a new launch there is its own entry. A bye naming the session
/// removes the launch from either address. Only Linux routes all of
/// 127.0.0.0/8 to loopback without setup.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn one_launch_heard_from_two_addresses_is_one_entry() -> TestResult {
    let (hub, ports) = lan_hub().await?;
    let mut peers = hub.subscribe();
    let first = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
    let second = tokio::net::UdpSocket::bind("127.0.0.2:0").await?;
    let record = lan_announcement("lan-alias");
    first
        .send_to(&beacon(&record), ("127.0.0.1", ports.beacon))
        .await?;
    until(&mut peers, |live| lan_peer(live, "lan-alias").is_some()).await;
    second
        .send_to(&beacon(&record), ("127.0.0.1", ports.beacon))
        .await?;
    // A marker sent after it from the same socket shows it was handled.
    second
        .send_to(
            &beacon(&lan_announcement("lan-marker")),
            ("127.0.0.1", ports.beacon),
        )
        .await?;
    let live = until(&mut peers, |live| lan_peer(live, "lan-marker").is_some()).await;
    assert!(lan_peer(&live, "lan-marker").is_some());
    let entries: Vec<&Peer> = live
        .iter()
        .filter(|peer| peer.announcement.id == "lan-alias")
        .collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].address, Some("127.0.0.1".parse()?));
    // The second address's bye for that launch removes the first entry.
    let bye = serde_json::json!({
        "funlink": 1,
        "type": "bye",
        "id": "lan-alias",
        "session": record.session,
    });
    second
        .send_to(&serde_json::to_vec(&bye)?, ("127.0.0.1", ports.beacon))
        .await?;
    let live = until(&mut peers, |live| lan_peer(live, "lan-alias").is_none()).await;
    assert!(lan_peer(&live, "lan-alias").is_none());
    // A new launch from the second address is heard there.
    tokio::time::sleep(Duration::from_millis(250)).await;
    let mut relaunched = record.clone();
    relaunched.session = "0a1b2c3d4e5f".into();
    second
        .send_to(&beacon(&relaunched), ("127.0.0.1", ports.beacon))
        .await?;
    let live = until(&mut peers, |live| lan_peer(live, "lan-alias").is_some()).await;
    let peer = lan_peer(&live, "lan-alias").ok_or("relaunch not heard")?;
    assert_eq!(peer.address, Some("127.0.0.2".parse()?));
    assert_eq!(peer.announcement.session, "0a1b2c3d4e5f");
    Ok(())
}

#[tokio::test]
async fn a_query_reaches_the_configured_hosts() -> TestResult {
    // The peer listens on the beacon port of 127.0.0.1, which takes
    // unicast datagrams before the hub's socket on every address.
    let peer = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::DGRAM,
        Some(socket2::Protocol::UDP),
    )?;
    peer.set_reuse_address(true)?;
    #[cfg(unix)]
    peer.set_reuse_port(true)?;
    peer.set_nonblocking(true)?;
    peer.bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into())?;
    let peer = tokio::net::UdpSocket::from_std(peer.into())?;
    let port = peer.local_addr()?.port();
    let hub = hub().await?;
    let ports = hub.start_lan(LanOptions {
        hosts: vec![std::net::SocketAddr::from(([127, 0, 0, 1], port))],
        beacon_port: port,
        mdns_port: 0,
    })?;
    let mut buffer = [0; 2048];
    let (length, from) =
        tokio::time::timeout(Duration::from_secs(5), peer.recv_from(&mut buffer)).await??;
    let query: serde_json::Value = serde_json::from_slice(&buffer[..length])?;
    assert_eq!(query, serde_json::json!({"funlink": 1, "type": "query"}));
    assert_eq!(from.port(), ports.sender);
    // Searching again asks at once, before the next query is due 6 seconds
    // after the start.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    while peer.try_recv_from(&mut buffer).is_ok() {}
    hub.search();
    tokio::time::timeout(Duration::from_secs(2), peer.recv_from(&mut buffer)).await??;
    // The answer to the query reaches the hub at the query's source.
    peer.send_to(&beacon(&lan_announcement("lan-answer")), from)
        .await?;
    let mut peers = hub.subscribe();
    let live = until(&mut peers, |live| lan_peer(live, "lan-answer").is_some()).await;
    assert!(lan_peer(&live, "lan-answer").is_some());
    Ok(())
}

/// Holds the stroke axis still in the middle of its range.
struct Still;

impl crate::outputs::tcode_worker::FixedOutputState for Still {
    type Error = std::io::Error;

    fn value(&self, _: rfp_core::axis::AxisId) -> std::io::Result<f64> {
        Ok(0.5)
    }

    fn range(&self, _: rfp_core::axis::AxisId) -> (f64, f64) {
        (0.0, 1.0)
    }

    fn enabled(&self, axis: rfp_core::axis::AxisId) -> bool {
        axis == rfp_core::axis::AxisId::STROKE
    }

    fn publish(&self, _: rfp_core::tcode::input::Gesture<'_>) -> std::io::Result<()> {
        Ok(())
    }

    fn parse_input_integer(&self, value: &str) -> std::io::Result<i32> {
        value
            .parse()
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    fn update_settings(&self) -> rfp_core::output::FixedOutputSettings {
        rfp_core::output::FixedOutputSettings {
            offload_elapsed_time: true,
            send_dirty_values_only: true,
            additional_elapsed_ms: 0.0,
        }
    }

    fn output_symbols(&self) -> std::sync::Arc<rfp_core::number::culture::NumberSymbols> {
        std::sync::Arc::default()
    }
}

impl crate::outputs::tcode_worker::OutputWorkerState for Still {
    fn synchronize(&self) -> std::io::Result<()> {
        Ok(())
    }

    fn pacing(&self) -> crate::outputs::tcode_worker::OutputPacing {
        crate::outputs::tcode_worker::OutputPacing::default()
    }
}

/// A TCode device on the local network announces UDP over the beacon and
/// TCP over DNS-SD with the unspecified host. The hub hears both with the
/// device's address and port, and a TCode output connected to what it heard
/// reaches the device: the path the app's offer card takes.
#[tokio::test]
async fn a_tcode_device_heard_on_the_local_network_receives_tcode() -> TestResult {
    use crate::outputs::{
        tcode_worker::OutputWorker, tcp_output::TcpOutputConnector, udp::UdpConnection,
    };
    use rfp_core::{axis::AxisId, tcode::TCode};
    use tokio::io::AsyncBufReadExt;

    let (hub, ports) = lan_hub().await?;
    let mut peers = hub.subscribe();
    let udp_device = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
    let tcp_device = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let mut udp_record = lan_announcement("sr6-udp");
    udp_record.services[0].endpoint = format!("udp://0.0.0.0:{}", udp_device.local_addr()?.port());
    udp_device
        .send_to(&beacon(&udp_record), ("127.0.0.1", ports.beacon))
        .await?;
    let tcp_endpoint = format!(
        "p0=tcode-tcp tcp://0.0.0.0:{}",
        tcp_device.local_addr()?.port()
    );
    let txt = [
        "v=1",
        "id=sr6-tcp",
        "s=f3a91c0e5b7d",
        "n=SR6",
        &tcp_endpoint,
    ];
    udp_device
        .send_to(
            &lan::mdns_response("SR6 f3a91c0e", &txt, 15),
            ("127.0.0.1", ports.mdns),
        )
        .await?;
    let live = until(&mut peers, |live| {
        lan_peer(live, "sr6-udp").is_some() && lan_peer(live, "sr6-tcp").is_some()
    })
    .await;
    let socket = |id: &str| {
        let service = &lan_peer(&live, id)?.announcement.services[0];
        endpoint_socket(&service.endpoint).map(|socket| (service.protocol.clone(), socket))
    };
    let (protocol, (host, port)) = socket("sr6-udp").ok_or("no UDP device")?;
    assert_eq!(protocol, TCODE_UDP_PROTOCOL);
    assert_eq!(
        (host.as_str(), port),
        ("127.0.0.1", udp_device.local_addr()?.port())
    );
    let connection = UdpConnection::connect(&format!("{host}:{port}")).await?;
    let udp = OutputWorker::start_udp(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        std::sync::Arc::new(Still),
    )?;
    let mut datagram = [0; 256];
    let length = loop {
        let (length, from) =
            tokio::time::timeout(Duration::from_secs(5), udp_device.recv_from(&mut datagram))
                .await??;
        // The hub's status to the beacon arrives on the same socket.
        if from.port() != ports.sender {
            break length;
        }
    };
    assert_eq!(&datagram[..length], b"L05000\n");
    udp.shutdown()?;

    let (protocol, (host, port)) = socket("sr6-tcp").ok_or("no TCP device")?;
    assert_eq!(protocol, TCODE_TCP_PROTOCOL);
    assert_eq!(
        (host.as_str(), port),
        ("127.0.0.1", tcp_device.local_addr()?.port())
    );
    let connection = TcpOutputConnector::default()
        .connect(format!("{host}:{port}"), Some(Duration::from_secs(5)))
        .await?;
    let (peer, _) = tokio::time::timeout(Duration::from_secs(5), tcp_device.accept()).await??;
    let tcp = OutputWorker::start_tcp(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        std::sync::Arc::new(Still),
    )?;
    let mut line = String::new();
    tokio::time::timeout(
        Duration::from_secs(5),
        tokio::io::BufReader::new(peer).read_line(&mut line),
    )
    .await??;
    assert_eq!(line, "L05000\n");
    tcp.shutdown()?;
    Ok(())
}

#[test]
fn entered_hosts_are_addresses_with_an_optional_port() {
    let port = LAN_PORT;
    assert_eq!(
        lan_host(" 192.168.2.40 ", port),
        Some(std::net::SocketAddr::from(([192, 168, 2, 40], port)))
    );
    assert_eq!(
        lan_host("192.168.2.40:40000", port),
        Some(std::net::SocketAddr::from(([192, 168, 2, 40], 40000)))
    );
    assert_eq!(
        lan_host("[fd00::7]", port).map(|address| address.to_string()),
        Some("[fd00::7]:37420".into())
    );
    assert_eq!(
        lan_host("[fd00::7]:9", port).map(|address| address.port()),
        Some(9)
    );
    assert_eq!(lan_host("tcode.local", port), None);
    assert_eq!(LanOptions::new(&["10.0.0.7", "nope"]).hosts.len(), 1);
}

// Needs 127.0.0.2, which macOS has only with an alias on lo0.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_loopback_announce_replaces_the_network_entry_of_its_launch() -> TestResult {
    let (hub, ports) = lan_hub().await?;
    let mut peers = hub.subscribe();
    let socket = peer_socket().await?;
    let local = announcement("twin-later");
    let mut same = lan_announcement("twin-later");
    same.session = local.session.clone();
    socket
        .send_to(&beacon(&same), ("127.0.0.1", ports.beacon))
        .await?;
    // Another launch of the same app elsewhere is another peer.
    let other = tokio::net::UdpSocket::bind("127.0.0.2:0").await?;
    let mut relaunch = lan_announcement("twin-later");
    relaunch.session = "0a1b2c3d4e5f".into();
    other
        .send_to(&beacon(&relaunch), ("127.0.0.1", ports.beacon))
        .await?;
    until(&mut peers, |live| {
        live.iter()
            .filter(|peer| peer.announcement.id == "twin-later")
            .count()
            == 2
    })
    .await;
    Announcer::default()
        .announce(hub.port(), &local)
        .await
        .ok_or("no reply")?;
    let live = until(&mut peers, |live| {
        live.iter().any(|peer| peer.address.is_none())
    })
    .await;
    let mut kept: Vec<_> = live
        .iter()
        .filter(|peer| peer.announcement.id == "twin-later")
        .map(|peer| (peer.address, peer.announcement.session.as_str()))
        .collect();
    kept.sort();
    assert_eq!(
        kept,
        [
            (None, local.session.as_str()),
            (Some("127.0.0.2".parse()?), "0a1b2c3d4e5f")
        ]
    );
    Ok(())
}

#[tokio::test]
async fn the_hub_keeps_at_most_64_local_peers_but_still_hears_them() -> TestResult {
    let hub = hub().await?;
    let announcer = Announcer::default();
    for index in 0..64 {
        announcer
            .announce(hub.port(), &announcement(&format!("cap-{index}")))
            .await
            .ok_or("no reply")?;
    }
    assert!(
        announcer
            .announce(hub.port(), &announcement("cap-64"))
            .await
            .is_none()
    );
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(
        announcer
            .announce(hub.port(), &announcement("cap-0"))
            .await
            .is_some()
    );
    assert_eq!(hub.subscribe().borrow().len(), 64);
    Ok(())
}

#[tokio::test]
async fn a_quiet_peer_is_forgotten() -> TestResult {
    let hub = hub().await?;
    let mut peers = hub.subscribe();
    Announcer::default()
        .announce(hub.port(), &announcement("quiet"))
        .await
        .ok_or("no reply")?;
    until(&mut peers, |live| !live.is_empty()).await;
    let forgotten = tokio::time::timeout(EXPIRY + Duration::from_secs(5), async {
        while !peers.borrow_and_update().is_empty() {
            if peers.changed().await.is_err() {
                break;
            }
        }
    })
    .await;
    assert!(forgotten.is_ok() && hub.subscribe().borrow().is_empty());
    Ok(())
}

#[tokio::test]
async fn the_hub_queries_and_hears_the_mdns_group_on_loopback() -> TestResult {
    // A peer on this machine: the mDNS port with reuse, the group joined on
    // the loopback interface.
    let peer = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::DGRAM,
        Some(socket2::Protocol::UDP),
    )?;
    peer.set_reuse_address(true)?;
    #[cfg(unix)]
    peer.set_reuse_port(true)?;
    peer.set_nonblocking(true)?;
    peer.set_multicast_loop_v4(true)?;
    peer.bind(&std::net::SocketAddr::from(([0, 0, 0, 0], 0)).into())?;
    let mdns_port = peer.local_addr()?.as_socket().ok_or("no port")?.port();
    let group = std::net::Ipv4Addr::new(224, 0, 0, 251);
    peer.join_multicast_v4(&group, &std::net::Ipv4Addr::LOCALHOST)?;
    peer.set_multicast_if_v4(&std::net::Ipv4Addr::LOCALHOST)?;
    let peer = tokio::net::UdpSocket::from_std(peer.into())?;
    let hub = hub().await?;
    let mut peers = hub.subscribe();
    hub.start_lan(LanOptions {
        hosts: Vec::new(),
        beacon_port: 0,
        mdns_port,
    })?;
    let mut buffer = [0; 2048];
    let query = loop {
        let (length, _) =
            tokio::time::timeout(Duration::from_secs(5), peer.recv_from(&mut buffer)).await??;
        // The peer's own packets loop back too.
        if buffer[2] & 0x80 == 0 {
            break buffer[..length].to_vec();
        }
    };
    assert!(query.windows(8).any(|label| label == b"_funlink"));
    // A response sent to the group reaches the hub.
    let txt = [
        "v=1",
        "id=lan-group",
        "s=f3a91c0e5b7d",
        "n=Group",
        "p0=tcode-udp udp://0.0.0.0:8000",
    ];
    peer.send_to(
        &lan::mdns_response("Group f3a91c0e", &txt, 15),
        (group, mdns_port),
    )
    .await?;
    let live = until(&mut peers, |live| lan_peer(live, "lan-group").is_some()).await;
    assert!(lan_peer(&live, "lan-group").is_some());
    Ok(())
}
