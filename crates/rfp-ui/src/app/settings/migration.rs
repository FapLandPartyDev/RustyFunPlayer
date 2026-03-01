use std::io;

use jiff::Timestamp;
use rfp_adapters::storage::SettingsFile;
use rfp_core::device::DeviceDefinition;
use serde::{Deserialize, de::DeserializeOwned};

use super::{AppOrientation, DesktopSettings, SETTINGS_SCHEMA};
use crate::{
    app::{
        device_catalog::DeviceCatalog, errors::ErrorDisplay, shortcuts::LegacyShortcuts,
        window_location::WindowLocation,
    },
    logging::{self, LogLevel},
};

mod historical;
mod motion;
mod outputs;
mod preferences;
mod providers;
mod script;
mod sources;
use outputs::LegacyOutputs;
use script::LegacyScript;
use sources::LegacySources;

const LEGACY_FILE: &str = "MultiFunPlayer.config.json";

#[derive(Deserialize)]
struct Version {
    schema: Option<u32>,
    #[serde(rename = "ConfigVersion")]
    legacy: Option<u32>,
}

impl DesktopSettings {
    pub fn load(storage: &SettingsFile) -> io::Result<Self> {
        let Some(input) = PendingSettings::read(storage)? else {
            return Ok(Self::default());
        };
        if input.previous.is_none() {
            return Ok(input.settings);
        }

        let _lock = storage.exclusive_lock()?;
        // A second desktop may have completed the same migration while this
        // one waited. Use its committed file rather than stale pre-lock bytes.
        let Some(input) = PendingSettings::read(storage)? else {
            return Ok(Self::default());
        };
        if let Some((source, version)) = input.previous {
            input.settings.validate()?;
            let mut nonce = [0; 8];
            getrandom::fill(&mut nonce).map_err(|error| io::Error::other(error.to_string()))?;
            let timestamp = Timestamp::now().strftime("%Y-%m-%dT%H%M%S%.9fZ");
            let archive = format!(
                "settings-before-{source}-{version}-{timestamp}-{:016x}.json",
                u64::from_ne_bytes(nonce)
            );
            // A failed archive leaves the last valid profile in place.
            SettingsFile::new(storage.path().with_file_name(archive)).save_bytes(&input.bytes)?;
            storage.save(&input.settings)?;
        }
        Ok(input.settings)
    }

    pub fn save(&self, storage: &SettingsFile) -> io::Result<()> {
        let _lock = storage.exclusive_lock()?;
        storage.save(self)
    }
}

struct PendingSettings {
    settings: DesktopSettings,
    previous: Option<(&'static str, u32)>,
    bytes: Vec<u8>,
}

impl PendingSettings {
    fn read(storage: &SettingsFile) -> io::Result<Option<Self>> {
        let native = storage.read_bytes()?;
        let from_other_path = native.is_none();
        let bytes = match native {
            Some(bytes) => bytes,
            None => {
                let legacy = SettingsFile::new(storage.path().with_file_name(LEGACY_FILE));
                let Some(bytes) = legacy.read_bytes()? else {
                    return Ok(None);
                };
                bytes
            }
        };
        let json = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        let version: Version = decode(json)?;
        let (settings, previous) = match (version.schema, version.legacy) {
            (None, Some(version)) => (
                DesktopSettings::try_from(decode_legacy(json, version)?)?,
                Some(("legacy", version)),
            ),
            (Some(schema), _) if schema < SETTINGS_SCHEMA && !from_other_path => {
                let mut settings: serde_json::Value = decode(json)?;
                drop_zoom_player(&mut settings);
                let mut settings: DesktopSettings = serde_json::from_value(settings)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                settings.schema = SETTINGS_SCHEMA;
                (settings, Some(("desktop", schema)))
            }
            _ if !from_other_path => (decode(json)?, None),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Original configuration has no ConfigVersion",
                ));
            }
        };
        Ok(Some(Self {
            settings,
            previous,
            bytes,
        }))
    }
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> io::Result<T> {
    serde_json::from_slice(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Zoom Player support was removed in schema 20261124. Drop its sources so
/// the rest of an older profile still loads; a selected Zoom Player falls
/// back to the default source.
fn drop_zoom_player(settings: &mut serde_json::Value) {
    use serde_json::Value;

    let Some(settings) = settings.as_object_mut() else {
        return;
    };
    let zoom = |key: &str| key == "zoom" || key.starts_with("zoom:");
    settings.remove("zoom");
    if let Some(instances) = settings
        .get_mut("source_instances")
        .and_then(Value::as_object_mut)
    {
        instances.remove("zoom");
    }
    if settings.get("selected_source").and_then(Value::as_str) == Some("zoom") {
        settings.remove("selected_source");
        settings.remove("selected_source_index");
    }
    for key in [
        "source_names",
        "source_launch",
        "source_icons",
        "integration_device_ranges",
    ] {
        if let Some(map) = settings.get_mut(key).and_then(Value::as_object_mut) {
            map.retain(|key, _| !zoom(key));
        }
    }
    if let Some(order) = settings
        .get_mut("source_order")
        .and_then(Value::as_array_mut)
    {
        order.retain(|id| !id.as_str().is_some_and(zoom));
    }
}

fn decode_legacy(bytes: &[u8], version: u32) -> io::Result<LegacyGeneral> {
    if version > historical::FINAL_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Unsupported original settings ConfigVersion {version}"),
        ));
    }
    if version == historical::FINAL_VERSION {
        return decode(bytes);
    }
    let mut profile = decode(bytes)?;
    historical::normalize(&mut profile, version);
    serde_json::from_value(profile)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyGeneral {
    always_on_top: bool,
    allow_window_resize: bool,
    remember_window_location: bool,
    app_orientation: String,
    error_display_type: String,
    log_level: String,
    #[serde(rename = "EnableUILogging")]
    enable_ui_logging: bool,
    enable_json_logging: bool,
    #[serde(deserialize_with = "legacy_coordinate")]
    window_left: Option<f32>,
    #[serde(deserialize_with = "legacy_coordinate")]
    window_top: Option<f32>,
    #[serde(deserialize_with = "legacy_coordinate")]
    window_height: Option<f32>,
    devices: Option<Vec<DeviceDefinition>>,
    selected_device: Option<String>,
    #[serde(rename = "OutputTarget")]
    output_targets: Option<LegacyOutputs>,
    #[serde(rename = "MediaSource")]
    media_sources: Option<LegacySources>,
    script: Option<LegacyScript>,
    #[serde(rename = "Shortcut")]
    shortcuts: Option<LegacyShortcuts>,
    #[serde(rename = "MotionProvider")]
    motion_providers: Option<providers::LegacyProviders>,
    input: Option<preferences::LegacyInput>,
    theme: Option<preferences::LegacyTheme>,
}

