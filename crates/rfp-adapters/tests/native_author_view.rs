use std::{error::Error, path::PathBuf, sync::Arc, time::Duration};

use rfp_adapters::plugin_host::{
    AxisRequest, PluginAxis, PluginAxisService, PluginHost, ViewBindings,
};
use rfp_core::axis::AxisId;
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};

#[tokio::test]
#[ignore = "requires the native helper and the unchanged author ViewPlugin sources"]
async fn unchanged_view_binds_status_and_invokes_the_authors_managed_button()
-> Result<(), Box<dyn Error>> {
    let sample = PathBuf::from(
        std::env::var_os("RFP_VIEW_PLUGIN_SAMPLE_DIR").ok_or("set RFP_VIEW_PLUGIN_SAMPLE_DIR")?,
    );
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let directory = tempfile::tempdir()?;
    for name in ["ViewPlugin.cs", "ViewPlugin.xaml"] {
        std::fs::copy(sample.join(name), directory.path().join(name))?;
    }
    let (media, _media_requests) = mpsc::channel(1);
    let (requests, mut axis_requests) = mpsc::channel(1);
    let (moves, mut targets) = mpsc::unbounded_channel();
    let axes = PluginAxisService {
        catalog: [AxisId::STROKE, AxisId::SR6[1]]
            .map(|name| PluginAxis {
                name,
                friendly_name: None,
                default_value_bits: 0.5f64.to_bits(),
                funscript_names: Some(Vec::new()),
            })
            .into(),
        requests,
    };
    let axis_service = tokio::spawn(async move {
        while let Some(request) = axis_requests.recv().await {
            match request {
                AxisRequest::Value { axis, completion } => {
                    assert_eq!(axis, AxisId::STROKE);
                    let _ = completion.send(Ok(0.6f64.to_bits()));
                }
                AxisRequest::Transition {
                    axis,
                    target,
                    duration,
                    completion,
                    ..
                } => {
                    let _ = moves.send((axis, target, duration));
                    let _ = completion.send(Ok(()));
                }
                AxisRequest::PlaybackProperty { completion, .. } => {
                    let _ =
                        completion.send(Err("Unexpected playback property in view fixture".into()));
                }
                AxisRequest::ScriptParameter { completion, .. }
                | AxisRequest::UpdatePlayback { completion, .. }
                | AxisRequest::AssignScripts { completion, .. } => {
                    let _ = completion.send(Err("Unexpected script change in view fixture".into()));
                }
            }
        }
    });
    let (view, mut bindings) = watch::channel(Arc::new(ViewBindings::new()));
    let mut host = PluginHost::start_with_view(&dotnet, &assembly, media, axes, view).await?;
    let manifest = host
        .load_headless(&directory.path().join("ViewPlugin.cs"))
        .await?;
    assert_eq!(manifest.name.as_deref(), Some("HelloWorld"));
    let markup = host.view().await?.ok_or("native markup missing")?;
    assert_eq!(markup.status.as_deref(), Some("Status"));
    assert_eq!(
        markup
            .status_foregrounds
            .get("Connected")
            .map(String::as_str),
        Some("MaterialDesignSuccessBrush")
    );
    assert_eq!(
        markup.toolbar[0].children[0].action.as_deref(),
        Some("OnConnectClick")
    );
    assert_eq!(
        markup.content[0].children[1].visibility_binding.as_deref(),
        Some("Text")
    );
    assert_eq!(status(&bindings.borrow()), Some("Disconnected"));
    host.set_plugin_active(true).await?;
    assert!(!host.invoke_view_action("NotBoundByXaml").await?);
    assert!(host.invoke_view_action("OnConnectClick").await?);
    wait_status(&mut bindings, "Connecting").await?;
    wait_status(&mut bindings, "Connected").await?;
    let moved = timeout(Duration::from_secs(5), targets.recv())
        .await?
        .ok_or("axis relay did not run")?;
    assert_eq!(moved, (AxisId::SR6[1], 0.6, 0.1));
    let text = timeout(
        Duration::from_secs(5),
        bindings.wait_for(|bindings| {
            bindings
                .get("Text")
                .and_then(Option::as_ref)
                .and_then(|value| value.as_text())
                == Some("L0: 0.60000")
        }),
    )
    .await??;
    drop(text);
    assert!(host.invoke_view_action("OnConnectClick").await?);
    wait_status(&mut bindings, "Disconnecting").await?;
    wait_status(&mut bindings, "Disconnected").await?;
    let cleared = timeout(
        Duration::from_secs(5),
        bindings.wait_for(|bindings| bindings.get("Text").is_some_and(Option::is_none)),
    )
    .await??;
    drop(cleared);
    host.shutdown().await?;
    axis_service.await?;
    Ok(())
}

fn status(bindings: &ViewBindings) -> Option<&str> {
    bindings.get("Status")?.as_ref()?.as_text()
}

async fn wait_status(
    bindings: &mut watch::Receiver<Arc<ViewBindings>>,
    expected: &str,
) -> Result<(), Box<dyn Error>> {
    let observed = timeout(
        Duration::from_secs(5),
        bindings.wait_for(|bindings| status(bindings) == Some(expected)),
    )
    .await??;
    drop(observed);
    Ok(())
}
