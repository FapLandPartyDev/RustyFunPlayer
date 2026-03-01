use std::{error::Error, path::PathBuf};

use rfp_adapters::plugin_host::{MediaControl, PluginHost};
use rfp_core::time::TimeSpan;

#[tokio::test]
#[ignore = "requires the pinned native .NET helper and author SimplePlugin.cs fixture"]
async fn unchanged_author_plugin_applies_bound_shortcut_value() -> Result<(), Box<dyn Error>> {
    let source =
        std::env::var_os("RFP_SIMPLE_PLUGIN_SAMPLE").ok_or("set RFP_SIMPLE_PLUGIN_SAMPLE")?;
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("SimplePlugin.cs");
    std::fs::copy(source, &plugin)?;
    let (media, mut requests) = tokio::sync::mpsc::channel(1);
    let mut host = PluginHost::start_with_media(&dotnet, &assembly, media).await?;
    host.load_headless(&plugin).await?;
    assert!(host.subscribes_to_position().await?);
    let definitions = host.shortcut_actions().await?;
    let action = definitions.first().ok_or("missing registered action")?;
    assert_eq!(definitions.len(), 1);
    assert_eq!(action.name, "HelloWorld::ResetAfter::Set");
    let setting = action.setting.as_ref().ok_or("missing action argument")?;
    assert_eq!(setting.label.as_deref(), Some("Value"));
    assert_eq!(setting.default_value, 10.0);
    assert_eq!(setting.minimum, 1.0);
    assert_eq!(setting.maximum, f64::MAX);
    assert_eq!(setting.interval, 1.0);
    assert_eq!(setting.format.as_deref(), Some("{0:F1}"));
    let position = TimeSpan::from_ticks(60_000_000);
    host.notify_position(1, position, false).await?;
    assert!(matches!(
        requests.try_recv(),
        Err(tokio::sync::mpsc::error::TryRecvError::Empty)
    ));
    assert!(host.invoke_shortcut(&action.name, Some(5.25)).await?);
    let reply = async {
        let request = requests.recv().await.ok_or("missing reset seek")?;
        assert_eq!(request.source_generation, Some(1));
        assert!(matches!(request.control, MediaControl::Seek(time) if time.ticks() == 0));
        request
            .completion
            .send(Ok(()))
            .map_err(|_| "reset seek lost its acknowledgement")?;
        Ok::<_, Box<dyn Error>>(())
    };
    let deliver = async {
        host.notify_position(1, position, false).await?;
        Ok::<_, Box<dyn Error>>(())
    };
    tokio::try_join!(deliver, reply)?;
    assert!(host.stop_plugin().await?);
    assert!(!host.invoke_shortcut(&action.name, Some(5.25)).await?);
    assert!(host.shortcut_actions().await?.is_empty());
    host.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper"]
async fn active_plugin_shortcut_changes_refresh_the_catalog() -> Result<(), Box<dyn Error>> {
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("DynamicActions.cs");
    std::fs::write(
        &plugin,
        r#"#:plugin
public class DynamicActions : PluginBase
{
    private bool registered;

    protected override void OnLaunch() => RegisterAction("Toggle", Toggle);

    private void Toggle()
    {
        if (registered)
            UnregisterAction("Dynamic");
        else
            RegisterAction("Dynamic", () => { });
        registered = !registered;
    }
}
"#,
    )?;
    let (media, _requests) = tokio::sync::mpsc::channel(1);
    let mut host = PluginHost::start_with_media(&dotnet, &assembly, media).await?;
    host.load_headless(&plugin).await?;
    let mut updates = host
        .watch_shortcut_actions()
        .await?
        .ok_or("helper did not provide an action catalog watch")?;

    assert_eq!(host.shortcut_actions().await?.len(), 1);
    assert!(!updates.has_changed()?);
    for registered in [true, false, true] {
        assert!(host.invoke_shortcut("Toggle", None).await?);
        tokio::time::timeout(std::time::Duration::from_secs(3), updates.changed()).await??;
        let actions = host.shortcut_actions().await?;
        assert_eq!(
            actions.iter().any(|action| action.name == "Dynamic"),
            registered
        );
        assert_eq!(host.invoke_shortcut("Dynamic", None).await?, registered);
    }
    host.shutdown().await?;
    Ok(())
}