fn legacy_coordinate<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<f32>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Position {
        Number(f32),
        Sentinel(String),
    }

    match Option::<Position>::deserialize(input)? {
        None => Ok(None),
        Some(Position::Number(value)) => Ok(value.is_finite().then_some(value)),
        Some(Position::Sentinel(value))
            if matches!(value.as_str(), "NaN" | "Infinity" | "-Infinity") =>
        {
            Ok(None)
        }
        Some(Position::Sentinel(_)) => {
            Err(serde::de::Error::custom("invalid saved window coordinate"))
        }
    }
}

impl TryFrom<LegacyGeneral> for DesktopSettings {
    type Error = io::Error;

    fn try_from(settings: LegacyGeneral) -> io::Result<Self> {
        let mut imported = Self {
            devices: DeviceCatalog::import_original(
                settings.devices.unwrap_or_default(),
                settings.selected_device,
            ),
            always_on_top: settings.always_on_top,
            allow_window_resize: settings.allow_window_resize,
            orientation: if settings.app_orientation.eq_ignore_ascii_case("horizontal") {
                AppOrientation::Horizontal
            } else {
                AppOrientation::Vertical
            },
            error_display: match settings.error_display_type.to_ascii_lowercase().as_str() {
                "none" => ErrorDisplay::None,
                "dialog" => ErrorDisplay::Dialog,
                _ => ErrorDisplay::Snackbar,
            },
            logging: logging::Preferences {
                level: LogLevel::ALL
                    .into_iter()
                    .find(|level| level.label().eq_ignore_ascii_case(&settings.log_level))
                    .unwrap_or_default(),
                ui: settings.enable_ui_logging,
                json: settings.enable_json_logging,
            },
            window_location: WindowLocation::from_saved(
                settings.remember_window_location,
                settings
                    .window_left
                    .zip(settings.window_top)
                    .map(|(left, top)| [left, top]),
            ),
            window_height: settings
                .window_height
                .filter(|height| height.is_finite() && *height >= 300.0),
            ..Self::default()
        };
        if let Some(outputs) = settings.output_targets {
            outputs.apply(&mut imported)?;
        }
        if let Some(sources) = settings.media_sources {
            sources.apply(&mut imported);
        }
        if let Some(script) = settings.script {
            script.apply(&mut imported);
        }
        if let Some(providers) = settings.motion_providers {
            providers.apply(&mut imported);
        }
        if let Some(shortcuts) = settings.shortcuts {
            shortcuts.apply(&mut imported);
        }
        if let Some(input) = settings.input {
            input.apply(&mut imported.shortcuts);
        }
        if let Some(theme) = settings.theme {
            imported.theme = theme.into_native();
        }
        Ok(imported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::settings::{OutputId, OutputKind, SerialParity, SourceKind, TCodeUpdateMode};
    use serde_json::json;
    use std::fs;

    pub(super) fn archives(storage: &SettingsFile) -> io::Result<Vec<std::path::PathBuf>> {
        Ok(fs::read_dir(
            storage
                .path()
                .parent()
                .ok_or_else(|| io::Error::other("no settings directory"))?,
        )?
        .collect::<io::Result<Vec<_>>>()?
        .into_iter()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("settings-before-")
        })
        .map(|entry| entry.path())
        .collect())
    }

