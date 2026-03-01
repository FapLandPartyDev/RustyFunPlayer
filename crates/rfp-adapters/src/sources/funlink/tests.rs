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

    hub.set_state("install", Some(PeerState::Connected));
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
    hub.set_state("install", Some(PeerState::Dismissed));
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
    };
    let managed = [never("fapland"), never("castle")];
    let mut changes = NeverAskChanges::default();
    changes.add(never("other"), &managed);
    changes.remove("castle", &managed);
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
