use std::io;

use tokio::net::TcpListener;

use super::*;
use crate::test_support::HttpRequest;

struct Reply {
    request: &'static str,
    body: &'static str,
}

async fn serve(listener: TcpListener, answers: Vec<Reply>, key: bool) -> io::Result<()> {
    for answer in answers {
        let mut request = HttpRequest::accept(&listener).await?;
        assert_eq!(request.line(), answer.request);
        assert_eq!(request.head.contains("apikey: laboratory-key\r\n"), key);
        assert!(!request.line().contains("laboratory-key"));
        if request.line().starts_with("POST") {
            let document = request.json_body().await?;
            assert_eq!(document["variables"]["id"], "10");
            assert!(
                document["query"]
                    .as_str()
                    .is_some_and(|query| query.contains("findScene(id: $id)"))
            );
        }
        request.reply("200 OK", answer.body).await?;
    }
    Ok(())
}

#[tokio::test]
async fn stash_uses_graphql_id_and_keeps_auth_on_its_endpoint()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let base = Url::parse(&format!("http://{}/", listener.local_addr()?))?;
    let worker = tokio::spawn(serve(
        listener,
        vec![
            Reply {
                request: "POST /graphql HTTP/1.1",
                body: r#"{"data":{"findScene":{"id":"10","title":null,"files":[{"path":"/test/media.mp4"}],"paths":{"funscript":"/scene/10/funscript"}}}}"#,
            },
            Reply {
                request: "GET /scene/10/funscript HTTP/1.1",
                body: r#"{"actions":[{"at":0,"pos":25},{"at":1000,"pos":75}]}"#,
            },
        ],
        true,
    ));
    let library = Library::new(base.as_str(), Some("laboratory-key"))?;
    let cancel = CancellationToken::new();
    let no_port = Url::parse("http://127.0.0.1/scene/10/stream")?;
    assert!(library.stash_scene(&no_port, &cancel).await?.is_none());
    let scene = library
        .stash_scene(&base.join("scene/10/stream")?, &cancel)
        .await?
        .ok_or(LibraryError::Response)?;
    assert_eq!(scene.id, 10);
    assert_eq!(scene.primary_path.as_deref(), Some("/test/media.mp4"));
    assert!(scene.title.is_empty());
    assert!(matches!(
        library
            .fetch_script(Url::parse("https://elsewhere.invalid/funscript")?, &cancel)
            .await,
        Err(LibraryError::ScriptEndpoint)
    ));
    let script = library
        .fetch_script(scene.funscript.ok_or(LibraryError::Response)?, &cancel)
        .await?;
    assert!(script.starts_with(b"{\"actions\":"));
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn xbvr_resolves_the_current_file_and_selected_script_metadata()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let base = Url::parse(&format!("http://{}/", listener.local_addr()?))?;
    let worker = tokio::spawn(serve(
        listener,
        vec![
            Reply {
                request: "GET /api/files/file/21 HTTP/1.1",
                body: r#"{"id":21,"scene_id":9,"path":"/movies/selected.mp4","filename":"selected.mp4","type":"video"}"#,
            },
            Reply {
                request: "GET /api/scene/9 HTTP/1.1",
                body: r#"{"file":[{"id":12,"scene_id":9,"path":"/movies/other.mp4","filename":"other.mp4","type":"video"},{"id":21,"scene_id":9,"path":"/movies/selected.mp4","filename":"selected.mp4","type":"video"},{"id":33,"scene_id":9,"path":"/movies/selected.twist.funscript","filename":"selected.twist.funscript","type":"script","is_selected_script":true}]}"#,
            },
        ],
        false,
    ));
    let library = Library::new(base.as_str(), None)?;
    let cancel = CancellationToken::new();
    let scene = library
        .xbvr_scene(&base.join("api/dms/file/21")?, &cancel)
        .await?
        .ok_or(LibraryError::Response)?;
    assert_eq!(scene.video.filename, "selected.mp4");
    assert_eq!(scene.scripts.len(), 1);
    assert!(scene.scripts[0].selected);
    assert_eq!(
        library.xbvr_script_url(scene.scripts[0].id),
        base.join("api/dms/file/33")?
    );
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn differently_named_network_hosts_do_not_share_a_library()
-> Result<(), Box<dyn std::error::Error>> {
    let configured = Library::new("http://library.example.test:9999/", None)?;
    let other = Url::parse("http://media.example.test:9999/scene/10/stream")?;
    let native = Url::parse("http://library.example.test:9999/scene/10/stream")?;
    let cancel = CancellationToken::new();
    assert!(!loopback(&other));
    assert!(!configured.matches(&other, &cancel).await);
    assert!(configured.matches(&native, &cancel).await);
    assert!(loopback(&Url::parse("http://127.0.0.1:9999")?));
    assert!(loopback(&Url::parse("http://[::1]:9999")?));
    Ok(())
}

#[test]
fn stash_stream_formats_follow_the_server_routes() -> Result<(), url::ParseError> {
    let base = Url::parse("http://127.0.0.1:9999/scene/10/")?;
    for name in [
        "stream",
        "stream.mp4",
        "stream.webm",
        "stream.mkv",
        "stream.m3u8",
        "stream.mpd",
    ] {
        assert_eq!(stash::scene_id(&base.join(name)?, "/"), Some(10));
    }
    for name in ["streams", "stream.invalid", "funscript"] {
        assert_eq!(stash::scene_id(&base.join(name)?, "/"), None);
    }
    Ok(())
}