    #[test]
    fn early_profiles_import_portable_bindings_without_arming_outputs() -> io::Result<()> {
        let keyboard = json!({
            "$type": "MultiFunPlayer.Input.RawInput.KeyboardGestureDescriptor, MultiFunPlayer",
            "Keys": ["LeftCtrl", "K"]
        });
        let mouse = |kind: &str, name: &str| {
            json!({
                "$type": format!("MultiFunPlayer.Input.RawInput.Mouse{kind}GestureDescriptor, MultiFunPlayer"),
                (kind): name
            })
        };
        let tcode = |kind: &str, name: &str| {
            json!({
                "$type": format!("MultiFunPlayer.Input.TCode.TCode{kind}GestureDescriptor, MultiFunPlayer"),
                (kind): name
            })
        };
        let scalar = |kind: &str, value: serde_json::Value| json!({"$type": format!("System.{kind}, System.Private.CoreLib"), "Value": value});
        let stroke =
            || json!({"$type": "MultiFunPlayer.Common.DeviceAxis, MultiFunPlayer", "Value": "L0"});
        let action = |descriptor: &str, args: Vec<serde_json::Value>| json!({"Descriptor": descriptor, "Settings": args});
        let profile = json!({
            "ConfigVersion": 2,
            "VideoSource": {
                "ActiveItem": "MPV",
                "MPV": {"AutoStartEnabled": false},
                "Emby": {"ServerEndpoint": "emby.example.test:8096", "ApiKey": "private-older-profile-fixture"}
            },
            "Input": {"RawInput": {"VirtualMouseWidth": 740, "VirtualWheelHeight": 45}},
            "OutputTarget": {
                "ActiveItem": "Network",
                "Network": {
                    "Protocol": "Tcp", "Endpoint": "[::1]:9876", "AutoConnectEnabled": true,
                    "UpdateInterval": 25, "AxisSettings": {"L0": {"Minimum": 20, "Maximum": 80}}
                }
            },
            "Script": {"AxisSettings": {"L0": {"Inverted": true, "Scale": 125}}},
            "Shortcuts": {"Bindings": [
                {"Gesture": keyboard, "Enabled": false, "Actions": [
                    action("Video::PlayPause::Toggle", vec![]),
                    action("Axis::SmartLimitEnabled::Toggle", vec![stroke()]),
                    action("Emby::Endpoint::Set", vec![scalar("String", json!("emby.example.test:8096"))]),
                    action("Plex::ServerBaseUri::Set", vec![scalar("String", json!("[::1]:32400"))]),
                    action("Video::Speed::Set", vec![scalar("Single", json!(125))]),
                    action("Network::Axis::Range::Minimum::Set", vec![stroke(), scalar("Int32", json!(25))])
                ]},
                {"Gesture": tcode("Button", "Pause"), "Actions": [
                    action("Shortcut::Enabled::Toggle", vec![keyboard])
                ]},
                {"Gesture": tcode("Axis", "Lever"), "Actions": [
                    action("Axis::Value::Drive", vec![stroke()])
                ]},
                {"Gesture": mouse("Button", "Right"), "Actions": [
                    action("Video::PlayPause::Toggle", vec![])
                ]},
                {"Gesture": mouse("Axis", "MouseWheel"), "Actions": [
                    action("Axis::Value::Drive", vec![stroke()])
                ]},
                {"Gesture": mouse("Button", "Middle"), "Name": "Unsupported", "Actions": [
                    action("Video::PlayPause::Toggle", vec![]),
                    action("Plugin::DoSomething", vec![])
                ]},
                {"Gesture": tcode("Button", "Unsupported reference"), "Actions": [
                    action("Shortcut::Enabled::Toggle", vec![mouse("Button", "Middle")])
                ]},
                {"Gesture": tcode("Button", "Ambiguous shape"), "PressOnly": true, "Actions": [
                    action("Video::PlayPause::Toggle", vec![])
                ]}
            ]}
        });
        let dir = tempfile::tempdir()?;
        let storage = SettingsFile::new(dir.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        let mut original = b"\xEF\xBB\xBF".to_vec();
        original.extend(serde_json::to_vec_pretty(&profile)?);
        fs::write(&legacy, &original)?;

        let settings = DesktopSettings::load(&storage)?;
        assert_eq!(settings.selected_source, SourceKind::Mpv);
        assert!(settings.mpv_auto_start);
        let native: serde_json::Value = decode(&fs::read(storage.path())?)?;
        assert_eq!(native["emby"]["endpoint"], "http://emby.example.test:8096/");
        assert_eq!(native["emby"]["saved_key"], false);
        assert!(!native.to_string().contains("private-older-profile-fixture"));
        assert_eq!(settings.shortcuts.mouse.width, 740);
        assert_eq!(settings.shortcuts.mouse.wheel_height, 45);
        assert_eq!(settings.output_order, [OutputId::from(OutputKind::Tcp)]);
        assert_eq!(settings.tcp.endpoint()?, "[::1]:9876");
        assert!(!settings.tcp.auto_connect);
        assert_eq!(settings.tcp.fixed.interval_ms, 25);
        let axis = &settings.tcp.fixed.axes[&rfp_core::axis::AxisId::STROKE];
        assert_eq!((axis.minimum, axis.maximum), (0.2, 0.8));
        let motion = &settings.motion[&rfp_core::axis::AxisId::STROKE];
        assert_eq!(motion.scale, 1.25);
        assert_eq!(settings.inverted_axes, [rfp_core::axis::AxisId::STROKE]);

        let buttons = serde_json::to_value(&settings.shortcuts.buttons)?;
        let Some(bindings) = buttons.as_array() else {
            panic!("button bindings must serialize as an array");
        };
        assert_eq!(bindings.len(), 5);
        assert_eq!(bindings[0]["input_kind"], "keyboard");
        assert_eq!(bindings[0]["trigger"]["kind"], "button_release");
        assert_eq!(bindings[0]["enabled"], false);
        assert_eq!(bindings[0]["name"], "migrated0");
        assert_eq!(
            bindings[0]["actions"],
            json!([
                {"name": "Media::PlayPause::Toggle", "value": null, "enabled": true},
                {"name": "Emby::ServerBaseUri::Set", "value": "http://emby.example.test:8096", "enabled": true},
                {"name": "Plex::ServerBaseUri::Set", "value": "http://[::1]:32400", "enabled": true},
                {"name": "Media::Speed::Set", "value": 1.25, "enabled": true},
                {"name": "TCP/0::Axis::Range::Minimum::Set", "value": {"axis": "L0", "value": 0.25}, "enabled": true}
            ])
        );
        assert_eq!(bindings[1]["button"], "Pause");
        assert_eq!(bindings[1]["actions"][0]["value"], "migrated0");
        assert_eq!(bindings[2]["button"], "Lever");
        assert_eq!(bindings[2]["trigger"]["kind"], "axis_drive");
        assert_eq!(bindings[3]["input_kind"], "mouse");
        assert_eq!(bindings[3]["trigger"]["kind"], "button_release");
        assert_eq!(bindings[4]["input_kind"], "mouse");
        assert_eq!(
            bindings[4]["trigger"],
            json!({"kind": "axis_drive", "mode": "relative", "invert": false})
        );

        let backups = archives(&storage)?;
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&legacy)?, original);
        assert_eq!(fs::read(&backups[0])?, original);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&backups[0])?.permissions().mode() & 0o777,
                0o600
            );
        }
        assert_eq!(
            serde_json::to_value(DesktopSettings::load(&storage)?.shortcuts.buttons)?,
            buttons
        );
        assert_eq!(archives(&storage)?, backups);
        Ok(())
    }

    #[test]
    fn original_media_servers_keep_public_settings_and_archive_credentials_privately()
    -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let legacy = SettingsFile::new(directory.path().join(LEGACY_FILE));
        let original = b"\xef\xbb\xbf{\r\n
            \"ConfigVersion\": 44,
            \"MediaSource\": {
                \"Items\": [\"MPV\", \"Internal\", \"eMbY\", \"Jellyfin\", \"Plex\"],
                \"ActiveItem\": \"pLeX\",
                \"Emby\": {
                    \"ServerBaseUri\": \"https://emby.example.test/media\",
                    \"SelectedDevice\": \"Emby-Device-A\",
                    \"AutoConnectEnabled\": true, \"ApiKey\": \"synthetic-emby-payload\"
                },
                \"Jellyfin\": {
                    \"ServerBaseUri\": \"http://[::1]:8999/jellyfin/\",
                    \"SelectedDevice\": \"Jellyfin-Device-B\",
                    \"AutoConnectEnabled\": false, \"ApiKey\": \"synthetic-jellyfin-payload\"
                },
                \"Plex\": {
                    \"ServerBaseUri\": \"https://plex.example.test:32400\",
                    \"SelectedClient\": \"8\",
                    \"ClientIdentifier\": \"D0BC1C28-e1ad-431a-bcd9-ce1230aa22c9\",
                    \"AutoConnectEnabled\": true, \"PlexToken\": \"synthetic-plex-payload\"
                }
            }
        }\r\n";
        legacy.save_bytes(original)?;
        let settings = DesktopSettings::load(&storage)?;
        assert_eq!(settings.selected_source, SourceKind::Plex);
        assert!(settings.source_visible && settings.internal.visible);
        let saved: serde_json::Value = decode(&fs::read(storage.path())?)?;
        for (name, expected) in [
            (
                "emby",
                json!({
                    "visible": true, "auto_connect": true,
                    "endpoint": "https://emby.example.test/media/",
                    "device_id": "Emby-Device-A", "controller_id": null, "saved_key": false
                }),
            ),
            (
                "jellyfin",
                json!({
                    "visible": true, "auto_connect": false,
                    "endpoint": "http://[::1]:8999/jellyfin/",
                    "device_id": "Jellyfin-Device-B", "controller_id": null, "saved_key": false
                }),
            ),
            (
                "plex",
                json!({
                    "visible": true, "auto_connect": true,
                    "endpoint": "https://plex.example.test:32400/",
                    "device_id": null, "controller_id": "D0BC1C28-e1ad-431a-bcd9-ce1230aa22c9",
                    "saved_key": false
                }),
            ),
        ] {
            assert!(saved[name] == expected, "{name} public settings differ");
        }
        let saved_bytes = fs::read(storage.path())?;
        assert!(
            !saved_bytes
                .windows(b"-payload".len())
                .any(|window| window == b"-payload")
        );
        let backups = archives(&storage)?;
        assert_eq!(backups.len(), 1);
        assert!(fs::read(legacy.path())? == original);
        assert!(fs::read(&backups[0])? == original);
        assert_eq!(
            DesktopSettings::load(&storage)?.selected_source,
            SourceKind::Plex
        );
        assert_eq!(archives(&storage)?, backups);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            for path in [legacy.path(), storage.path(), backups[0].as_path()] {
                assert_eq!(fs::metadata(path)?.permissions().mode() & 0o777, 0o600);
            }
        }
        Ok(())
    }

    #[test]
    fn original_media_servers_validate_endpoints_and_keep_hidden_preferences() -> io::Result<()> {
        let original = br#"{
            "ConfigVersion": 44,
            "MediaSource": {
                "Items": ["JELLYFIN"],
                "ActiveItem": "Emby",
                "Emby": {
                    "ServerBaseUri": "https://emby.example.test/?api_key=synthetic-unsafe-payload",
                    "SelectedDevice": "different-server", "AutoConnectEnabled": true
                },
                "Jellyfin": {
                    "ServerBaseUri": "http://jellyfin.example.test/", "SelectedDevice": " \t "
                },
                "Plex": { "ClientIdentifier": "D0BC1C28-e1ad-431a-bcd9-ce1230aa22cZ" }
            }
        }"#;
        let imported = DesktopSettings::try_from(decode::<LegacyGeneral>(original)?)?;
        assert_eq!(imported.selected_source, SourceKind::Jellyfin);
        let native = serde_json::to_value(imported).map_err(io::Error::other)?;
        assert!(
            native["emby"]
                == json!({
                    "visible": false, "auto_connect": true,
                    "endpoint": "http://127.0.0.1:8096",
                    "device_id": null, "controller_id": null, "saved_key": false
                })
        );
        assert_eq!(
            native["jellyfin"]["endpoint"],
            "http://jellyfin.example.test/"
        );
        assert!(native["jellyfin"]["device_id"].is_null());
        assert_eq!(native["plex"]["endpoint"], "http://127.0.0.1:32400");
        assert!(native["plex"]["controller_id"].is_null());
        Ok(())
    }

    #[test]
    fn original_outputs_keep_chronology_selection_ranges_and_line_settings() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        let source = br#"{
          "ConfigVersion": 44,
          "OutputTarget": {
            "ContentVisible": true, "ScanDelay": 230, "ScanInterval": 1200,
            "ActiveItem": "Serial/1",
            "Items": [
              {"$type": "MultiFunPlayer.OutputTarget.ViewModels.TcpOutputTarget, MultiFunPlayer",
               "$index": 2, "Endpoint": "2001:db8::f:9000", "AutoConnectEnabled": true,
               "AxisSettings": {"L0": {"Minimum": 0.2, "Maximum": 0.8, "Enabled": false}},
               "UpdateContextSettings": {"TCodeThreadFixedUpdateContext": {
                 "UpdateInterval": 25, "UsePreciseSleep": false,
                 "OffloadElapsedTime": true, "SendDirtyValuesOnly": false}}},
              {"$type": "MultiFunPlayer.OutputTarget.ViewModels.SerialOutputTarget, MultiFunPlayer",
               "$index": 1, "BaudRate": 57600, "Parity": "Even", "DtrEnable": false,
               "SelectedSerialPort": "USB\\VID_DEMO", "UpdateType": 1, "ReadTimeout": 125},
              {"$type": "MultiFunPlayer.OutputTarget.ViewModels.SerialOutputTarget, MultiFunPlayer",
               "$index": 1, "BaudRate": 100},
              {"$type": "MultiFunPlayer.OutputTarget.ViewModels.PipeOutputTarget, MultiFunPlayer",
               "$index": 0, "PipeName": "fixture"},
              {"$type": "Rustyfunplayer.Tool.ExtensionTarget, ExtensionFixture", "$index": 5}
            ]
          }
        }"#;
        fs::write(&legacy, source)?;
        let settings = DesktopSettings::load(&storage)?;
        let order = settings.ordered_outputs();
        assert_eq!(
            order,
            [
                OutputId {
                    kind: OutputKind::Tcp,
                    index: 2
                },
                OutputId::serial(1),
                OutputKind::Pipe.into(),
            ]
        );
        assert_eq!(settings.selected_output(&order), OutputId::serial(1));
        assert!(settings.output_is_expanded(OutputId::serial(1)));
        assert_eq!(settings.output_scan.delay_ms, 230);
        assert_eq!(settings.output_scan.interval_ms, 1200);
        let serial = &settings.serial_instances[&1];
        assert_eq!(serial.baud_rate, 57600);
        assert_eq!(serial.line.parity, SerialParity::Even);
        assert!(!serial.line.enable_dtr);
        assert_eq!(serial.line.read_timeout_ms, 125);
        assert_eq!(serial.update_mode, TCodeUpdateMode::Polled);
        assert!(serial.path.as_os_str().is_empty());
        let tcp = &settings.network_instances.tcp[&2];
        assert_eq!(tcp.endpoint()?, "[2001:db8::f]:9000");
        assert!(!tcp.auto_connect && tcp.fixed.offload_elapsed_time);
        assert!(!tcp.fixed.dirty_only && !tcp.fixed.precise);
        assert_eq!(tcp.fixed.interval_ms, 25);
        let range = tcp
            .fixed
            .axes
            .values()
            .next()
            .ok_or_else(|| io::Error::other("no imported range"))?;
        assert!(!range.enabled);
        assert_eq!((range.minimum, range.maximum), (0.2, 0.8));
        assert_eq!(settings.pipe.endpoint()?, "fixture");
        assert_eq!(fs::read(&legacy)?, source);
        let backups = archives(&storage)?;
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0])?, source);
        assert_eq!(DesktopSettings::load(&storage)?.ordered_outputs(), order);
        Ok(())
    }

    #[test]
    fn original_recordings_keep_format_axes_and_index() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        let source = br#"{
            "ConfigVersion": 44,
            "OutputTarget": {
                "ActiveItem": "File/2",
                "Items": [
                    {"$type":"MultiFunPlayer.OutputTarget.ViewModels.FileOutputTarget, MultiFunPlayer",
                     "$index":0, "AutoConnectEnabled":true, "OutputDirectory":"C:\\Recording", "ScriptType":0},
                    {"$type":"MultiFunPlayer.OutputTarget.ViewModels.FileOutputTarget, MultiFunPlayer",
                     "$index":2, "ScriptType":"Csv",
                     "AxisSettings":{"L0":{"Enabled":true,"Minimum":0.25,"Maximum":0.75}},
                     "UpdateContextSettings":{"ThreadFixedUpdateContext":{"UpdateInterval":25,"UsePreciseSleep":false}}}
                ]
            }
        }"#;
        fs::write(&legacy, source)?;
        let settings = DesktopSettings::load(&storage)?;
        let selected = settings.selected_output(&settings.ordered_outputs());
        assert_eq!(
            selected,
            OutputId {
                kind: OutputKind::File,
                index: 2
            }
        );
        assert!(settings.recording.auto_connect);
        #[cfg(unix)]
        assert!(settings.recording.directory.as_os_str().is_empty());
        let csv = &settings.recording_instances[&2];
        assert_eq!(csv.format, super::super::RecordingFormat::Csv);
        assert_eq!(csv.fixed.interval_ms, 25);
        assert!(!csv.fixed.precise);
        let range = csv
            .fixed
            .axes
            .values()
            .next()
            .ok_or_else(|| io::Error::other("Missing recorded axis"))?;
        assert_eq!((range.minimum, range.maximum), (0.25, 0.75));
        assert_eq!(fs::read(&legacy)?, source);
        Ok(())
    }

    #[test]
    fn original_network_sources_restore_portable_settings_and_keep_private_backup() -> io::Result<()>
    {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        let source = br#"{
            "ConfigVersion": 44,
            "MediaSource": {
                "Items": ["mPv", "ofs", "VLC", "mpc-hc", "Whirligig", "DeoVR"],
                "ActiveItem": "ofs", "ContentVisible": true, "ScanDelay": 42, "ScanInterval": 250,
                "MPV": {"AutoConnectEnabled": false},
                "OFS": {"Uri": "ws://[::1]:49001/ofs", "ForceSeek": true, "AutoConnectEnabled": true},
                "VLC": {"Endpoint": "2001:db8::2:48080", "Password": "synthetic-windows-ciphertext", "AutoConnectEnabled": true},
                "MPC-HC": {"Endpoint": "bad/path:123"},
                "Whirligig": {"Endpoint": "Unspecified/localhost:33458", "AutoConnectEnabled": true},
                "DeoVR": {"Endpoint": "InterNetwork/192.168.1.20:23554", "AutoConnectEnabled": true},
                "HereSphere": {"Endpoint": "Unspecified/quest.local:23555"}
            }
        }"#;
        fs::write(&legacy, source)?;
        for _ in 0..2 {
            let saved = DesktopSettings::load(&storage)?;
            assert_eq!(saved.selected_source, crate::app::settings::SourceKind::Ofs);
            assert!(saved.source_expanded && saved.source_visible && !saved.mpv_auto_connect);
            assert_eq!(
                (saved.source_scan.delay_ms, saved.source_scan.interval_ms),
                (42, 250)
            );
            assert!(saved.ofs.visible && saved.ofs.auto_connect && saved.ofs.force_seek);
            assert_eq!(saved.ofs.endpoint, "ws://[::1]:49001/ofs");
            assert!(saved.vlc.visible && saved.vlc.auto_connect && !saved.vlc.saved_password);
            assert_eq!(saved.vlc.endpoint, "[2001:db8::2]:48080");
            assert!(saved.mpc.visible && !saved.mpc.auto_connect && saved.mpc.endpoint.is_empty());
            assert!(saved.whirligig.visible && saved.whirligig.auto_connect);
            assert_eq!(saved.whirligig.endpoint, "localhost:33458");
            assert!(saved.deovr.visible && saved.deovr.auto_connect);
            assert_eq!(saved.deovr.endpoint, "192.168.1.20:23554");
            assert!(!saved.heresphere.visible && !saved.heresphere.auto_connect);
            assert_eq!(saved.heresphere.endpoint, "quest.local:23555");
        }
        assert!(
            !String::from_utf8_lossy(&fs::read(storage.path())?)
                .contains("synthetic-windows-ciphertext")
        );
        assert_eq!(fs::read(legacy)?, source);
        let backups = archives(&storage)?;
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0])?, source);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&backups[0])?.permissions().mode() & 0o777,
                0o600
            );
        }
        Ok(())
    }

    #[test]
    fn invalid_original_ofs_authority_does_not_replace_the_default() -> serde_json::Result<()> {
        for endpoint in [
            "ws://127.0.0.1:65536/ofs",
            "ws://[zzz::bad]:9010/ofs",
            "ws://username:password@localhost:9010/ofs",
        ] {
            let original: LegacySources = serde_json::from_value(serde_json::json!({
                "OFS": {"Uri": endpoint, "AutoConnectEnabled": true},
            }))?;
            let mut settings = DesktopSettings::default();
            original.apply(&mut settings);
            assert!(settings.ofs.auto_connect);
            assert_eq!(
                settings.ofs.endpoint,
                rfp_adapters::sources::ofs::DEFAULT_ENDPOINT
            );
        }
        Ok(())
    }

    #[test]
    fn original_devices_keep_saved_precision_and_enabled_axes() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        let source = br#"{
            "ConfigVersion": 44,
            "SelectedDevice": "tcode-0.2",
            "Devices": [
                {"Name": "TCode-0.2", "IsDefault": true, "OutputPrecision": 9,
                 "Axes": [{"Name":"L0", "Enabled":false}, {"Name":"V0", "Enabled":true}]},
                {"Name": "Preset", "OutputPrecision": 6, "Axes": [
                 {"Name":"A2", "FriendlyName":"Probe", "DefaultValue":0.25, "Enabled":true,
                  "FunscriptNames":["alternate"]}]}
            ]
        }"#;
        fs::write(&legacy, source)?;
        let imported = DesktopSettings::load(&storage)?;
        let (preset, recovery) = imported.devices.active();
        assert!(!recovery);
        assert_eq!(preset.name.as_deref(), Some("TCode-0.2"));
        assert_eq!(preset.output_precision, 3);
        let axes = preset.active_axes().map_err(io::Error::other)?;
        assert!(!axes.iter().any(|(axis, _)| axis.as_bytes() == b"L0"));
        assert!(
            axes.iter()
                .any(|(axis, value)| axis.as_bytes() == b"V0" && value.default_value == 0.0)
        );
        let mut devices = imported.devices.devices();
        devices.select("Preset");
        let (custom, recovery) = devices.catalog().active();
        assert!(!recovery);
        assert_eq!(custom.output_precision, 6);
        let axes = custom.active_axes().map_err(io::Error::other)?;
        assert_eq!(axes.len(), 1);
        assert_eq!(axes[0].0.as_bytes(), b"A2");
        assert_eq!(axes[0].1.default_value.to_bits(), 0.25_f64.to_bits());
        let aliases = axes[0].1.funscript_names.as_deref();
        assert_eq!(aliases, Some([Some("alternate".to_owned())].as_slice()));
        assert_eq!(fs::read(&legacy)?, source);
        Ok(())
    }

    #[test]
    fn original_handy_and_buttplug_keep_indexed_profiles_and_disarm_outputs() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        let source = br#"{
            "ConfigVersion": 44,
            "OutputTarget": {
                "ContentVisible": true, "ActiveItem": "Buttplug.io/4",
                "Items": [
                    {"$type":"MultiFunPlayer.OutputTarget.ViewModels.TheHandyOutputTarget, MultiFunPlayer",
                     "$index":2, "SourceAxis":"L1", "ConnectionKey":"fixture-dpapi",
                     "AutoConnectEnabled":true, "UnknownField":"fixture-private-extra",
                     "AxisSettings":{"L0":{"Enabled":true,"Minimum":0.1,"Maximum":0.9},
                                     "L1":{"Enabled":false,"Minimum":0.25,"Maximum":0.75}},
                     "UpdateContextSettings":{"AsyncPolledUpdateContext":{}}},
                    {"$type":"MultiFunPlayer.OutputTarget.ViewModels.ButtplugOutputTarget, MultiFunPlayer",
                     "$index":4, "Endpoint":"2001:db8::4:12345", "AutoConnectEnabled":true,
                     "AxisSettings":{"L0":{"Enabled":false,"Minimum":0.2,"Maximum":0.8}},
                     "UpdateContextSettings":{"AsyncFixedUpdateContext":{"UpdateInterval":37},
                                              "AsyncPolledUpdateContext":{}},
                     "DeviceSettings":[
                         {"DeviceName":"Fixture Device","DeviceIndex":7,"SourceAxis":"L0",
                          "ActuatorType":"Vibrate","ActuatorIndex":2,"UpdateType":"PolledUpdate",
                          "UnknownField":"fixture-private-mapping"},
                         {"DeviceName":"Fixture Device","DeviceIndex":7,"SourceAxis":"L1",
                          "ActuatorType":3,"ActuatorIndex":1,"UpdateType":0}]},
                    {"$type":"MultiFunPlayer.OutputTarget.ViewModels.TheHandyOutputTarget, MultiFunPlayer",
                     "$index":0, "SourceAxis":null, "ConnectionKey":"fixture-plaintext"},
                    {"$type":"MultiFunPlayer.OutputTarget.ViewModels.ButtplugOutputTarget, MultiFunPlayer",
                     "$index":0, "Endpoint":"intiface.example:9000", "DeviceSettings":[]},
                    {"$type":"MultiFunPlayer.OutputTarget.ViewModels.TheHandyOutputTarget, MultiFunPlayer",
                     "$index":2, "SourceAxis":"L0"}
                ]
            }
        }"#;
        fs::write(&legacy, source)?;
        let settings = DesktopSettings::load(&storage)?;
        let handy_id = OutputId {
            kind: OutputKind::Handy,
            index: 2,
        };
        let buttplug_id = OutputId {
            kind: OutputKind::Buttplug,
            index: 4,
        };
        let order = [
            handy_id,
            buttplug_id,
            OutputKind::Handy.into(),
            OutputKind::Buttplug.into(),
        ];
        assert_eq!(settings.ordered_outputs(), order);
        assert_eq!(settings.selected_output(&order), buttplug_id);
        assert!(settings.output_is_expanded(buttplug_id));

        let bytes = fs::read(storage.path())?;
        let native: serde_json::Value = decode(&bytes)?;
        let handy = &native["handy_instances"]["2"];
        assert_eq!(handy["axis"], "L1");
        assert_eq!(handy["mode"], "hdsp");
        assert_eq!(handy["auto_connect"], false);
        assert_eq!(handy["saved_key"], false);
        assert_eq!(
            handy["axes"],
            json!({
                "L0": {"enabled": true, "minimum": 0.1, "maximum": 0.9},
                "L1": {"enabled": false, "minimum": 0.25, "maximum": 0.75},
            })
        );
        assert!(native["handy"]["axis"].is_null());
        assert_eq!(native["handy"]["saved_key"], false);
        let buttplug = &native["buttplug_instances"]["4"];
        assert_eq!(buttplug["endpoint"], "ws://[2001:db8::4]:12345");
        assert_eq!(buttplug["auto_connect"], false);
        assert_eq!(buttplug["interval_ms"], 37);
        assert_eq!(
            buttplug["axes"]["L0"],
            json!({"enabled": false, "minimum": 0.2, "maximum": 0.8})
        );
        assert_eq!(
            buttplug["mappings"],
            json!([
                {"destination":{"device_index":7,"actuator":{"index":2,"kind":{"scalar":"Vibrate"}}},
                 "device_name":"Fixture Device","axis":"L0","mode":"polled"},
                {"destination":{"device_index":7,"actuator":{"index":1,"kind":{"scalar":"Oscillate"}}},
                 "device_name":"Fixture Device","axis":"L1","mode":"fixed"}
            ])
        );
        assert_eq!(native["buttplug"]["endpoint"], "ws://intiface.example:9000");
        assert_eq!(native["buttplug"]["interval_ms"], 50);
        let native_text = String::from_utf8_lossy(&bytes);
        for excluded in [
            "ConnectionKey",
            "fixture-dpapi",
            "fixture-plaintext",
            "fixture-private",
            "UnknownField",
        ] {
            assert!(!native_text.contains(excluded));
        }

        let backups = archives(&storage)?;
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0])?, source);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&backups[0])?.permissions().mode() & 0o777,
                0o600
            );
        }
        assert_eq!(fs::read(&legacy)?, source);
        let reloaded = DesktopSettings::load(&storage)?;
        assert_eq!(reloaded.ordered_outputs(), order);
        assert_eq!(reloaded.selected_output(&order), buttplug_id);
        assert_eq!(archives(&storage)?.len(), 1);
        Ok(())
    }

    #[test]
    fn original_buttplug_omits_ambiguous_actuators_and_conflicting_mappings() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let source = br#"{
            "ConfigVersion":44,
            "OutputTarget":{"Items":[
                {"$type":"MultiFunPlayer.OutputTarget.ViewModels.ButtplugOutputTarget, MultiFunPlayer",
                 "$index":0, "Endpoint":"127.0.0.1:12345", "DeviceSettings":[
                    {"DeviceName":"Fixture","DeviceIndex":7,"SourceAxis":"L0",
                     "ActuatorType":"Position","ActuatorIndex":0,"UpdateType":"FixedUpdate"},
                    {"DeviceName":"Fixture","DeviceIndex":7,"SourceAxis":"L0",
                     "ActuatorType":2,"ActuatorIndex":0,"UpdateType":"FixedUpdate"},
                    {"DeviceName":"Fixture","DeviceIndex":7,"SourceAxis":"L0",
                     "ActuatorType":"Vibrate","ActuatorIndex":1,"UpdateType":"FixedUpdate"},
                    {"DeviceName":"Fixture","DeviceIndex":7,"SourceAxis":"L1",
                     "ActuatorType":"Vibrate","ActuatorIndex":1,"UpdateType":"PolledUpdate"},
                    {"DeviceName":"Fixture","DeviceIndex":7,"SourceAxis":null,
                     "ActuatorType":"Inflate","ActuatorIndex":2,"UpdateType":"FixedUpdate"},
                    {"DeviceName":"Fixture","DeviceIndex":7,"SourceAxis":"L0",
                     "ActuatorType":"FutureType","ActuatorIndex":3,"UpdateType":"FixedUpdate"},
                    {"DeviceName":"Fixture","DeviceIndex":7,"SourceAxis":"L0",
                     "ActuatorType":"Oscillate","ActuatorIndex":4,"UpdateType":"FutureMode"},
                    {"DeviceName":"Fixture","DeviceIndex":7,"SourceAxis":"L0",
                     "ActuatorType":"Constrict","ActuatorIndex":5,"UpdateType":"FixedUpdate"}
                 ]}
            ]}
        }"#;
        fs::write(storage.path().with_file_name(LEGACY_FILE), source)?;
        DesktopSettings::load(&storage)?;
        let native: serde_json::Value = decode(&fs::read(storage.path())?)?;
        assert_eq!(
            native["buttplug"]["mappings"],
            json!([
                {"destination":{"device_index":7,"actuator":{"index":5,"kind":{"scalar":"Constrict"}}},
                 "device_name":"Fixture","axis":"L0","mode":"fixed"}
            ])
        );
        assert_eq!(fs::read(&archives(&storage)?[0])?, source);
        Ok(())
    }

    #[test]
    fn original_buttplug_rejects_an_unsafe_endpoint_or_unrepresentable_interval() -> io::Result<()>
    {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        for (endpoint, interval) in [
            ("demo:secret@intiface.example:12345", 50),
            ("intiface.example:12345/?token=secret", 50),
            ("intiface.example:12345", 201),
        ] {
            let source = serde_json::to_vec(&json!({
                "ConfigVersion": 44,
                "OutputTarget": {"Items": [{
                    "$type": "MultiFunPlayer.OutputTarget.ViewModels.ButtplugOutputTarget, MultiFunPlayer",
                    "$index": 2, "Endpoint": endpoint,
                    "UpdateContextSettings": {"AsyncFixedUpdateContext": {"UpdateInterval": interval}},
                }]},
            }))?;
            fs::write(&legacy, &source)?;
            let Err(error) = DesktopSettings::load(&storage) else {
                panic!("invalid original endpoint or interval was accepted");
            };
            assert!(!error.to_string().contains("secret"));
            assert_eq!(fs::read(&legacy)?, source);
            assert!(!storage.path().exists());
            assert!(archives(&storage)?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn future_original_profile_is_left_in_place() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        let original = br#"{"ConfigVersion":45,"AppOrientation":"Horizontal"}"#;
        fs::write(&legacy, original)?;
        let Err(error) = DesktopSettings::load(&storage) else {
            panic!("unknown future original profile was accepted");
        };
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(&legacy)?, original);
        assert!(!storage.path().exists());
        assert!(archives(&storage)?.is_empty());
        Ok(())
    }

    #[test]
    fn invalid_original_output_leaves_its_source_intact() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let storage = SettingsFile::new(temporary.path().join("settings.json"));
        let legacy = storage.path().with_file_name(LEGACY_FILE);
        let bad_range = br#"{
            "ConfigVersion": 44,
            "OutputTarget": {"Items": [{
                "$type": "MultiFunPlayer.OutputTarget.ViewModels.UdpOutputTarget, MultiFunPlayer",
                "$index": 0, "Endpoint": "127.0.0.1:8080",
                "AxisSettings": {"L0": {"Minimum": 0.8, "Maximum": 0.2}}
            }]}
        }"#;
        let bad_endpoint = br#"{
            "ConfigVersion": 44,
            "OutputTarget": {"Items": [{
                "$type": "MultiFunPlayer.OutputTarget.ViewModels.UdpOutputTarget, MultiFunPlayer",
                "$index": 0, "Endpoint": "[:::]:8080"
            }]}
        }"#;
        for source in [bad_range.as_slice(), bad_endpoint.as_slice()] {
            fs::write(&legacy, source)?;
            assert!(DesktopSettings::load(&storage).is_err());
            assert_eq!(fs::read(&legacy)?, source);
            assert!(!storage.path().exists());
            assert!(archives(&storage)?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn native_upgrade_backs_up_exact_bytes_once_and_keeps_signed_zero() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let original =
            b"{ \"schema\": 1, \"global_offset\": -0.0, \"orientation\": \"horizontal\" }";
        fs::write(storage.path(), original)?;
        let upgraded = DesktopSettings::load(&storage)?;
        assert_eq!(upgraded.schema, SETTINGS_SCHEMA);
        assert_eq!(upgraded.global_offset.to_bits(), (-0.0_f64).to_bits());
        assert_eq!(upgraded.orientation, AppOrientation::Horizontal);
        let backup = archives(&storage)?;
        assert_eq!(backup.len(), 1);
        assert_eq!(fs::read(&backup[0])?, original);
        assert_eq!(DesktopSettings::load(&storage)?.schema, SETTINGS_SCHEMA);
        assert_eq!(archives(&storage)?, backup);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            for path in [backup[0].as_path(), storage.path()] {
                assert_eq!(fs::metadata(path)?.permissions().mode() & 0o777, 0o600);
            }
        }
        Ok(())
    }

    #[test]
    fn native_upgrade_drops_removed_zoom_player_sources() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let original = serde_json::json!({
            "schema": 20261120,
            "selected_source": "zoom",
            "selected_source_index": 2,
            "zoom": { "visible": true, "endpoint": "127.0.0.1:4769" },
            "whirligig": { "visible": true },
            "source_instances": { "zoom": { "2": { "visible": true } } },
            "source_names": { "zoom": "Living room", "zoom:2": "Office", "vlc": "Desk" },
            "source_order": ["zoom:2", "vlc", "zoom"],
            "integration_device_ranges": { "zoom": [], "vlc": [] },
        });
        let original = serde_json::to_vec(&original)?;
        fs::write(storage.path(), &original)?;
        let upgraded = DesktopSettings::load(&storage)?;
        assert_eq!(upgraded.schema, SETTINGS_SCHEMA);
        assert_eq!(upgraded.selected_source, super::super::SourceKind::Mpv);
        assert_eq!(upgraded.selected_source_index, 0);
        assert!(upgraded.whirligig.visible);
        assert!(upgraded.source_instances.is_empty());
        let vlc = super::super::SourceId::from(super::super::SourceKind::Vlc);
        assert_eq!(upgraded.source_order, [vlc]);
        assert_eq!(
            upgraded.source_names.into_iter().collect::<Vec<_>>(),
            [(vlc, "Desk".to_owned())]
        );
        assert_eq!(upgraded.integration_device_ranges.len(), 1);
        let backup = archives(&storage)?;
        assert_eq!(backup.len(), 1);
        assert_eq!(fs::read(&backup[0])?, original);
        Ok(())
    }

    #[test]
    fn original_general_import_preserves_the_original_configuration() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let legacy = directory.path().join(LEGACY_FILE);
        let bytes = b"\xEF\xBB\xBF{
            \"ConfigVersion\": 44,
            \"AppOrientation\": \"Horizontal\",
            \"EnableUILogging\": true,
            \"EnableJsonLogging\": true,
            \"LogLevel\": \"Warn\",
            \"ErrorDisplayType\": \"Dialog\",
            \"AllowWindowResize\": true,
            \"WindowHeight\": 650,
            \"AlwaysOnTop\": true,
            \"RememberWindowLocation\": true,
            \"WindowLeft\": 20,
            \"WindowTop\": 100,
            \"MediaSource\": { \"MPV\": { \"Endpoint\": \"Windows named pipe\" } }
        }";
        fs::write(&legacy, bytes)?;
        let imported = DesktopSettings::load(&storage)?;
        assert_eq!(imported.orientation, AppOrientation::Horizontal);
        assert_eq!(imported.error_display, ErrorDisplay::Dialog);
        assert_eq!(imported.logging.level, LogLevel::Warn);
        assert!(imported.logging.ui && imported.logging.json);
        assert!(imported.always_on_top && imported.allow_window_resize);
        assert!(imported.window_location.remember);
        assert_eq!(imported.window_height, Some(650.0));
        assert_eq!(
            imported.mpv_endpoint,
            DesktopSettings::default().mpv_endpoint
        );
        assert_eq!(fs::read(&legacy)?, bytes);
        let backup = archives(&storage)?;
        assert_eq!(backup.len(), 1);
        assert_eq!(fs::read(&backup[0])?, bytes);
        assert_eq!(
            DesktopSettings::load(&storage)?.orientation,
            AppOrientation::Horizontal
        );
        assert_eq!(archives(&storage)?, backup);
        Ok(())
    }

    #[test]
    fn simultaneous_upgrades_share_one_backup() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let original = br#"{"schema":1,"orientation":"horizontal"}"#;
        fs::write(storage.path(), original)?;
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let migrate = || {
                start.wait();
                DesktopSettings::load(&storage)
            };
            let a = scope.spawn(migrate);
            let b = scope.spawn(migrate);
            for task in [a, b] {
                let settings = task
                    .join()
                    .map_err(|_| io::Error::other("migration thread panicked"))??;
                assert_eq!(settings.schema, SETTINGS_SCHEMA);
                assert_eq!(settings.orientation, AppOrientation::Horizontal);
            }
            Ok::<_, io::Error>(())
        })?;
        let backup = archives(&storage)?;
        assert_eq!(backup.len(), 1);
        assert_eq!(fs::read(&backup[0])?, original);
        Ok(())
    }

    #[test]
    fn legacy_nonfinite_window_geometry_uses_native_defaults() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let legacy = directory.path().join(LEGACY_FILE);
        let original = br#"{"ConfigVersion":44,"WindowLeft":"NaN","WindowTop":"Infinity","WindowHeight":"-Infinity","AppOrientation":"Horizontal"}"#;
        fs::write(&legacy, original)?;
        let settings = DesktopSettings::load(&storage)?;
        assert_eq!(settings.orientation, AppOrientation::Horizontal);
        assert_eq!(settings.window_height, None);
        assert_eq!(fs::read(&legacy)?, original);
        assert_eq!(archives(&storage)?.len(), 1);
        Ok(())
    }

    #[test]
    fn failed_validation_preserves_the_previous_configuration() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let bytes = br#"{"schema":1,"sync":{"duration":12.0}}"#;
        fs::write(storage.path(), bytes)?;
        assert_eq!(
            DesktopSettings::load(&storage)
                .err()
                .map(|error| error.kind()),
            Some(io::ErrorKind::InvalidData)
        );
        assert_eq!(fs::read(storage.path())?, bytes);
        assert!(archives(&storage)?.is_empty());
        Ok(())
    }
}
