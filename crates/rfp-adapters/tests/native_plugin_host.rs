use std::{error::Error, path::PathBuf};

use rfp_adapters::plugin_host::{
    AxisRequest, HostError, MediaControl, PluginAxis, PluginAxisService, PluginHost,
};
use rfp_core::{axis::AxisId, time::TimeSpan};

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn native_plugin_reads_live_axis_bits_and_schedules_a_transition()
-> Result<(), Box<dyn Error>> {
    use tokio::sync::mpsc;

    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let (media, _media_requests) = mpsc::channel(1);
    let (requests, mut incoming) = mpsc::channel(1);
    let stroke = AxisId::STROKE;
    let sway = AxisId::SR6[2];
    let axes = PluginAxisService {
        catalog: [
            PluginAxis {
                name: stroke,
                friendly_name: Some("Stroke".into()),
                default_value_bits: 0.5f64.to_bits(),
                funscript_names: Some(vec![Some("stroke".into())]),
            },
            PluginAxis {
                name: sway,
                friendly_name: Some("Sway".into()),
                default_value_bits: 0.5f64.to_bits(),
                funscript_names: Some(vec![Some("sway".into())]),
            },
        ]
        .into(),
        requests,
    };
    let mut host = PluginHost::start_with_axes(&dotnet, &assembly, media, axes).await?;
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("AxisCopy.cs");
    std::fs::write(
        &plugin,
        r#"#:plugin
public class AxisCopy : PluginBase
{
    private static readonly DeviceAxis Stroke = DeviceAxis.Parse("L0");
    protected override void OnLaunch()
    {
        if (Stroke != DeviceAxis.All[0] || Stroke != DeviceAxis.Parse("L0") || DeviceAxis.Parse("l0") != null)
            throw new Exception("Configured axes did not retain identity");
        if (Stroke.DefaultValue != 0.5 || Stroke.FriendlyName != "Stroke" || Stroke.FunscriptNames[0] != "stroke")
            throw new Exception("Configured axis metadata changed");
        var value = ReadProperty<DeviceAxis, double>("Axis::Value", Stroke);
        if (BitConverter.DoubleToUInt64Bits(value) != 0x8000000000000000)
            throw new Exception("Live value bits changed");
        InvokeAction("Axis::Value::Set", DeviceAxis.Parse("L2"), value, 1);
        InvokeAction("Axis::Value::Set", DeviceAxis.Parse("L2"), value, 0.125);
    }
}
"#,
    )?;
    let controller = async {
        match incoming.recv().await.ok_or("missing property request")? {
            AxisRequest::Value { axis, completion } if axis == stroke => completion
                .send(Ok((-0.0f64).to_bits()))
                .map_err(|_| "lost property reply")?,
            _ => return Err("unexpected application property request".into()),
        }
        match incoming.recv().await.ok_or("missing transition request")? {
            AxisRequest::Transition {
                axis,
                target,
                duration,
                source_generation: None,
                completion,
            } if axis == sway && target.to_bits() == (-0.0f64).to_bits() && duration == 0.125 => {
                completion
                    .send(Ok(()))
                    .map_err(|_| "lost transition reply")?
            }
            _ => return Err("unexpected motion request".into()),
        }
        Ok::<_, Box<dyn Error>>(())
    };
    let load = async {
        host.load_headless(&plugin).await?;
        Ok::<_, Box<dyn Error>>(())
    };
    tokio::try_join!(controller, load)?;
    host.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn native_plugin_can_publish_during_lifecycle_requests() -> Result<(), Box<dyn Error>> {
    use tokio::sync::mpsc;

    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let (media, mut requests) = mpsc::channel(1);
    let mut host = PluginHost::start_with_media(&dotnet, &assembly, media).await?;
    assert!(
        host.runtime()
            .capabilities
            .iter()
            .any(|value| value == "plugin-media-control")
    );
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("MediaPath.cs");
    std::fs::write(
        &plugin,
        r#"#:plugin
public class MediaPath : PluginBase
{
    protected override void OnLaunch()
    {
        PublishMessage(new MediaChangePathMessage("a\uD800b"));
        PublishMessage(new MediaPlayPauseMessage(true));
        PublishMessage(new MediaSeekMessage(TimeSpan.FromTicks(long.MaxValue - 1)));
        PublishMessage(new MediaChangeSpeedMessage(BitConverter.UInt64BitsToDouble(0x8000000000000000)));
    }
    protected override void HandleMessage(MediaPositionChangedMessage message)
    {
        if (message.ForceSeek) PublishMessage(new MediaSeekMessage(message.Position));
    }
    protected override async ValueTask HandleMessageAsync(MediaPositionChangedMessage message, CancellationToken cancellationToken)
    {
        await Task.Yield();
        PublishMessage(new MediaPlayPauseMessage(false));
    }
    protected override void OnClose() => PublishMessage(new MediaChangePathMessage(null));
}
"#,
    )?;
    let service = async {
        let request = requests
            .recv()
            .await
            .ok_or("missing media call during launch")?;
        assert_eq!(request.source_generation, None);
        let MediaControl::Path(Some(path)) = request.control else {
            return Err("missing UTF-16 path".into());
        };
        let units: Vec<_> = path.utf16_units().collect();
        assert_eq!(units, [0x61, 0xd800, 0x62]);
        request
            .completion
            .send(Ok(()))
            .map_err(|_| "launch dropped its acknowledgement")?;
        let request = requests.recv().await.ok_or("missing play control")?;
        assert!(matches!(request.control, MediaControl::Play(true)));
        request
            .completion
            .send(Ok(()))
            .map_err(|_| "play dropped its acknowledgement")?;
        let request = requests.recv().await.ok_or("missing seek control")?;
        assert!(
            matches!(request.control, MediaControl::Seek(time) if time.ticks() == i64::MAX - 1)
        );
        request
            .completion
            .send(Ok(()))
            .map_err(|_| "seek dropped its acknowledgement")?;
        let request = requests.recv().await.ok_or("missing speed control")?;
        assert!(
            matches!(request.control, MediaControl::Speed(speed) if speed.to_bits() == (-0.0f64).to_bits())
        );
        request
            .completion
            .send(Ok(()))
            .map_err(|_| "speed dropped its acknowledgement")?;
        let request = requests
            .recv()
            .await
            .ok_or("missing nested media event seek")?;
        assert_eq!(request.source_generation, Some(17));
        assert!(matches!(request.control, MediaControl::Seek(time) if time.ticks() == -7));
        request
            .completion
            .send(Ok(()))
            .map_err(|_| "nested seek dropped its acknowledgement")?;
        let request = requests
            .recv()
            .await
            .ok_or("missing async media event pause")?;
        assert_eq!(request.source_generation, Some(17));
        assert!(matches!(request.control, MediaControl::Play(false)));
        request
            .completion
            .send(Ok(()))
            .map_err(|_| "nested pause dropped its acknowledgement")?;
        let request = requests
            .recv()
            .await
            .ok_or("missing media call during close")?;
        assert_eq!(request.source_generation, None);
        assert!(matches!(request.control, MediaControl::Path(None)));
        request
            .completion
            .send(Ok(()))
            .map_err(|_| "close dropped its acknowledgement")?;
        Ok::<_, Box<dyn Error>>(())
    };
    let lifecycle = async {
        host.load_headless(&plugin).await?;
        assert!(host.subscribes_to_position().await?);
        host.notify_position(17, TimeSpan::from_ticks(-7), true)
            .await?;
        host.shutdown().await?;
        Ok::<_, Box<dyn Error>>(())
    };
    tokio::try_join!(service, lifecycle)?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn native_pending_position_is_cancelled_before_clean_plugin_close()
-> Result<(), Box<dyn Error>> {
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let (media, mut requests) = tokio::sync::mpsc::channel(1);
    let mut host = PluginHost::start_with_media(&dotnet, &assembly, media).await?;
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("Waiting.cs");
    std::fs::write(
        &plugin,
        r#"#:plugin
public class Waiting : PluginBase
{
    [JsonProperty] public int Value { get; set; }
    private CancellationToken _firstToken;
    private readonly TaskCompletionSource _firstCancelled = new(TaskCreationOptions.RunContinuationsAsynchronously);
    protected override async ValueTask HandleMessageAsync(MediaPositionChangedMessage message, CancellationToken token)
    {
        if (message.Position.Ticks == 1)
        {
            _firstToken = token;
            token.Register(() => _firstCancelled.SetResult());
            return;
        }
        if (_firstToken != token) throw new Exception("notification token changed");
        PublishMessage(new MediaPlayPauseMessage(false));
        try { await Task.Delay(Timeout.Infinite, token); }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
            await _firstCancelled.Task;
            Value++;
        }
    }
    protected override void OnClose()
    {
        if (CancellationToken.IsCancellationRequested) throw new Exception("closed after worker cancellation");
        Value += 10;
    }
}
"#,
    )?;
    host.load_headless(&plugin).await?;
    assert!(host.subscribes_to_position().await?);
    host.notify_position(23, TimeSpan::from_ticks(1), false)
        .await?;
    let lifetime = host
        .take_notification_lifetime()
        .ok_or("missing notification cancellation pipe")?;
    let mut notification = Box::pin(host.notify_position(23, TimeSpan::from_ticks(10), false));
    let started = tokio::select! {
        request = requests.recv() => request.ok_or("plugin exited before announcing entry")?,
        result = &mut notification => return Err(format!("notification completed early: {result:?}").into()),
    };
    assert_eq!(started.source_generation, Some(23));
    started
        .completion
        .send(Ok(()))
        .map_err(|_| "plugin dropped its acknowledgement")?;
    drop(lifetime);
    notification.await?;
    host.shutdown().await?;
    let settings: serde_json::Value =
        serde_json::from_slice(&std::fs::read(plugin.with_extension("config.json"))?)?;
    assert_eq!(settings["Value"], 11);
    Ok(())
}
#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn native_helper_authenticates_describes_its_actual_runtime_and_exits()
-> Result<(), Box<dyn Error>> {
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let mut host = PluginHost::start(&dotnet, &assembly).await?;
    let runtime = host.runtime();
    assert_eq!(runtime.protocol, 1);
    assert!(runtime.framework_version.starts_with("10.0."));
    assert_eq!(
        runtime.capabilities,
        [
            "runtime-control",
            "plugin-inspection",
            "plugin-headless-lifecycle"
        ]
    );
    let expected_os = if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "macos"
    };
    assert_eq!(runtime.operating_system, expected_os);
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("表示.cs");
    let view = plugin.with_extension("xaml");
    std::fs::write(&view, "unused companion view contents")?;
    std::fs::write(
        &plugin,
        "\u{feff}#:plugin\n#:name テスト\n#:version 2.0\n#:reference lib/Some Library.dll\nclass Preview {}",
    )?;
    let manifest = host.inspect(&plugin).await?.ok_or("missing manifest")?;
    assert_eq!(manifest.name.as_deref(), Some("テスト"));
    assert_eq!(manifest.version.as_deref(), Some("2.0"));
    assert_eq!(manifest.references, ["lib/Some Library.dll"]);
    assert_eq!(manifest.view_path, Some(view));
    std::fs::write(&plugin, "// #:plugin\nclass Legacy {}")?;
    assert!(host.inspect(&plugin).await?.is_none());
    assert!(
        host.inspect(&directory.path().join("missing.cs"))
            .await
            .is_err()
    );
    host.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn native_helper_starts_activates_stops_and_saves_source_plugins()
-> Result<(), Box<dyn Error>> {
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let mut host = PluginHost::start(&dotnet, &assembly).await?;
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("Lifecycle.cs");
    let settings = plugin.with_extension("config.json");
    std::fs::write(&settings, br#"{"value":12,"retained":true}"#)?;
    std::fs::write(
        &plugin,
        r#"
#:plugin
#:name Lifecycle fixture
public class Lifecycle : PluginBase
{
    [JsonProperty("value")] private int Value { get; set; }
    protected override void OnLaunch() => Value++;
    protected override void OnInitialActivate() => Value += 10;
    protected override void OnActivate() => Value += 2;
    protected override void OnDeactivate() => Value += 4;
    protected override void OnClose() => Value += 100;
}
"#
        .trim_start(),
    )?;
    let manifest = host.load_headless(&plugin).await?;
    assert_eq!(manifest.name.as_deref(), Some("Lifecycle fixture"));
    assert!(host.set_plugin_active(true).await?);
    assert!(!host.set_plugin_active(true).await?);
    assert!(host.set_plugin_active(false).await?);
    assert!(host.set_plugin_active(true).await?);
    assert!(host.stop_plugin().await?);
    assert!(!host.stop_plugin().await?);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(settings)?)?,
        serde_json::json!({ "value": 135, "retained": true })
    );
    host.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn native_helper_starts_plugins_with_damaged_settings_or_failing_handlers()
-> Result<(), Box<dyn Error>> {
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let mut host = PluginHost::start(&dotnet, &assembly).await?;
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("Damaged.cs");
    let settings = plugin.with_extension("config.json");
    std::fs::write(
        &plugin,
        r#"#:plugin
public class Damaged : PluginBase
{
    [JsonProperty("value")] private int Value { get; set; }
    protected override void OnLaunch() => Value++;
    protected override void OnClose() => Value += 100;
}
"#,
    )?;
    // Like the original, unreadable settings start empty and are replaced
    // by the values the plugin saves.
    for damaged in ["", "{\"value\":"] {
        std::fs::write(&settings, damaged)?;
        host.load_headless(&plugin).await?;
        assert!(host.stop_plugin().await?);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&std::fs::read(&settings)?)?,
            serde_json::json!({ "value": 101 })
        );
    }

    let plugin = directory.path().join("Throwing.cs");
    let settings = plugin.with_extension("config.json");
    std::fs::write(&settings, br#"{"value":5}"#)?;
    std::fs::write(
        &plugin,
        r#"#:plugin
public class Throwing : PluginBase
{
    public override void HandleSettings(JObject settings, SettingsAction action) =>
        throw new InvalidOperationException("Settings failed");
}
"#,
    )?;
    host.load_headless(&plugin).await?;
    assert!(host.set_plugin_active(true).await?);
    assert!(host.stop_plugin().await?);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&settings)?)?,
        serde_json::json!({ "value": 5 })
    );
    host.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn native_helper_retries_failed_hooks_and_saves_after_failed_deactivation()
