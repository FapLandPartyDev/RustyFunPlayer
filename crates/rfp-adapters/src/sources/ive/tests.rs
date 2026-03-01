use std::collections::BTreeSet;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::mpsc, time::timeout};
use tokio_tungstenite::{
    accept_async, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

use super::{
    scripts::{Candidate, anchors, axis_suffixes, siblings, split_axes, split_label},
    store::{Entry, Store},
    *,
};
use crate::{
    inputs::web_pages::{RefusePages, tests::Answers},
    sources::ofs::{OfsEvent, OfsSession},
};

const PAGE: &str = "https://discuss.eroscripts.com/t/test-video/123456";
const UPLOADS: &str = "https://discuss.eroscripts.com/uploads/short-url";
const VIDEO: &str = "https://www.pornhub.com/view_video.php?viewkey=abc123";
const WAIT: Duration = Duration::from_secs(10);

fn candidate(name: &str, label: &str) -> Candidate {
    Candidate {
        url: format!("{UPLOADS}/{name}.funscript"),
        label: label.into(),
    }
}

fn funscript(position: u64) -> String {
    json!({ "version": "1.0", "actions": [{ "at": 0, "pos": position }, { "at": 500, "pos": 100 - position }] })
        .to_string()
}

#[test]
fn labels_split_at_axis_names_only() {
    let suffixes = axis_suffixes();
    for name in ["twist", "roll", "pitch", "surge", "sway", "vib", "r0", "l1"] {
        assert!(suffixes.contains(&name.to_owned()), "{name}");
    }
    assert_eq!(
        split_label("Test Video.twist.funscript", &suffixes),
        ("Test Video", Some("twist"))
    );
    assert_eq!(
        split_label("Test Video.R2", &suffixes),
        ("Test Video", Some("R2"))
    );
    assert_eq!(split_label("Test Video", &suffixes), ("Test Video", None));
    assert_eq!(split_label("Vol. 2 hard", &suffixes), ("Vol. 2 hard", None));
    assert_eq!(split_label(".twist", &suffixes), (".twist", None));
}

#[test]
fn siblings_share_the_chosen_script_s_video() {
    let suffixes = axis_suffixes();
    let offered = [
        candidate("a", "Test Video"),
        candidate("b", "Test Video.twist"),
        candidate("c", "Test Video (soft)"),
        candidate("d", "test video.ROLL"),
        candidate("e", "Test Video.twist"),
        candidate("f", "Test Video.notes"),
    ];
    let (base, group) = siblings(&offered[1], &offered, &suffixes);
    assert_eq!(base, "Test Video");
    let urls: Vec<&str> = group
        .iter()
        .map(|(_, candidate)| candidate.url.as_str())
        .collect();
    assert_eq!(
        urls,
        [
            format!("{UPLOADS}/b.funscript"),
            format!("{UPLOADS}/a.funscript"),
            format!("{UPLOADS}/d.funscript"),
        ]
    );
    assert_eq!(group[0].0.as_deref(), Some("twist"));
    assert_eq!(group[1].0, None);
    assert_eq!(group[2].0.as_deref(), Some("roll"));
}

#[test]
fn page_links_name_scripts_by_text_or_address() -> Result<(), url::ParseError> {
    let page = url::Url::parse(PAGE)?;
    let html = r#"<a class="attachment" href="/uploads/short-url/x1.funscript">Test Video.twist.funscript</a>
<A HREF='https://cdn.example.test/files/Test%20Video.roll.funscript?dl=1&amp;x=2'><span>download</span></A>
<a href="/t/other/1">Test Video.funscript is linked elsewhere</a>
<a class="attachment" href="/uploads/short-url/x1.funscript">duplicate</a>
<abbr>not a link</abbr><a href="/plain">plain</a>"#;
    let found = anchors(html, Some(&page));
    assert_eq!(
        found,
        [
            Candidate {
                url: format!("{UPLOADS}/x1.funscript"),
                label: "Test Video.twist".into(),
            },
            Candidate {
                url: "https://cdn.example.test/files/Test%20Video.roll.funscript?dl=1&x=2".into(),
                label: "Test Video.roll".into(),
            },
        ]
    );
    Ok(())
}

#[test]
fn single_files_offer_each_of_their_axes() {
    let script = json!({
        "version": "1.0",
        "actions": [{ "at": 0, "pos": 0 }],
        "axes": [
            { "id": "R0", "actions": [{ "at": 0, "pos": 50 }] },
            { "id": "../x", "actions": [] },
            { "actions": [] },
        ],
    });
    let Value::Object(script) = script else {
        unreachable!()
    };
    let names: Vec<String> = split_axes("Video", None, script)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["Video.funscript", "Video.R0.funscript"]);
}

