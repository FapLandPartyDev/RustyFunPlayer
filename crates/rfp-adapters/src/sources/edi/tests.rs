use std::{error::Error, path::Path, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use super::*;

async fn request(port: u16, method: &str, path: &str) -> Result<(u16, String), Box<dyn Error>> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    stream
        .write_all(
            format!(
                "{method} {path} HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await?;
    let mut response = String::new();
    timeout(Duration::from_secs(5), stream.read_to_string(&mut response)).await??;
    let status = response
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or("malformed response")?;
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default();
    Ok((status, body))
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)
}

async fn next(events: &mut MediaEvents) -> Result<MediaEvent, Box<dyn Error>> {
    Ok(timeout(Duration::from_secs(5), events.recv())
        .await?
        .ok_or("events ended")?)
}

#[tokio::test]
async fn games_play_scenes_over_http() -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let gallery_folder = folder.path().join("Gallery");
    write(
        &gallery_folder.join("Definitions.csv"),
        "Name,FileName,StartTime,EndTime,Type,Loop\nintro,scene,1000,3000,gallery,true\nhit,scene,0,400,reaction,false\n",
    )?;
    write(
        &gallery_folder.join("scene.funscript"),
        "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":400,\"pos\":100},{\"at\":1000,\"pos\":20},{\"at\":2000,\"pos\":80},{\"at\":3000,\"pos\":20}]}",
    )?;
    write(
        &gallery_folder.join("scene.twist.funscript"),
        "{\"actions\":[{\"at\":1000,\"pos\":0},{\"at\":3000,\"pos\":0}]}",
    )?;
    let gallery = Arc::new(Gallery::load(&gallery_folder)?);
    let (session, mut events) = EdiSession::start(
        gallery,
        EdiOptions {
            port: 0,
            variant: None,
            cache: folder.path().join("cache"),
            catalog: None,
        },
    )
    .await?;
    let client = session.client();
    let port = client.status().port;

    assert_eq!(
        request(port, "POST", "/Edi/Play/INTRO?seek=2500").await?.0,
        200
    );
    let MediaEvent::InternalItemChanged { path, .. } = next(&mut events).await? else {
        return Err("missing scene scripts".into());
    };
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("intro.funscript")
    );
    assert!(path.with_extension("twist.funscript").is_file());
    assert_eq!(
        next(&mut events).await?,
        MediaEvent::Duration(TimeSpan::from_seconds(2.0)?)
    );
    let MediaEvent::Position { time, force_seek } = next(&mut events).await? else {
        return Err("missing seek".into());
    };
    assert!(force_seek && (time.seconds() - 0.5).abs() < 0.05);
    assert_eq!(next(&mut events).await?, MediaEvent::Playing(true));
    let mut updates = client.subscribe();
    let status = timeout(
        Duration::from_secs(5),
        updates.wait_for(|status| status.scene.is_some()),
    )
    .await??
    .clone();
    assert_eq!(status.scene.as_deref(), Some("intro"));
    assert_eq!(
        status.last_request.as_deref(),
        Some("Play INTRO at 2500 ms")
    );

    // Routes ignore case, accept GET and tolerate a trailing slash.
    assert_eq!(request(port, "GET", "/edi/play/hit/").await?.0, 200);
    assert!(matches!(
        next(&mut events).await?,
        MediaEvent::InternalItemChanged { .. }
    ));
    assert_eq!(
        request(port, "POST", "/Edi/Pause?untilResume=true")
            .await?
            .0,
        200
    );
    assert_eq!(
        request(port, "POST", "/Edi/Resume?AtCurrentTime=yes")
            .await?
            .0,
        400
    );
    assert_eq!(request(port, "POST", "/Edi/Intensity/150").await?.0, 400);
    assert_eq!(request(port, "POST", "/Edi/Intensity/50").await?.0, 200);
    assert_eq!(request(port, "PUT", "/Edi/Stop").await?.0, 405);
    assert_eq!(request(port, "POST", "/Edi/Nothing").await?.0, 404);
    assert_eq!(request(port, "POST", "/Edi/Play/missing").await?.0, 200);
    assert_eq!(client.status().unknown.as_deref(), Some("missing"));

    let (status, body) = request(port, "GET", "/Edi/Definitions").await?;
    assert_eq!(status, 200);
    let definitions: serde_json::Value = serde_json::from_str(&body)?;
    assert_eq!(definitions[0]["name"], "intro");
    assert_eq!(definitions[0]["duration"], 2000);
    assert_eq!(definitions[1]["type"], "reaction");
    assert_eq!(definitions[1]["loop"], false);

    session.shutdown().await?;
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn listed_assets_are_served_only_from_inside_the_gallery() -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let gallery_folder = folder.path().join("Gallery");
    let script = "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":1000,\"pos\":100}]}";
    write(
        &gallery_folder.join("Definitions.csv"),
        "Name,FileName,StartTime,EndTime,Type,Loop\nintro,scene,0,1000,gallery,true\n",
    )?;
    write(&gallery_folder.join("handy1/scene.funscript"), script)?;
    write(&folder.path().join("secret.txt"), "outside")?;
    std::os::unix::fs::symlink(
        folder.path().join("secret.txt"),
        gallery_folder.join("leak.txt"),
    )?;
    std::os::unix::fs::symlink(
        gallery_folder.join("handy1/scene.funscript"),
        gallery_folder.join("alias.funscript"),
    )?;
    let gallery = Arc::new(Gallery::load(&gallery_folder)?);
    let (session, _events) = EdiSession::start(
        gallery,
        EdiOptions {
            port: 0,
            variant: None,
            cache: folder.path().join("cache"),
            catalog: None,
        },
    )
    .await?;
    let port = session.client().status().port;

    let (status, body) = request(port, "GET", "/Edi/Assets").await?;
    assert_eq!(status, 200);
    let listed: Vec<String> = serde_json::from_str(&body)?;
    assert!(listed.contains(&"/Edi/Assets/handy1/scene.funscript".to_owned()));
    let (status, body) = request(port, "GET", "/Edi/Assets/handy1/scene.funscript").await?;
    assert_eq!((status, body.as_str()), (200, script));
    assert_eq!(
        request(port, "GET", "/Edi/Assets/alias.funscript").await?.0,
        200
    );
    for escape in [
        "/Edi/Assets/../secret.txt",
        "/Edi/Assets/%2e%2e/secret.txt",
        "/Edi/Assets/..%2Fsecret.txt",
        "/Edi/Assets/handy1/..%5C..%5Csecret.txt",
        "/Edi/Assets/leak.txt",
        "/Edi/Assets/handy1",
        "/Edi/Assets/missing.funscript",
    ] {
        let (status, body) = request(port, "GET", escape).await?;
        assert_eq!(status, 404, "{escape}");
        assert!(!body.contains("outside"), "{escape}");
    }
    session.shutdown().await?;
    Ok(())
}