-> Result<(), Box<dyn Error>> {
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let mut host = PluginHost::start(&dotnet, &assembly).await?;
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("RetryHooks.cs");
    std::fs::write(
        &plugin,
        r#"#:plugin
public class RetryHooks : PluginBase
{
    [JsonProperty("value")] private int Value { get; set; }
    private int _initialAttempts;
    private int _activationAttempts;
    private int _deactivationAttempts;

    protected override void OnInitialActivate()
    {
        Value++;
        if (++_initialAttempts == 1) throw new Exception("Initial hook failed");
    }

    protected override void OnActivate()
    {
        Value += 10;
        if (++_activationAttempts == 1) throw new Exception("Activation hook failed");
    }

    protected override void OnDeactivate()
    {
        Value += 100;
        if (++_deactivationAttempts is 1 or 3) throw new Exception("Deactivation hook failed");
    }

    protected override void OnClose() => Value += 1000;
}
"#,
    )?;
    host.load_headless(&plugin).await?;
    for expected in ["Initial hook failed", "Activation hook failed"] {
        assert!(matches!(
            host.set_plugin_active(true).await,
            Err(HostError::Rejected { message, .. }) if message == expected
        ));
    }
    assert!(host.set_plugin_active(true).await?);
    assert!(!host.set_plugin_active(true).await?);
    assert!(matches!(
        host.set_plugin_active(false).await,
        Err(HostError::Rejected { message, .. }) if message == "Deactivation hook failed"
    ));
    assert!(host.set_plugin_active(false).await?);
    assert!(!host.set_plugin_active(false).await?);
    assert!(host.set_plugin_active(true).await?);
    assert!(matches!(
        host.stop_plugin().await,
        Err(HostError::Rejected { message, .. }) if message == "Deactivation hook failed"
    ));
    assert!(!host.stop_plugin().await?);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(
            plugin.with_extension("config.json"),
        )?)?,
        serde_json::json!({ "value": 1332 })
    );
    host.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn native_helper_retires_finished_workers_and_joins_active_workers()