#[test]
fn found_scripts_are_kept_by_address() -> std::io::Result<()> {
    let folder = tempfile::tempdir()?;
    let store = Store::at(Some(folder.path().join("ive")));
    let url = format!("{UPLOADS}/a.funscript");
    assert!(store.load(&url).is_none());
    let mut script = Map::new();
    script.insert("actions".into(), json!([]));
    store.save(&Entry {
        url: url.clone(),
        base: "Video".into(),
        scripts: vec![("Video.twist.funscript".into(), script)],
    });
    let entry = store.load(&url).ok_or(std::io::ErrorKind::NotFound)?;
    assert_eq!(entry.scripts[0].0, "Video.twist.funscript");
    assert!(store.load(&format!("{UPLOADS}/b.funscript")).is_none());
    Ok(())
}

/// A Companion that offers three scripts of one video and loads the one the
/// panel picks. It reports every message it receives.
async fn companion(listener: TcpListener, received: mpsc::UnboundedSender<Value>) {
    let Ok((stream, _)) = listener.accept().await else {
        return;
    };
    let Ok(mut socket) = accept_async(stream).await else {
        return;
    };
    while let Some(Ok(message)) = socket.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        let Ok(message) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let _ = received.send(message.clone());
        let reply = match message["type"].as_str() {
            Some("hello") => vec![json!({ "type": "hello", "version": "2.7.3" })],
            Some("pageVisit") => vec![json!({
                "type": "panel",
                "tabId": message["tabId"],
                "visitId": message["visitId"],
                "spec": { "title": "IVE - EroScripts", "fields": [
                    { "id": "video", "label": "Video", "options": [], "manual": true },
                    { "id": "script", "label": "Script", "manual": true, "fetch": true, "options": [
                        { "value": format!("{UPLOADS}/main.funscript"), "label": "Test Video" },
                        { "value": format!("{UPLOADS}/twist.funscript"), "label": "Test Video.twist" },
                        { "value": format!("{UPLOADS}/roll.funscript"), "label": "Test Video.roll" },
                    ] },
                ] },
            })],
            Some("panelAction") => vec![
                json!({ "type": "scriptLoading", "tabId": message["tabId"], "videoUrl": VIDEO }),
                json!({
                    "type": "scriptLoaded",
                    "videoUrl": VIDEO,
                    "scriptUrl": message["values"]["script"],
                    "actions": [{ "at": 0, "pos": 20 }, { "at": 500, "pos": 80 }],
                    "heatmap": true,
                }),
            ],
            _ => Vec::new(),
        };
        for reply in reply {
            if socket
                .send(Message::Text(reply.to_string().into()))
                .await
                .is_err()
            {
                return;
            }
        }
    }
}

type Writer = futures_util::stream::SplitSink<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>,
    Message,
>;
type Reader = futures_util::stream::SplitStream<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>,
>;

async fn send(writer: &mut Writer, message: Value) -> Result<(), Box<dyn std::error::Error>> {
    Ok(writer
        .send(Message::Text(message.to_string().into()))
        .await?)
}