#[test]
fn stash_ui_route_identifies_blob_backed_media_only_on_the_scene_page()
-> Result<(), url::ParseError> {
    let base = Url::parse("http://127.0.0.1:9999/library/")?;
    for route in ["scenes/10", "scenes/10/?autoplay=true"] {
        assert_eq!(stash::scene_id(&base.join(route)?, "/library/"), Some(10));
    }
    for route in ["scenes/10/edit", "scenes/10/20", "scenes/not-a-scene"] {
        assert_eq!(stash::scene_id(&base.join(route)?, "/library/"), None);
    }
    assert_eq!(
        stash::scene_id(&base.join("/other/scenes/10")?, "/library/"),
        None
    );
    Ok(())
}

#[tokio::test]
async fn a_reverse_proxy_mount_cannot_admit_a_different_mount()
-> Result<(), Box<dyn std::error::Error>> {
    let client = Library::new("http://127.0.0.1:9999/library-a", Some("laboratory-key"))?;
    let own = Url::parse("http://127.0.0.1:9999/library-a/scene/10/stream")?;
    let other = Url::parse("http://127.0.0.1:9999/library-ab/scene/10/funscript")?;
    let cancel = CancellationToken::new();
    assert!(client.matches(&own, &cancel).await);
    assert!(!client.matches(&other, &cancel).await);
    assert!(matches!(
        client.fetch_script(other, &cancel).await,
        Err(LibraryError::ScriptEndpoint)
    ));
    Ok(())
}

#[test]
fn mounted_library_uses_ids_from_the_route_after_its_mount() -> Result<(), url::ParseError> {
    let stash_mount = "/scene/10/stream/";
    let movie = Url::parse("http://localhost/scene/10/stream/scene/20/stream.webm")?;
    assert_eq!(stash::scene_id(&movie, stash_mount), Some(20));

    let xbvr_mount = "/api/dms/file/10/";
    let movie = Url::parse("http://localhost/api/dms/file/10/api/dms/file/20")?;
    assert_eq!(xbvr::ids(&movie, xbvr_mount), Some((None, 20)));
    Ok(())
}

#[test]
fn faptap_watch_pages_name_their_video() -> Result<(), url::ParseError> {
    for page in [
        "https://faptap.net/v/1853130548482936834",
        "https://www.faptap.net/v/1853130548482936834/",
        "https://faptap.net/watch/1853130548482936834",
        "https://faptap.net/v/1853130548482936834?playlist=7&index=2",
    ] {
        assert_eq!(
            faptap::video_id(&Url::parse(page)?),
            Some(1_853_130_548_482_936_834)
        );
    }
    for page in [
        "https://faptap.net/api/stream?s=token",
        "https://faptap.net/v/1853130548482936834/edit",
        "https://faptap.net/f/1853130548482936834",
        "https://faptap.net.example/v/10",
        "https://example.com/v/10",
        "ftp://faptap.net/v/10",
    ] {
        assert_eq!(faptap::video_id(&Url::parse(page)?), None);
    }
    Ok(())
}

#[tokio::test]
async fn faptap_resolves_the_script_on_its_asset_route() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let base = Url::parse(&format!("http://{}/", listener.local_addr()?))?;
    let worker = tokio::spawn(async move {
        let request = HttpRequest::accept(&listener).await?;
        assert_eq!(request.line(), "GET /api/videos/77 HTTP/1.1");
        assert!(!request.head.contains("cookie:"));
        request
            .reply(
                "200 OK",
                r#"{"ci_environment":"production","data":{"id":"77","name":"Clip","script":{"url":"scripts/78.csv","total_actions":3}}}"#,
            )
            .await?;
        // FapTap hands out its script cookie on a page visit.
        let request = HttpRequest::accept(&listener).await?;
        assert_eq!(request.line(), "HEAD /v/77 HTTP/1.1");
        request
            .reply_with(
                "200 OK",
                "Set-Cookie: theme=dark; Path=/\r\nSet-Cookie: track_token=abc=; Path=/; Max-Age=3600\r\n",
                "",
            )
            .await?;
        let request = HttpRequest::accept(&listener).await?;
        assert_eq!(request.line(), "GET /api/assets/scripts/78.csv HTTP/1.1");
        assert!(request.head.contains("cookie: track_token=abc=\r\n"));
        request.reply("200 OK", "0,0\n500,100\n\n1000,50\n").await
    });
    let mut library = Library::new(base.as_str(), None)?;
    let cancel = CancellationToken::new();
    let video = library
        .faptap_video(&Url::parse("https://faptap.net/v/77")?, &cancel)
        .await?
        .ok_or(LibraryError::Response)?;
    assert_eq!((video.id, video.name.as_str()), (77, "Clip"));
    let script = video.script.ok_or(LibraryError::Response)?;
    assert_eq!(script, base.join("api/assets/scripts/78.csv")?);
    library.faptap_visit(video.id, &cancel).await?;
    let bytes = library.fetch_script(script, &cancel).await?;
    let text = faptap::csv_funscript(&rfp_core::script::decode_text(&bytes));
    let script = rfp_core::script::read_funscript(&text, &[rfp_core::axis::AxisId::STROKE])?;
    let rfp_core::script::Script::Single(resource) = script else {
        return Err("a CSV script has one axis".into());
    };
    let keyframes = resource.keyframes.ok_or(LibraryError::Response)?;
    assert_eq!(keyframes.len(), 3);
    worker.await??;
    Ok(())
}

#[test]
fn faptap_csv_skips_lines_that_are_not_actions() {
    let text = faptap::csv_funscript("\u{feff}at,pos\r\n10,20\r\nbroken\r\n30, 40\r\nNaN,1\r\n");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).ok(),
        Some(
            serde_json::json!({"actions": [{"at": 10.0, "pos": 20.0}, {"at": 30.0, "pos": 40.0}]})
        )
    );
}
