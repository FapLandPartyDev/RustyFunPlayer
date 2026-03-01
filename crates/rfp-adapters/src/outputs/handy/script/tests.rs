use rfp_core::{
    axis::AxisId, keyframes::Keyframe, math::Interpolation, output::AxisOutputSettings,
    script::Resource,
};
use serde_json::{Value, json};

use super::{super::test_peer, *};
use crate::{
    catalog::{self, CatalogScene},
    playback::PlaybackAction,
};

#[test]
fn uploaded_points_preserve_range_and_linear_origin() -> Result<(), Box<dyn std::error::Error>> {
    let script = Keyframes::from_frames([
        Keyframe::new(-0.5, 0.0),
        Keyframe::new(0.5, 1.0),
        Keyframe::new(1.0, 0.0),
    ]);
    let shape = Shape {
        range: AxisOutputSettings {
            enabled: true,
            minimum: 0.2,
            maximum: 0.8,
        },
        transform: Transform {
            default: 0.5,
            scale: 1.0,
            invert: false,
        },
        interpolation: Interpolation::Linear,
        speed_limit: None,
    };
    let data: Value = serde_json::from_slice(&export(&render(&script, &shape)?)?)?;
    assert_eq!(
        data,
        json!({
            "actions": [{"at": 0, "pos": 50}, {"at": 500, "pos": 80}, {"at": 1000, "pos": 20}]
        })
    );
    Ok(())
}

fn keyframes(frames: &[(f64, f64)]) -> Arc<Keyframes> {
    Arc::new(Keyframes::from_frames(
        frames
            .iter()
            .map(|&(position, value)| Keyframe::new(position, value)),
    ))
}

fn scene(frames: &[(f64, f64)]) -> CatalogScene {
    CatalogScene {
        scripts: vec![(Arc::from(""), keyframes(frames))],
        duration: 1.0,
        looped: false,
    }
}

async fn eventually(
    requests: &test_peer::Requests,
    found: impl Fn(&[(String, Value)]) -> bool,
) -> Result<(), Box<dyn std::error::Error>> {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !found(&test_peer::recorded(requests)) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .map_err(|_| format!("missing request in {:?}", test_peer::recorded(requests)))?;
    Ok(())
}

fn plays(requests: &[(String, Value)]) -> Vec<u64> {
    requests
        .iter()
        .filter(|(request, _)| request == "PUT /hssp/play")
        .filter_map(|(_, body)| body["start_time"].as_u64())
        .collect()
}

#[tokio::test]
async fn catalog_scenes_load_once_and_play_at_their_offsets()
-> Result<(), Box<dyn std::error::Error>> {
    let (api, requests, server) = test_peer::serve(|request, body| match request {
        "GET /servertime" => json!({"server_time": 1_000_000}),
        "POST /upload" => json!({"url": "https://hosting.test/bundle"}),
        _ => json!({"result": body}),
    })
    .await?;
    let first = [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)];
    let second = [(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)];
    let (publish, catalog) = catalog::channel();
    publish.send_replace(Some(Arc::new(ScriptCatalog {
        scenes: vec![scene(&first), scene(&second)],
    })));
    // The scene plays from its own copy of the script, as a source loads it.
    let owner = test_peer::scripted(0.2)?;
    let playback = owner.client();
    playback
        .queue(PlaybackAction::LoadShortcutScripts(vec![(
            AxisId::STROKE,
            Arc::new(Resource {
                keyframes: Some(keyframes(&second)),
                ..Resource::default()
            }),
        )]))
        .map_err(|_| "playback stopped")?
        .wait()
        .await
        .map_err(|_| "script not loaded")?;
    let settings = MotionSettings {
        axis: AxisId::STROKE,
        range: AxisOutputSettings {
            enabled: true,
            minimum: 0.0,
            maximum: 1.0,
        },
        interval: Duration::from_millis(50),
    };
    let (_configure, configuration) = watch::channel(settings);
    let stop = CancellationToken::new();
    let worker = tokio::spawn({
        let stop = stop.clone();
        async move {
            let (report, _) = watch::channel(Feedback::default());
            run(&api, playback, configuration, catalog, &report, &stop).await
        }
    });
    eventually(&requests, |requests| !plays(requests).is_empty()).await?;
    // The second scene starts after the first scene, its hold and the
    // second scene's pre-roll.
    let start = plays(&test_peer::recorded(&requests))[0];
    assert!((10_001 + 150..=10_001 + 1500).contains(&start), "{start}");

    owner
        .client()
        .queue(PlaybackAction::LoadShortcutScripts(vec![(
            AxisId::STROKE,
            Arc::new(Resource {
                keyframes: Some(keyframes(&first)),
                ..Resource::default()
            }),
        )]))
        .map_err(|_| "playback stopped")?
        .wait()
        .await
        .map_err(|_| "script not loaded")?;
    eventually(&requests, |requests| {
        plays(requests).iter().any(|start| *start < 10_000)
    })
    .await?;
    stop.cancel();
    worker.await??;
    server.abort();

    let requests = test_peer::recorded(&requests);
    let count = |name: &str| {
        requests
            .iter()
            .filter(|(request, _)| request == name)
            .count()
    };
    // Both scenes play from one upload and one setup.
    assert_eq!(count("POST /upload"), 1);
    assert_eq!(count("PUT /hssp/setup"), 1);
    let bundle = requests
        .iter()
        .find(|(request, _)| request == "POST /upload")
        .and_then(|(_, body)| body.as_str())
        .ok_or("missing upload")?;
    assert!(bundle.contains(r#"{"at":10001,"pos":100}"#), "{bundle}");
    let switched = *plays(&requests).last().ok_or("missing play")?;
    assert!((2000..=4000).contains(&switched), "{switched}");
    Ok(())
}

#[tokio::test]
async fn scripts_that_return_are_set_up_without_another_upload()
-> Result<(), Box<dyn std::error::Error>> {
    let (api, requests, server) = test_peer::serve(|request, body| match request {
        "POST /upload" => json!({"url": "https://hosting.test/script"}),
        _ => json!({"result": body}),
    })
    .await?;
    let (_publish, catalog) = catalog::channel();
    let mut player = Player::new(&api, catalog);
    let stop = CancellationToken::new();
    let script: Arc<[u8]> =
        export(&[Action { at: 0, pos: 0 }, Action { at: 500, pos: 100 }])?.into();
    assert!(player.load(script.clone(), &stop).await?);
    assert!(player.load(script, &stop).await?);
    server.abort();
    let requests = test_peer::recorded(&requests);
    let names: Vec<_> = requests
        .iter()
        .map(|(request, _)| request.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "POST /upload",
            "PUT /hssp/setup",
            "PUT /hssp/stop",
            "PUT /hssp/setup"
        ]
    );
    Ok(())
}