-> Result<(), Box<dyn Error>> {
    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let mut host = PluginHost::start(&dotnet, &assembly).await?;
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("TrackedWorkers.cs");
    std::fs::write(
        &plugin,
        r#"#:plugin
using System.Collections;
using System.Reflection;

public class TrackedWorkers : PluginBase
{
    private static readonly TimeSpan Deadline = TimeSpan.FromSeconds(3);
    private Thread _liveThread;
    private int _workersFinished;

    protected override void OnLaunch()
    {
        for (var index = 0; index < 16; index++)
        {
            StartTask(_ => Task.CompletedTask);
            StartThread(_ => { });
        }
        if (!SpinWait.SpinUntil(() => TrackedCount("_tasks") + TrackedCount("_threads") == 0, Deadline))
            throw new Exception("Completed workers remain tracked");

        var taskStarted = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var threadStarted = new TaskCompletionSource<Thread>(TaskCreationOptions.RunContinuationsAsynchronously);
        StartTask(async token =>
        {
            taskStarted.SetResult();
            try { await Task.Delay(Timeout.Infinite, token); }
            finally { Interlocked.Increment(ref _workersFinished); }
        });
        StartThread(token =>
        {
            threadStarted.SetResult(Thread.CurrentThread);
            token.WaitHandle.WaitOne();
            Interlocked.Increment(ref _workersFinished);
        });
        taskStarted.Task.WaitAsync(Deadline).GetAwaiter().GetResult();
        _liveThread = threadStarted.Task.WaitAsync(Deadline).GetAwaiter().GetResult();
    }

    private int TrackedCount(string field)
    {
        const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
        var gate = (Lock)typeof(PluginBase).GetField("_gate", flags).GetValue(this);
        lock (gate)
        {
            var entries = (IEnumerable)typeof(PluginBase).GetField(field, flags).GetValue(this);
            return entries.Cast<object>().Count();
        }
    }

    protected override void OnDispose()
    {
        if (_workersFinished != 2 || _liveThread.IsAlive)
            throw new Exception("Disposal ran before workers finished");
    }
}
"#,
    )?;
    host.load_headless(&plugin).await?;
    assert!(host.stop_plugin().await?);
    host.shutdown().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn dropping_a_blocked_plugin_load_releases_its_process_resources()
-> Result<(), Box<dyn Error>> {
    use std::{net::Ipv4Addr, time::Duration};

    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let mut host = PluginHost::start(&dotnet, &assembly).await?;
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("Blocked.cs");
    let marker = directory.path().join("ready");
    let source = r#"
#:plugin
#:reference System.Net.Sockets
public class Blocked : PluginBase
{
    protected override void OnInitialize()
    {
        var listener = new System.Net.Sockets.TcpListener(System.Net.IPAddress.Loopback, 0);
        listener.Start();
        System.IO.File.WriteAllText(MARKER, ((System.Net.IPEndPoint)listener.LocalEndpoint).Port.ToString());
        using var client = listener.AcceptTcpClient();
        Thread.Sleep(Timeout.Infinite);
    }
}
"#;
    let literal = serde_json::to_string(marker.to_str().ok_or("non-Unicode test path")?)?;
    std::fs::write(&plugin, source.trim_start().replace("MARKER", &literal))?;

    let mut request = Box::pin(host.load_headless(&plugin));
    let server = async {
        loop {
            if let Ok(text) = std::fs::read_to_string(&marker)
                && let Ok(port) = text.parse::<u16>()
            {
                return tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let stream = tokio::select! {
        issued = &mut request => return Err(format!("blocked load returned early: {issued:?}").into()),
        signal = tokio::time::timeout(Duration::from_secs(15), server) => signal??,
    };
    drop(request);

    let mut probe = [0];
    match tokio::time::timeout(Duration::from_secs(5), stream.readable()).await? {
        Ok(()) => match stream.try_read(&mut probe) {
            Ok(0) => {}
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
            other => return Err(format!("helper still owns plugin socket: {other:?}").into()),
        },
        Err(error) => return Err(error.into()),
    }
    assert!(host.inspect(&plugin).await.is_err());
    Ok(())
}

#[tokio::test]
#[ignore = "requires the pinned native .NET helper build and runtime"]
async fn managed_controls_drive_live_playback_and_in_memory_scripts() -> Result<(), Box<dyn Error>>
{
    use std::sync::Arc;

    use rfp_adapters::{
        playback::{MediaUpdate, PlaybackAction},
        plugin_host::{MediaProperty, PlaybackControl, ViewBindings, ViewKind, ViewValue},
    };
    use tokio::sync::{mpsc, watch};

    let dotnet =
        std::env::var_os("RFP_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let assembly = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll");
    let directory = tempfile::tempdir()?;
    let plugin = directory.path().join("ManagedControls.cs");
    std::fs::write(
        &plugin,
        r#"
using System.Windows;
using System.Windows.Controls;

[DisplayName("Managed controls")]
public sealed class ManagedControls : SharedPlugin
{
    public override UIElement CreateView()
    {
        var panel = new StackPanel();
        var status = new TextBlock { Text = "Ready" };
        var enabled = new CheckBox { IsChecked = true };
        enabled.Unchecked += (sender, _) =>
        {
            if (!ReferenceEquals(sender, enabled) || !enabled.Dispatcher.CheckAccess())
                throw new Exception("Invalid checkbox event");
            status.Text = "Disabled";
        };
        var slider = new Slider { Minimum = 1, Maximum = 4, TickFrequency = 0.5, IsSnapToTickEnabled = true };
        var choice = new ComboBox();
        var second = new object();
        choice.Items.Add("First");
        choice.Items.Add(second);
        choice.SelectedIndex = 0;
        slider.ValueChanged += (_, change) =>
        {
            if (change.NewValue != slider.Value || change.OldValue != 1)
                throw new Exception("Invalid slider event");
            status.Text = $"Slider {slider.Value:0.0}";
        };
        var send = new Button { Content = "Assign" };
        send.Click += (_, _) =>
        {
            if (!ReferenceEquals(second, choice.SelectedItem) || slider.Value != 2.5)
                throw new Exception("Managed selection and slider state were not applied");
            if (ReadProperty<double>("Media::Duration") != 10)
                throw new Exception("Cannot read the playback owner duration");
            var file = FunscriptReader.Default.FromPath("fixture.funscript");
            if (file.Resource?.Keyframes?[1].Value != 0.75)
                throw new Exception("Cannot read the native resource samples");
            PublishMessage(new ChangeScriptMessage(DeviceAxis.Parse("L0"), new ScriptResource
            {
                Keyframes = new KeyframeCollection { new Keyframe(1, 0.75), new Keyframe(0, 0.25) },
                Chapters = new ChapterCollection([new Chapter("Section", 0, 1)]),
            }));
            StartTask(async _ =>
            {
                await status.Dispatcher.BeginInvoke(() => status.Text = "Assigned").Task;
            });
        };
        panel.Children.Add(status);
        panel.Children.Add(enabled);
        panel.Children.Add(slider);
        panel.Children.Add(choice);
        panel.Children.Add(send);
        return new PluginViewBase { Content = panel };
    }

    protected override void OnLaunch() =>
        PublishMessage(new MediaDurationChangedMessage(TimeSpan.FromSeconds(10)));

    protected override void HandleMessage(MediaSeekMessage message) =>
        PublishMessage(new MediaPositionChangedMessage(message.Position, true));
}

public class SharedPlugin : PluginBase { }
"#,
    )?;
    std::fs::write(plugin.with_extension("xaml"), "CreateView takes precedence")?;
    std::fs::write(
        directory.path().join("fixture.funscript"),
        r#"{"actions":[{"at":0,"pos":25},{"at":1000,"pos":75}]}"#,
    )?;
    let (media, _media_requests) = mpsc::channel(1);
    let (requests, mut incoming) = mpsc::channel(8);
    let axes = PluginAxisService {
        catalog: vec![PluginAxis {
            name: AxisId::STROKE,
            friendly_name: None,
            default_value_bits: 0.5_f64.to_bits(),
            funscript_names: None,
        }]
        .into(),
        requests,
    };
    let (view, mut values) = watch::channel(Arc::new(ViewBindings::new()));
    let mut host = PluginHost::start_with_view_in(
        &dotnet,
        &assembly,
        media,
        axes,
        view,
        Some(directory.path()),
    )
    .await?;

    let controller = async {
        match incoming.recv().await.ok_or("missing duration update")? {
            AxisRequest::UpdatePlayback {
                action: PlaybackAction::Media(MediaUpdate::Duration(duration)),
                completion,
                ..
            } if duration.seconds() == 10.0 => {
                completion
                    .send(Ok(()))
                    .map_err(|_| "duration acknowledgement")?;
            }
            other => return Err(format!("unexpected duration update: {other:?}").into()),
        }
        match incoming.recv().await.ok_or("missing position update")? {
            AxisRequest::UpdatePlayback {
                action:
                    PlaybackAction::Media(MediaUpdate::Position {
                        time,
                        force_seek: true,
                    }),
                completion,
                ..
            } if time.ticks() == 1234 => {
                completion
                    .send(Ok(()))
                    .map_err(|_| "position acknowledgement")?;
            }
            other => return Err(format!("unexpected position update: {other:?}").into()),
        }
        match incoming.recv().await.ok_or("missing duration read")? {
            AxisRequest::PlaybackProperty {
                property: MediaProperty::Duration,
                completion,
            } => completion
                .send(Ok(10.0_f64.to_bits()))
                .map_err(|_| "duration read acknowledgement")?,
            other => return Err(format!("unexpected duration read: {other:?}").into()),
        }
        match incoming.recv().await.ok_or("missing script assignment")? {
            AxisRequest::AssignScripts {
                scripts,
                completion,
                ..
            } => {
                let [(AxisId::STROKE, Some(resource))] = scripts.as_slice() else {
                    return Err("missing stroke resource".into());
                };
                let frames = resource.keyframes.as_ref().ok_or("missing keyframes")?;
                assert_eq!(frames.len(), 2);
                assert_eq!((frames[0].position, frames[0].value), (0.0, 0.25));
                assert_eq!((frames[1].position, frames[1].value), (1.0, 0.75));
                let chapters = resource.chapters.as_ref().ok_or("missing chapters")?;
                assert_eq!(
                    chapters[0]
                        .name
                        .as_ref()
                        .ok_or("missing name")?
                        .to_utf8_lossy(),
                    "Section"
                );
                completion
                    .send(Ok(()))
                    .map_err(|_| "script acknowledgement")?;
            }
            other => return Err(format!("unexpected script assignment: {other:?}").into()),
        }
        Ok::<(), Box<dyn Error>>(())
    };
    let plugin_events = async {
        let manifest = host.load_headless(&plugin).await?;
        assert_eq!(manifest.name.as_deref(), Some("Managed controls"));
        let markup = host.view().await?.ok_or("missing programmatic view")?;
        let [status, checkbox, slider, choice, button] = markup.content[0].children.as_slice()
        else {
            return Err("unexpected programmatic controls".into());
        };
        assert!(matches!(slider.kind, ViewKind::Slider));
        assert!(matches!(choice.kind, ViewKind::Select));
        let status = status.binding.as_deref().ok_or("missing text binding")?;
        let checkbox = checkbox
            .binding
            .as_deref()
            .ok_or("missing checkbox binding")?;
        let slider = slider.binding.as_deref().ok_or("missing slider binding")?;
        let choice = choice
            .binding
            .as_deref()
            .ok_or("missing selection binding")?;
        assert!(host.subscribes_to_media_controls().await?);
        host.notify_media_control(None, PlaybackControl::Seek(TimeSpan::from_ticks(1234)))
            .await?;
        assert!(host.toggle_view_checkbox(checkbox, false).await?);
        assert_eq!(
            values.borrow()[status]
                .as_ref()
                .and_then(|value| value.as_text()),
            Some("Disabled")
        );
        assert!(
            host.set_view_value(slider, ViewValue::Position(2.6))
                .await?
        );
        assert_eq!(
            values.borrow()[status]
                .as_ref()
                .and_then(|value| value.as_text()),
            Some("Slider 2.5")
        );
        assert!(host.set_view_value(choice, ViewValue::Index(1)).await?);
        assert!(
            host.invoke_view_action(button.action.as_deref().ok_or("missing button action")?)
                .await?
        );
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            values.wait_for(|bindings| {
                bindings[status].as_ref().and_then(|value| value.as_text()) == Some("Assigned")
            }),
        )
        .await??;
        host.shutdown().await?;
        Ok::<(), Box<dyn Error>>(())
    };
    tokio::try_join!(controller, plugin_events)?;
    Ok(())
}