#[tokio::test]
async fn a_busy_port_names_the_conflict() -> Result<(), Box<dyn Error>> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = listener.local_addr()?.port();
    let folder = tempfile::tempdir()?;
    let result = EdiSession::start(
        Arc::new(Gallery::default()),
        EdiOptions {
            port,
            variant: None,
            cache: folder.path().join("cache"),
            catalog: None,
        },
    )
    .await;
    assert!(matches!(result, Err(EdiError::InUse(busy)) if busy == port));
    Ok(())
}

#[tokio::test]
async fn a_privileged_port_names_the_restriction() -> Result<(), Box<dyn Error>> {
    // Root, CAP_NET_BIND_SERVICE or a lowered ip_unprivileged_port_start may
    // allow the bind. Only a refused bind says anything here.
    let refused = matches!(
        tokio::net::TcpListener::bind(("127.0.0.1", 1)).await,
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied
    );
    if !refused {
        return Ok(());
    }
    let folder = tempfile::tempdir()?;
    let result = EdiSession::start(
        Arc::new(Gallery::default()),
        EdiOptions {
            port: 1,
            variant: None,
            cache: folder.path().join("cache"),
            catalog: None,
        },
    )
    .await;
    assert!(matches!(result, Err(EdiError::Privileged(1))));
    Ok(())
}