/// The next message the extension receives.
async fn next(reader: &mut Reader) -> Result<Value, Box<dyn std::error::Error>> {
    loop {
        if let Message::Text(text) = timeout(WAIT, reader.next()).await?.ok_or("closed")?? {
            return Ok(serde_json::from_str(&text)?);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn bridge_relays_ive_and_offers_every_axis() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let fake = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let settings = BridgeSettings {
        extension_port: 0,
        companion_port: fake.local_addr()?.port(),
        feed_port: 0,
    };
    let (received, mut companion_saw) = mpsc::unbounded_channel();
    tokio::spawn(companion(fake, received));
    let bridge = Bridge::start_with(
        settings,
        Store::at(Some(folder.path().into())),
        Arc::new(RefusePages),
    )
    .await?;
    let mut status = bridge.status();

    let extension = opened_by(
        &format!("ws://{}", bridge.extension_address()),
        CHROME_EXTENSIONS[0],
    )?;
    let (extension, _) = connect_async(extension).await?;
    let (mut writer, mut reader) = extension.split();
    let hello = json!({ "type": "hello", "version": "2.7.3", "capabilities": ["page.dom", "page.fetch", "panel"] });
    send(&mut writer, hello).await?;
    assert_eq!(next(&mut reader).await?["type"], "hello");
    timeout(
        WAIT,
        status.wait_for(|status| {
            status.extensions == 1 && status.companion.as_deref() == Some("2.7.3")
        }),
    )
    .await??;

    let (_session, mut events) = OfsSession::connect(&bridge.feed_endpoint()).await?;
    let visit =
        json!({ "type": "pageVisit", "tabId": 7, "visitId": 1, "url": PAGE, "changed": false });
    send(&mut writer, visit).await?;
    assert_eq!(next(&mut reader).await?["type"], "panel");
    // The twist script is picked by mistake; its video's stroke still plays.
    let action = json!({
        "type": "panelAction", "tabId": 7, "visitId": 1, "action": "loadScript",
        "values": { "video": VIDEO, "script": format!("{UPLOADS}/twist.funscript") },
        "content": { "script": funscript(30) },
    });
    send(&mut writer, action).await?;
    let mut loaded = false;
    let mut requests = 0;
    while requests < 4 || !loaded {
        let message = next(&mut reader).await?;
        match message["type"].as_str() {
            Some("pageRequest") => {
                assert!(
                    message["requestId"]
                        .as_str()
                        .is_some_and(|id| id.starts_with("rfp-"))
                );
                let request = &message["request"];
                let body = match request["kind"].as_str() {
                    Some("dom") => concat!(
                        r#"<a class="attachment" href="/uploads/short-url/pitch.funscript">Test Video.pitch.funscript</a>"#,
                        r#"<a class="attachment" href="/uploads/short-url/other.funscript">Other Video.funscript</a>"#,
                    )
                    .to_owned(),
                    _ => match request["path"].as_str().unwrap_or_default() {
                        path if path.ends_with("/main.funscript") => funscript(10),
                        path if path.ends_with("/roll.funscript") => funscript(40),
                        path if path.ends_with("/pitch.funscript") => funscript(50),
                        path => return Err(format!("unexpected download {path}").into()),
                    },
                };
                let answer =
                    json!({ "type": "pageData", "requestId": message["requestId"], "body": body });
                send(&mut writer, answer).await?;
                requests += 1;
            }
            Some("scriptLoaded") => loaded = true,
            _ => {}
        }
    }
    send(
        &mut writer,
        json!({ "type": "play", "timeMs": 1500.0, "resumeDevices": true }),
    )
    .await?;

    let expected: BTreeSet<String> = [
        "Test Video.funscript",
        "Test Video.twist.funscript",
        "Test Video.roll.funscript",
        "Test Video.pitch.funscript",
    ]
    .map(str::to_owned)
    .into();
    let mut scripts = BTreeSet::new();
    let mut path = None;
    let mut source = None;
    let mut playing = false;
    while scripts != expected || !playing {
        match timeout(WAIT, events.recv()).await?.ok_or("feed closed")? {
            OfsEvent::Path(media) => path = Some(media),
            OfsEvent::ScriptSource(url) => source = Some(url),
            OfsEvent::Script { name, contents } => {
                if name == "Test Video.funscript" && contents["actions"][0]["pos"] == 20 {
                    // The Companion's copy until the page's file arrives.
                    continue;
                }
                scripts.insert(name);
            }
            OfsEvent::RemoveScript { name } => {
                scripts.remove(&name);
            }
            OfsEvent::Playing(now) => playing = now,
            _ => {}
        }
    }
    assert_eq!(path.as_deref(), Some(VIDEO));
    // The script the Companion loaded names where the set came from.
    assert_eq!(source, Some(format!("{UPLOADS}/twist.funscript")));

    // The Companion saw everything but the bridge's own requests.
    let mut kinds = Vec::new();
    while kinds.len() < 4 {
        let message = timeout(WAIT, companion_saw.recv()).await?.ok_or("closed")?;
        kinds.push(message["type"].as_str().unwrap_or_default().to_owned());
    }
    assert_eq!(kinds, ["hello", "pageVisit", "panelAction", "play"]);
    assert!(companion_saw.try_recv().is_err());

    // A later load from IVE's library finds the axes without the page.
    let entry = Store::at(Some(folder.path().into()))
        .load(&format!("{UPLOADS}/twist.funscript"))
        .ok_or("not kept")?;
    assert_eq!(entry.scripts.len(), 4);
    drop((writer, reader));
    timeout(WAIT, status.wait_for(|status| status.extensions == 0)).await??;
    bridge.shutdown().await;
    Ok(())
}

/// A handshake a page at `origin` sends.
fn opened_by(
    url: &str,
    origin: &str,
) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request, Box<dyn std::error::Error>>
{
    let mut request = url.into_client_request()?;
    request.headers_mut().insert("Origin", origin.parse()?);
    Ok(request)
}

#[tokio::test]
async fn web_pages_other_than_ive_s_extension_are_asked_about()
-> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let pages = Answers::admitting("https://trusted.example");
    let bridge = Bridge::start_with(
        BridgeSettings {
            extension_port: 0,
            companion_port: 0,
            feed_port: 0,
        },
        Store::at(Some(folder.path().into())),
        pages.clone(),
    )
    .await?;
    let extension = format!("ws://{}", bridge.extension_address());
    let feed = bridge.feed_endpoint();
    let refused = [
        (extension.as_str(), "https://example.com"),
        (extension.as_str(), "http://localhost:3000"),
        (
            extension.as_str(),
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop",
        ),
        (feed.as_str(), "https://example.com"),
        (feed.as_str(), "null"),
    ];
    for (url, origin) in refused {
        let refused = connect_async(opened_by(url, origin)?).await;
        assert!(
            matches!(refused, Err(tokio_tungstenite::tungstenite::Error::Http(ref response)) if response.status() == 403),
            "{url} {origin}: {refused:?}"
        );
    }
    // IVE's extensions pass without asking; Firefox names them by a random
    // ID. With no Companion, the bridge closes them after the handshake.
    for origin in [
        CHROME_EXTENSIONS[1],
        "moz-extension://0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0",
        "https://trusted.example",
    ] {
        connect_async(opened_by(&extension, origin)?).await?;
    }
    connect_async(opened_by(&feed, "https://trusted.example")?).await?;
    // The feed lets pages on this computer in, as the inputs do.
    connect_async(opened_by(&feed, "http://localhost:3000")?).await?;
    assert_eq!(
        pages.asked(),
        [
            "https://example.com",
            "http://localhost:3000",
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop",
            "https://example.com",
            "https://trusted.example",
            "https://trusted.example",
        ]
    );
    bridge.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn extension_is_closed_while_the_companion_is_away() -> Result<(), Box<dyn std::error::Error>>
{
    let away = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let port = away.local_addr()?.port();
    drop(away);
    let folder = tempfile::tempdir()?;
    let bridge = Bridge::start_with(
        BridgeSettings {
            extension_port: 0,
            companion_port: port,
            feed_port: 0,
        },
        Store::at(Some(folder.path().into())),
        Arc::new(RefusePages),
    )
    .await?;
    let (mut extension, _) = connect_async(format!("ws://{}", bridge.extension_address())).await?;
    let ended = timeout(WAIT, extension.next()).await?;
    assert!(matches!(ended, None | Some(Ok(Message::Close(_)) | Err(_))));
    assert_eq!(bridge.status().borrow().extensions, 0);
    bridge.shutdown().await;
    Ok(())
}

/// RustyFunPlayer's OFS source puts each name the feed sends on its axis.
#[test]
fn feed_names_reach_their_axes() -> Result<(), Box<dyn std::error::Error>> {
    use crate::{playback::PlaybackAction, sources::ofs::OfsPlayback};
    let [_, device] = rfp_core::device::presets();
    let definitions = device.active_axes()?;
    let bridge = OfsPlayback::new(
        "ws://127.0.0.1:47278/ofs",
        definitions.iter().map(|(id, axis)| (*id, *axis)),
    );
    let Value::Object(script) = serde_json::from_str(&funscript(10))? else {
        return Err("not an object".into());
    };
    for (name, axis) in [
        ("Test Video.funscript", "L0"),
        ("Test Video.twist.funscript", "R0"),
        ("Test Video.roll.funscript", "R1"),
        ("Test Video.pitch.funscript", "R2"),
        ("Test Video.surge.funscript", "L1"),
        ("Test Video.sway.funscript", "L2"),
        ("Test Video.R2.funscript", "R2"),
    ] {
        let action = bridge.action(
            OfsEvent::Script {
                name: name.into(),
                contents: script.clone(),
            },
            false,
        )?;
        let Some(PlaybackAction::ChangeScripts(assignments)) = action else {
            return Err(format!("{name} was not assigned").into());
        };
        let axes: Vec<String> = assignments.iter().map(|(id, _)| id.to_string()).collect();
        assert_eq!(axes, [axis], "{name}");
        assert!(assignments[0].1.is_some(), "{name}");
    }
    Ok(())
}