/// Linear position of `actions` at `time` milliseconds.
fn sample(actions: &[(f64, f64)], time: f64) -> Option<f64> {
    let next = actions.iter().position(|&(at, _)| at >= time)?;
    let (at, pos) = actions[next];
    if next == 0 {
        return Some(pos);
    }
    let (previous_at, previous) = actions[next - 1];
    let span = (at - previous_at).max(1.0);
    Some(previous + (pos - previous) * (time - previous_at) / span)
}

/// Serves a real gallery on the EDI port and records what a device would
/// play, for comparison with EDI's own Recorder device:
/// `RFP_EDI_TRACE=<EdiConfig.json> RFP_EDI_TRACE_OUT=<folder> cargo test
/// -p rfp-adapters edi::tests::trace_against_real_games -- --ignored`
#[tokio::test]
#[ignore = "serves port 5000 for a test game; set RFP_EDI_TRACE and RFP_EDI_TRACE_OUT"]
async fn trace_against_real_games() -> Result<(), Box<dyn Error>> {
    use std::{fmt::Write as _, time::SystemTime};
    let (Some(config), Some(out)) = (
        std::env::var_os("RFP_EDI_TRACE"),
        std::env::var_os("RFP_EDI_TRACE_OUT"),
    ) else {
        return Ok(());
    };
    let out = std::path::PathBuf::from(out);
    let seconds: u64 = std::env::var("RFP_EDI_TRACE_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(60);
    let gallery = Arc::new(Gallery::load(Path::new(&config))?);
    let (session, mut events) = EdiSession::start(
        gallery,
        EdiOptions {
            port: DEFAULT_PORT,
            variant: None,
            cache: out.join("cache"),
            catalog: None,
        },
    )
    .await?;
    let started = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?;
    let clock = tokio::time::Instant::now();
    let mut trace = format!("start\t{}\n", started.as_millis());
    let mut motion = String::new();
    let mut actions: Vec<(f64, f64)> = Vec::new();
    let (mut position, mut anchor, mut playing) = (0.0, clock, false);
    let mut ticks = tokio::time::interval(Duration::from_millis(10));
    let end = clock + Duration::from_secs(seconds);
    loop {
        tokio::select! {
            () = tokio::time::sleep_until(end) => break,
            _ = ticks.tick() => {
                let now = tokio::time::Instant::now();
                let time = if playing {
                    position + now.duration_since(anchor).as_secs_f64() * 1000.0
                } else {
                    position
                };
                if let Some(pos) = sample(&actions, time) {
                    let _ = writeln!(motion, "{}\t{pos:.2}", now.duration_since(clock).as_millis());
                }
            }
            event = events.recv() => {
                let Some(event) = event else { break };
                let now = tokio::time::Instant::now();
                let at = now.duration_since(clock).as_millis();
                match &event {
                    MediaEvent::InternalItemChanged { path, .. } => {
                        let script: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
                        actions = script["actions"]
                            .as_array()
                            .map(|list| {
                                list.iter()
                                    .filter_map(|action| Some((action["at"].as_f64()?, action["pos"].as_f64()?)))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let _ = writeln!(trace, "{at}\tscene\t{}", path.display());
                    }
                    MediaEvent::Position { time, force_seek } => {
                        position = time.seconds() * 1000.0;
                        anchor = now;
                        if *force_seek {
                            let _ = writeln!(trace, "{at}\tseek\t{position:.0}");
                        }
                    }
                    MediaEvent::Playing(state) => {
                        // A pause holds where the clock reached, as the engine does.
                        if playing {
                            position += now.duration_since(anchor).as_secs_f64() * 1000.0;
                        }
                        playing = *state;
                        anchor = now;
                        let _ = writeln!(trace, "{at}\tplaying\t{state}");
                    }
                    MediaEvent::Reset => {
                        actions.clear();
                        let _ = writeln!(trace, "{at}\treset");
                    }
                    other => {
                        let _ = writeln!(trace, "{at}\t{other:?}");
                    }
                }
            }
        }
    }
    let status = session.client().status();
    let _ = writeln!(trace, "status\t{status:?}");
    session.shutdown().await?;
    std::fs::write(out.join("trace.tsv"), trace)?;
    std::fs::write(out.join("motion.tsv"), motion)?;
    Ok(())
}

#[tokio::test]
async fn cubilink_finds_the_scenes_it_synced_while_connected() -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let gallery_folder = folder.path().join("Gallery");
    let script = "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":1000,\"pos\":100}]}";
    write(&gallery_folder.join("CubiLink/Idle.funscript"), script)?;
    let gallery = Arc::new(Gallery::load(&gallery_folder)?);
    let (session, mut events) = EdiSession::start(
        gallery,
        EdiOptions {
            port: 0,
            variant: None,
            cache: folder.path().join("cache"),
            catalog: None,
        },
    )
    .await?;
    let port = session.client().status().port;
    let names = |body: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let definitions: Vec<serde_json::Value> = serde_json::from_str(body)?;
        Ok(definitions
            .iter()
            .filter_map(|definition| definition["name"].as_str().map(str::to_owned))
            .collect())
    };
    let (status, body) = request(port, "GET", "/Edi/Definitions").await?;
    assert_eq!(status, 200);
    assert_eq!(names(&body)?, ["Idle"]);

    // "Sync Scripts" while the game runs, then "Test", as CubiLink does them.
    write(&gallery_folder.join("CubiLink/Walk_1x.funscript"), script)?;
    write(
        &gallery_folder.join("CubiLink/Walk_1x.roll.funscript"),
        script,
    )?;
    let (_, body) = request(port, "GET", "/Edi/Definitions").await?;
    assert_eq!(names(&body)?, ["Idle", "Walk_1x"]);
    assert_eq!(next(&mut events).await?, MediaEvent::Reset);

    assert_eq!(
        request(port, "POST", "/Edi/Resume?AtCurrentTime=false")
            .await?
            .0,
        200
    );
    assert_eq!(
        request(port, "POST", "/Edi/Play/Walk_1x?seek=0").await?.0,
        200
    );
    let MediaEvent::InternalItemChanged { path, .. } = next(&mut events).await? else {
        return Err("missing scene scripts".into());
    };
    assert!(path.with_extension("roll.funscript").is_file());

    // An unchanged gallery keeps the scene playing.
    request(port, "GET", "/Edi/Definitions").await?;
    while let Ok(event) = timeout(Duration::from_millis(300), events.recv()).await {
        assert_ne!(event, Some(MediaEvent::Reset));
    }
    assert_eq!(session.client().status().scene.as_deref(), Some("Walk_1x"));
    session.shutdown().await?;
    Ok(())
}

#[tokio::test]
async fn sessions_publish_the_variant_catalog_until_they_end() -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let gallery_folder = folder.path().join("Gallery");
    write(
        &gallery_folder.join("Definitions.csv"),
        "Name,FileName,StartTime,EndTime,Type,Loop\nintro,scene,0,1000,gallery,true\n",
    )?;
    write(
        &gallery_folder.join("handy1/scene.funscript"),
        "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":1000,\"pos\":100}]}",
    )?;
    let gallery = Arc::new(Gallery::load(&gallery_folder)?);
    let (publish, mut catalog) = crate::catalog::channel();
    let (session, _events) = EdiSession::start(
        gallery.clone(),
        EdiOptions {
            port: 0,
            variant: None,
            cache: folder.path().join("cache"),
            catalog: Some(publish),
        },
    )
    .await?;
    let published = timeout(
        Duration::from_secs(5),
        catalog.wait_for(|catalog| catalog.is_some()),
    )
    .await??
    .clone()
    .ok_or("missing catalog")?;
    assert_eq!(*published, gallery.catalog("handy1", 100));
    session
        .client()
        .queue(EdiControl::Variant(MUTED_VARIANT.into()))?
        .await??;
    timeout(
        Duration::from_secs(5),
        catalog.wait_for(|catalog| catalog.is_none()),
    )
    .await??;
    session
        .client()
        .queue(EdiControl::Variant("handy1".into()))?
        .await??;
    timeout(
        Duration::from_secs(5),
        catalog.wait_for(|catalog| catalog.is_some()),
    )
    .await??;
    session.shutdown().await?;
    assert!(catalog.borrow().is_none());
    Ok(())
}
