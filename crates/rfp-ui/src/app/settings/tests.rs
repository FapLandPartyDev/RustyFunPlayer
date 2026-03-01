use super::*;

#[test]
fn output_order_restores_visible_ids_once_and_accepts_legacy_profiles()
-> Result<(), serde_json::Error> {
    let mut settings: DesktopSettings = serde_json::from_str(
        r#"{
            "serial": {"visible": true},
            "tcp": {"visible": true},
            "udp": {"visible": true},
            "network_instances": {"tcp": {"1": {"visible": true}}},
            "selected_output": "tcp",
            "selected_output_index": 9,
            "output_order": [
                {"kind": "tcp", "index": 1},
                {"kind": "pipe", "index": 0},
                {"kind": "tcp", "index": 1},
                {"kind": "udp", "index": 0}
            ]
        }"#,
    )?;
    let serial = OutputId::from(OutputKind::Serial);
    let udp = OutputId::from(OutputKind::Udp);
    let tcp = OutputId::from(OutputKind::Tcp);
    let second_tcp = OutputId { index: 1, ..tcp };
    let order = settings.ordered_outputs();
    assert_eq!(order, [second_tcp, udp, serial, tcp]);
    assert_eq!(settings.selected_output(&order), second_tcp);
    settings.selected_output_index = 0;
    assert_eq!(settings.selected_output(&order), tcp);
    settings.output_order.clear();
    assert_eq!(settings.ordered_outputs(), [serial, udp, tcp, second_tcp]);
    Ok(())
}

#[test]
fn network_protocol_defaults_survive_partial_settings() -> Result<(), serde_json::Error> {
    let old: DesktopSettings = serde_json::from_str(r#"{"udp":{"port":6767}}"#)?;
    assert_eq!(old.udp.endpoint().ok().as_deref(), Some("tcode.local:6767"));
    assert_eq!(old.tcp.endpoint().ok().as_deref(), Some("127.0.0.1:8080"));
    assert_eq!(
        old.websocket.endpoint().ok().as_deref(),
        Some("ws://127.0.0.1/ws")
    );
    assert_eq!(old.websocket.fixed.interval_ms, 16);
    let edited: DesktopSettings =
        serde_json::from_str(r#"{"tcp":{"visible":true,"port":8888,"auto_connect":true}}"#)?;
    assert_eq!(
        edited.tcp.endpoint().ok().as_deref(),
        Some("127.0.0.1:8888")
    );
    assert!(edited.tcp.visible && edited.tcp.auto_connect);
    let saved: DesktopSettings = serde_json::from_str(&serde_json::to_string(&edited)?)?;
    assert_eq!(saved.tcp.endpoint().ok().as_deref(), Some("127.0.0.1:8888"));
    assert!(saved.tcp.auto_connect);
    let websocket: DesktopSettings = serde_json::from_str(
        r#"{"websocket":{"visible":true,"uri":"wss://[::1]:8443/custom?target=motion"}}"#,
    )?;
    assert_eq!(
        websocket.websocket.endpoint().ok().as_deref(),
        Some("wss://[::1]:8443/custom?target=motion"),
    );
    assert_eq!(websocket.websocket.fixed.interval_ms, 16);
    let serialized = serde_json::to_value(&websocket)?;
    assert!(serialized["websocket"].get("host").is_none());
    assert_eq!(
        serialized["websocket"]["uri"],
        "wss://[::1]:8443/custom?target=motion"
    );

    let indexed: DesktopSettings = serde_json::from_str(
        r#"{
                "selected_output": "websocket",
                "selected_output_index": 3,
                "network_instances": {
                    "udp": { "1": { "port": 8123 } },
                    "tcp": { "1": { "host": "::1" } },
                    "websocket": { "3": { "visible": true, "expanded": true } },
                    "pipe": { "2": { "pipe_name": "second" } }
                }
            }"#,
    )?;
    let restored: DesktopSettings = serde_json::from_str(&serde_json::to_string(&indexed)?)?;
    let selected = restored.selected_output(&restored.ordered_outputs());
    assert_eq!(selected.kind, OutputKind::WebSocket);
    assert_eq!(selected.index, 3);
    assert!(restored.output_is_expanded(selected));
    for (kind, index, endpoint, interval_ms) in [
        (OutputKind::Udp, 1, "tcode.local:8123", 10),
        (OutputKind::Tcp, 1, "[::1]:8080", 10),
        (OutputKind::WebSocket, 3, "ws://127.0.0.1/ws", 16),
        (OutputKind::Pipe, 2, "second", 10),
    ] {
        let actual = restored.network_instances.get(OutputId { kind, index });
        assert_eq!(
            actual.map(|target| target.fixed.interval_ms),
            Some(interval_ms)
        );
        assert_eq!(
            actual.and_then(|target| target.endpoint().ok()).as_deref(),
            Some(endpoint)
        );
    }
    let invalid: DesktopSettings =
        serde_json::from_str(r#"{"network_instances":{"tcp":{"0":{}}}}"#)?;
    assert_eq!(
        invalid.validate().err().map(|error| error.kind()),
        Some(io::ErrorKind::InvalidInput)
    );
    Ok(())
}

#[test]
fn file_output_keeps_its_interval_in_partial_settings() -> Result<(), serde_json::Error> {
    for json in [
        r#"{}"#,
        r#"{"recording": {}}"#,
        r#"{"recording": {"visible": true, "format": "csv"}}"#,
    ] {
        let settings: DesktopSettings = serde_json::from_str(json)?;
        assert_eq!(settings.recording.fixed.interval_ms, 20);
        assert!(settings.recording.fixed.precise);
    }
    let settings: DesktopSettings =
        serde_json::from_str(r#"{"recording": {"interval_ms": 31, "precise": false}}"#)?;
    let saved: DesktopSettings = serde_json::from_str(&serde_json::to_string(&settings)?)?;
    assert_eq!(saved.recording.fixed.interval_ms, 31);
    assert!(!saved.recording.fixed.precise);
    Ok(())
}

#[test]
fn older_output_settings_default_to_no_stretch_and_invalid_durations_are_rejected()
-> Result<(), serde_json::Error> {
    let mut settings: DesktopSettings =
        serde_json::from_str(r#"{"serial":{"interval_ms":10},"udp":{}}"#)?;
    assert_eq!(
        settings.serial.fixed.additional_elapsed_ms.to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        settings.udp.fixed.additional_elapsed_ms.to_bits(),
        0.0_f64.to_bits()
    );
    assert!(
        settings
            .serial
            .fixed
            .set_additional_elapsed("2.375")
            .is_ok()
    );
    for invalid in ["NaN", "Inf", "-0.25", "2147483648"] {
        assert!(
            settings
                .serial
                .fixed
                .set_additional_elapsed(invalid)
                .is_err()
        );
    }
    let saved = serde_json::to_value(settings)?;
    assert_eq!(saved["serial"]["additional_elapsed_ms"], 2.375);
    Ok(())
}

#[test]
fn one_percent_ranges_remain_valid_across_the_entire_slider() {
    for percent in 0..100 {
        let mut settings = SerialSettings::default();
        settings.fixed.axes.insert(
            AxisId::STROKE,
            OutputAxis {
                enabled: true,
                minimum: f64::from(percent) / 100.0,
                maximum: f64::from(percent + 1) / 100.0,
            },
        );
        assert!(settings.validate().is_ok(), "{percent}–{}%", percent + 1);
    }
}

#[test]
fn invalid_output_ranges_cannot_reach_the_worker() {
    for (minimum, maximum) in [
        (0.2, 0.209999),
        (0.5, 0.5),
        (0.8, 0.2),
        (-0.01, 0.5),
        (0.5, 1.01),
        (f64::NAN, 1.0),
        (0.0, f64::INFINITY),
    ] {
        let mut settings = SerialSettings::default();
        settings.fixed.axes.insert(
            AxisId::STROKE,
            OutputAxis {
                enabled: true,
                minimum,
                maximum,
            },
        );
        assert!(settings.validate().is_err(), "{minimum}–{maximum}");
    }
}

#[test]
fn integration_device_ranges_round_trip_and_validate() -> Result<(), Box<dyn std::error::Error>> {
    let mut settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "per_integration_device_range": true,
        "integration_device_ranges": {
            "vlc": [{"output": {"kind": "serial", "index": 0}, "axes": {
                "L0": {"minimum": 0.2, "maximum": 0.6}
            }}],
            "web": [{"output": {"kind": "serial", "index": 0}, "axes": {
                "L0": {"minimum": 0.4, "maximum": 0.9}
            }}]
        }
    }))?;
    settings.validate()?;
    let restored: DesktopSettings = serde_json::from_value(serde_json::to_value(&settings)?)?;
    assert!(restored.per_integration_device_range);
    assert_eq!(
        restored.integration_device_ranges[&SourceKind::Vlc.into()][0].axes[&AxisId::STROKE]
            .maximum,
        0.6
    );
    settings
        .integration_device_ranges
        .get_mut(&SourceKind::Vlc.into())
        .and_then(|ranges| ranges.first_mut())
        .and_then(|range| range.axes.get_mut(&AxisId::STROKE))
        .ok_or("the VLC range")?
        .minimum = 0.8;
    assert!(settings.validate().is_err());
    assert!(!DesktopSettings::default().per_integration_device_range);
    Ok(())
}

/// `programs.rustyfunplayer.settings.integration_motion_providers` writes the
/// same key for NixOS and Home Manager; `null` is no motion.
#[test]
fn integration_motion_providers_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "per_integration_device_range": true,
        "integration_motion_providers": {
            "vlc": {"L0": "Random", "R0": null},
            "edi:post-nut-calamity": {"L0": "Pattern"}
        }
    }))?;
    settings.validate()?;
    let vlc = &settings.integration_motion_providers[&SourceKind::Vlc.into()];
    assert_eq!(vlc[&AxisId::STROKE].as_deref(), Some("Random"));
    assert_eq!(vlc[&"R0".parse::<AxisId>()?], None);
    let saved = serde_json::to_value(&settings)?;
    assert!(saved["integration_motion_providers"]["vlc"]["R0"].is_null());
    assert_eq!(
        saved["integration_motion_providers"]["edi:post-nut-calamity"]["L0"],
        "Pattern"
    );
    let saved = serde_json::to_value(DesktopSettings::default())?;
    assert!(saved.get("integration_motion_providers").is_none());
    Ok(())
}

#[test]
fn edi_games_keep_their_own_device_ranges() -> Result<(), Box<dyn std::error::Error>> {
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "per_integration_device_range": true,
        "integration_device_ranges": {
            "edi": [{"output": {"kind": "serial", "index": 0}, "axes": {
                "L0": {"minimum": 0.1, "maximum": 0.5}
            }}],
            "edi:post-nut-calamity": [{"output": {"kind": "serial", "index": 0}, "axes": {
                "L0": {"minimum": 0.3, "maximum": 0.7}
            }}]
        }
    }))?;
    settings.validate()?;
    let game = RangeProfile::EdiGame("post-nut-calamity".into());
    let restored: DesktopSettings = serde_json::from_value(serde_json::to_value(&settings)?)?;
    let range = |profile: &RangeProfile| {
        restored.integration_device_ranges[profile][0].axes[&AxisId::STROKE].minimum
    };
    assert_eq!(range(&game), 0.3);
    assert_eq!(range(&SourceKind::Edi.into()), 0.1);
    let saved = serde_json::to_value(&restored)?;
    assert!(saved["integration_device_ranges"]["edi:post-nut-calamity"].is_array());
    Ok(())
}

/// The keys `programs.rustyfunplayer.settings` writes for NixOS and Home
/// Manager are the native settings keys.
#[test]
fn managed_profiles_configure_the_edi_library() -> Result<(), Box<dyn std::error::Error>> {
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "selected_source": "edi",
        "edi": {
            "visible": true,
            "auto_connect": true,
            "port": 5005,
            "selected": "castle",
            "games": [{
                "id": "castle",
                "name": "Castle of Temptation",
                "root": "/games/Castle",
                "gallery": "/games/Castle/Edi/EdiConfig.json",
                "executable": "/games/Castle/Castle.exe",
                "launcher": "proton",
                "proton": "/opt/GE-Proton10-4",
                "variant": "handy1"
            }, {
                "id": "steam-game",
                "root": "/steam/steamapps/common/Game",
                "gallery": "/steam/steamapps/common/Game/Gallery",
                "steam_game_id": 42
            }, {
                "id": "script-game",
                "root": "/games/Script Game",
                "gallery": "/games/Script Game/Edi",
                "launcher": "script",
                "script": "Launch Game.sh"
            }]
        }
    }))?;
    settings.validate()?;
    assert_eq!(settings.selected_source, SourceKind::Edi);
    let edi = &settings.edi;
    assert!(edi.visible && edi.auto_connect);
    assert_eq!(edi.port, 5005);
    assert_eq!(
        edi.games[0].launcher,
        rfp_adapters::sources::edi::launch::Launcher::Proton
    );
    assert_eq!(edi.games[0].variant.as_deref(), Some("handy1"));
    assert_eq!(edi.games[1].steam_game_id, Some(42));
    assert_eq!(
        edi.games[1].launcher,
        rfp_adapters::sources::edi::launch::Launcher::Automatic
    );
    assert_eq!(
        edi.games[2].launcher,
        rfp_adapters::sources::edi::launch::Launcher::Script
    );
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(saved["edi"]["games"][2]["script"], "Launch Game.sh");
    assert_eq!(DesktopSettings::default().edi.port, 5000);
    Ok(())
}

/// The IVE bridge starts off; `programs.rustyfunplayer.settings.ive` turns it
/// on and moves its ports. The detector reads the same keys from the profile.
#[test]
fn managed_profiles_configure_the_ive_bridge() -> Result<(), Box<dyn std::error::Error>> {
    let defaults = DesktopSettings::default().ive;
    assert!(defaults.enabled);
    assert_eq!(
        (
            defaults.extension_port,
            defaults.companion_port,
            defaults.feed_port
        ),
        (47269, 47279, 47278)
    );
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "ive": { "enabled": false, "companion_port": 48000, "feed_port": 48001 }
    }))?;
    settings.validate()?;
    assert!(!settings.ive.enabled);
    assert_eq!(settings.ive.extension_port, 47269);
    assert_eq!(settings.ive.companion_port, 48000);
    assert_eq!(settings.ive.feed_port, 48001);
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(saved["ive"]["enabled"], false);
    assert_eq!(saved["ive"]["companion_port"], 48000);
    Ok(())
}

/// Funlink is on by default; `programs.rustyfunplayer.settings.funlink` can
/// turn it, game detection and the detection of OpenFunscripter, mpv and USB
/// devices off, allow adding
/// services by hand, preset the never-ask list and choose how an offer
/// announces itself. The chime, notifications and manual services start off.
#[test]
fn managed_profiles_configure_funlink() -> Result<(), Box<dyn std::error::Error>> {
    let defaults = DesktopSettings::default().funlink;
    assert!(defaults.enabled && defaults.detect_games && defaults.never_ask.is_empty());
    assert!(defaults.detect_ofs && defaults.detect_mpv && defaults.detect_devices);
    assert!(defaults.detect_players && defaults.detect_intiface);
    assert!(defaults.animate && !defaults.sound && !defaults.notify);
    assert!(!defaults.manual_services);
    assert!(!defaults.lan && defaults.lan_hosts.is_empty());
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "funlink": {
            "enabled": false,
            "detect_games": false,
            "detect_ofs": false,
            "detect_mpv": false,
            "detect_devices": false,
            "detect_players": false,
            "detect_intiface": false,
            "manual_services": true,
            "lan": true,
            "lan_hosts": ["192.168.2.40", "fd00::7"],
            "never_ask": [
                {"id": "edi-0123456789abcdef", "name": "Castle of Temptation"},
                {"id": "sr6", "name": "SR6", "address": "192.168.2.40"}
            ],
            "sound": true,
            "animate": false,
            "notify": true
        }
    }))?;
    settings.validate()?;
    assert!(!settings.funlink.enabled && !settings.funlink.detect_games);
    assert!(!settings.funlink.detect_ofs && !settings.funlink.detect_mpv);
    assert!(!settings.funlink.detect_devices);
    assert!(!settings.funlink.detect_players && !settings.funlink.detect_intiface);
    assert!(settings.funlink.sound && !settings.funlink.animate && settings.funlink.notify);
    assert!(settings.funlink.manual_services);
    assert_eq!(settings.funlink.never_ask[0].id, "edi-0123456789abcdef");
    assert_eq!(settings.funlink.never_ask[0].name, "Castle of Temptation");
    assert_eq!(settings.funlink.never_ask[0].address, None);
    assert!(settings.funlink.lan);
    assert_eq!(settings.funlink.lan_hosts, ["192.168.2.40", "fd00::7"]);
    assert_eq!(
        settings.funlink.never_ask[1].address,
        Some(std::net::IpAddr::from([192, 168, 2, 40]))
    );
    let partial: DesktopSettings =
        serde_json::from_value(serde_json::json!({"funlink": {"detect_games": false}}))?;
    assert!(partial.funlink.enabled && !partial.funlink.detect_games);
    assert!(
        partial.funlink.detect_ofs && partial.funlink.detect_mpv && partial.funlink.detect_devices
    );
    assert!(partial.funlink.detect_players && partial.funlink.detect_intiface);
    assert!(partial.funlink.animate && !partial.funlink.sound && !partial.funlink.notify);
    assert!(!partial.funlink.lan);
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(
        saved["funlink"]["never_ask"][0]["name"],
        "Castle of Temptation"
    );
    assert_eq!(saved["funlink"]["sound"], true);
    assert_eq!(saved["funlink"]["notify"], true);
    assert_eq!(saved["funlink"]["lan"], true);
    assert_eq!(saved["funlink"]["lan_hosts"][1], "fd00::7");
    assert_eq!(saved["funlink"]["never_ask"][1]["address"], "192.168.2.40");
    // Entries on this machine keep their saved form, without an address.
    assert!(saved["funlink"]["never_ask"][0].get("address").is_none());
    Ok(())
}

/// The FapTap repository starts off and matches single-axis scripts to the
/// stroke axis; `programs.rustyfunplayer.settings.faptap_repository` sets both.
#[test]
fn managed_profiles_configure_the_faptap_repository() -> Result<(), Box<dyn std::error::Error>> {
    let defaults = DesktopSettings::default().faptap_repository;
    assert!(!defaults.enabled);
    assert_eq!(defaults.axis, rfp_core::axis::AxisId::STROKE);
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "faptap_repository": {"enabled": true, "axis": "R0"}
    }))?;
    settings.validate()?;
    assert!(settings.faptap_repository.enabled);
    assert_eq!(settings.faptap_repository.axis.to_string(), "R0");
    let partial: DesktopSettings =
        serde_json::from_value(serde_json::json!({"faptap_repository": {"enabled": true}}))?;
    assert_eq!(
        partial.faptap_repository.axis,
        rfp_core::axis::AxisId::STROKE
    );
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(saved["faptap_repository"]["enabled"], true);
    assert_eq!(saved["faptap_repository"]["axis"], "R0");
    Ok(())
}

#[tokio::test]
async fn vlc_windows_paths_resolve_as_remote_paths() -> Result<(), String> {
    use rfp_core::text::ClrString;
    let rules = std::sync::Arc::<[MediaPathModifier]>::from([]);
    let (_modifiers, mut receiver) = tokio::sync::watch::channel(rules);
    for path in [r"C:\Videos\a b.mp4", r"\\nas\share\a b.mp4"] {
        let resource = super::super::media_path::resolve_latest_resource(
            ClrString::from(path),
            SourceKind::Vlc.remote_paths(),
            &tokio::runtime::Handle::current(),
            &mut receiver,
        )
        .await?
        .ok_or("missing resource")?;
        assert_eq!(resource.name, Some(ClrString::from("a b.mp4")), "{path}");
    }
    Ok(())
}

/// `programs.rustyfunplayer.settings` can list FapLand, add more sources of a
/// kind under `source_instances` and name them.
#[test]
fn managed_profiles_add_and_name_sources() -> Result<(), Box<dyn std::error::Error>> {
    let defaults = DesktopSettings::default();
    assert!(!defaults.fapland.visible);
    assert_eq!(
        defaults.fapland.endpoint,
        rfp_adapters::sources::ofs::DEFAULT_ENDPOINT
    );
    assert_eq!(defaults.ordered_sources(), []);
    let mut settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "source_visible": true,
        "vlc": {"visible": true, "endpoint": "127.0.0.1:8081"},
        "fapland": {"visible": true, "endpoint": "ws://127.0.0.1:8090/ofs", "auto_connect": true},
        "source_instances": {
            "vlc": {"2": {"endpoint": "192.168.1.20:8080"}},
            "plex": {"1": {"endpoint": "http://nas:32400"}}
        },
        "source_names": {"vlc": "Desktop", "vlc:2": "Living room", "fapland": "FapLand PE"},
        "selected_source": "vlc",
        "selected_source_index": 2
    }))?;
    settings.validate()?;
    let id = SourceId::new;
    let order = settings.ordered_sources();
    assert_eq!(
        order,
        [
            id(SourceKind::Mpv, 0),
            id(SourceKind::Vlc, 0),
            id(SourceKind::Vlc, 2),
            id(SourceKind::Plex, 1),
            id(SourceKind::FapLand, 0),
        ]
    );
    assert_eq!(settings.selected_source(&order), id(SourceKind::Vlc, 2));
    assert_eq!(
        settings.source_names[&id(SourceKind::Vlc, 2)],
        "Living room"
    );
    assert!(settings.fapland.auto_connect);
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(saved["source_names"]["fapland"], "FapLand PE");
    assert_eq!(
        saved["source_instances"]["vlc"]["2"]["endpoint"],
        "192.168.1.20:8080"
    );
    settings.selected_source_index = 5;
    assert_eq!(settings.selected_source(&order), order[0]);
    Ok(())
}

/// `programs.rustyfunplayer.settings.deovr` and `.heresphere` list the VR
/// players and point them at a headset, and `source_instances` adds more.
#[test]
fn managed_profiles_configure_the_vr_players() -> Result<(), Box<dyn std::error::Error>> {
    let defaults = DesktopSettings::default();
    assert!(!defaults.deovr.visible && !defaults.heresphere.visible);
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "deovr": {"visible": true, "endpoint": "192.168.1.20:23554", "auto_connect": true},
        "heresphere": {"visible": true, "endpoint": "quest.local:23554"},
        "source_instances": {"heresphere": {"1": {"endpoint": "192.168.1.21:23554"}}},
        "selected_source": "heresphere"
    }))?;
    settings.validate()?;
    let id = SourceId::new;
    assert_eq!(
        settings.ordered_sources(),
        [
            id(SourceKind::DeoVr, 0),
            id(SourceKind::HereSphere, 0),
            id(SourceKind::HereSphere, 1),
        ]
    );
    assert!(settings.deovr.auto_connect && !settings.heresphere.auto_connect);
    assert_eq!(settings.selected_source, SourceKind::HereSphere);
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(saved["deovr"]["endpoint"], "192.168.1.20:23554");
    assert_eq!(
        saved["source_instances"]["heresphere"]["1"]["endpoint"],
        "192.168.1.21:23554"
    );
    Ok(())
}

#[test]
fn source_ids_name_their_kind_and_only_add_kinds_with_instances() {
    let parse = |key: &str| serde_json::from_value::<SourceId>(serde_json::json!(key)).ok();
    assert_eq!(parse("mpv"), Some(SourceKind::Mpv.into()));
    assert_eq!(parse("fapland"), Some(SourceKind::FapLand.into()));
    assert_eq!(parse("ive"), Some(SourceKind::Ive.into()));
    assert_eq!(parse("ofs:3"), Some(SourceId::new(SourceKind::Ofs, 3)));
    for invalid in [
        "mpv:1", "edi:2", "ive:1", "ofs:0", "ofs:x", "nothing", "vlc:",
    ] {
        assert_eq!(parse(invalid), None, "{invalid}");
    }
    let mut instances = SourceInstances::default();
    instances.ofs.insert(0, OfsSettings::default());
    let settings = DesktopSettings {
        source_instances: instances,
        ..DesktopSettings::default()
    };
    assert!(settings.validate().is_err());
}

#[test]
fn background_fps_limit_defaults_on_and_persists_both_choices() -> Result<(), serde_json::Error> {
    let legacy: DesktopSettings = serde_json::from_str("{}")?;
    assert!(legacy.throttle_background_fps);
    for enabled in [false, true] {
        let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
            "throttle_background_fps": enabled
        }))?;
        assert_eq!(settings.throttle_background_fps, enabled);
        let restored: DesktopSettings = serde_json::from_str(&serde_json::to_string(&settings)?)?;
        assert_eq!(restored.throttle_background_fps, enabled);
    }
    Ok(())
}

/// `programs.rustyfunplayer.settings` supplies TCode v0.4 negotiation and
/// pause stops for Serial and every network output, including added ones.
#[test]
fn managed_profiles_configure_tcode_v04_and_pause_stops() -> Result<(), Box<dyn std::error::Error>>
{
    let defaults = DesktopSettings::default();
    assert!(!defaults.serial.cubic_moves && !defaults.serial.stop_on_pause);
    assert!(!defaults.udp.cubic_moves && !defaults.tcp.stop_on_pause);
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "serial": {"update_mode": "polled", "cubic_moves": true, "stop_on_pause": true},
        "serial_instances": {"1": {"stop_on_pause": true}},
        "udp": {"update_mode": "polled", "cubic_moves": true},
        "tcp": {"stop_on_pause": true},
        "websocket": {"cubic_moves": true, "stop_on_pause": true},
        "network_instances": {"tcp": {"1": {"cubic_moves": true, "stop_on_pause": true}}}
    }))?;
    settings.validate()?;
    assert!(settings.serial.cubic_moves && settings.serial.stop_on_pause);
    assert!(settings.serial_instances[&1].stop_on_pause);
    assert!(settings.udp.cubic_moves && !settings.udp.stop_on_pause);
    assert!(!settings.tcp.cubic_moves && settings.tcp.stop_on_pause);
    assert!(settings.websocket.cubic_moves && settings.websocket.stop_on_pause);
    let added = settings
        .network_instances
        .get(OutputId {
            kind: OutputKind::Tcp,
            index: 1,
        })
        .ok_or("missing added TCP output")?;
    assert!(added.cubic_moves && added.stop_on_pause);
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(saved["udp"]["cubic_moves"], true);
    assert_eq!(saved["tcp"]["stop_on_pause"], true);
    assert_eq!(saved["serial"]["stop_on_pause"], true);
    Ok(())
}

/// The profile `programs.rustyfunplayer.settings.source_launch` generates in
/// NixOS and Home Manager, with keys in Nix's sorted order.
#[test]
fn managed_source_launch_commands_load_and_save() -> Result<(), serde_json::Error> {
    let settings: DesktopSettings = serde_json::from_str(
        r#"{
          "source_instances": { "vlc": { "1": { "endpoint": "192.168.1.20:8080" } } },
          "source_launch": {
            "fapland": { "command": "'/opt/Fap Land.AppImage'", "enabled": true },
            "jellyfin": { "command": "xdg-open %url%/web/" },
            "vlc": { "command": "flatpak run org.videolan.VLC --extraintf=http --http-port=%port%" },
            "vlc:1": { "enabled": false }
          },
          "vlc": { "endpoint": "127.0.0.1:8080", "visible": true }
        }"#,
    )?;
    settings.validate().map_err(serde::de::Error::custom)?;
    let launch = |kind, index| &settings.source_launch[&SourceId::new(kind, index)];
    assert!(launch(SourceKind::Jellyfin, 0).enabled);
    assert_eq!(
        launch(SourceKind::Jellyfin, 0).command,
        "xdg-open %url%/web/"
    );
    assert!(!launch(SourceKind::Vlc, 1).enabled);
    assert!(launch(SourceKind::Vlc, 1).command.is_empty());
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(
        saved["source_launch"]["vlc:1"],
        serde_json::json!({"enabled": false})
    );
    assert_eq!(
        saved["source_launch"]["fapland"]["command"],
        "'/opt/Fap Land.AppImage'"
    );
    // Without entries, every source uses the app found for it.
    let defaults = serde_json::to_value(DesktopSettings::default())?;
    assert!(defaults.get("source_launch").is_none());
    Ok(())
}

/// `programs.rustyfunplayer.settings.source_order` arranges the listed
/// sources; listed sources it leaves out follow by kind, and unlisted ones in
/// it are skipped.
#[test]
fn managed_source_order_arranges_listed_sources() -> Result<(), Box<dyn std::error::Error>> {
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "vlc": {"visible": true},
        "ofs": {"visible": true},
        "fapland": {"visible": true},
        "source_instances": {"vlc": {"1": {"endpoint": "192.168.1.20:8080"}}},
        "source_order": ["fapland", "vlc:1", "plex", "fapland", "ofs"]
    }))?;
    settings.validate()?;
    let id = SourceId::new;
    assert_eq!(
        settings.ordered_sources(),
        [
            id(SourceKind::FapLand, 0),
            id(SourceKind::Vlc, 1),
            id(SourceKind::Ofs, 0),
            id(SourceKind::Vlc, 0),
        ]
    );
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(saved["source_order"][1], "vlc:1");
    // Without an arrangement, sources follow by kind and nothing is saved.
    let defaults = serde_json::to_value(DesktopSettings::default())?;
    assert!(defaults.get("source_order").is_none());
    Ok(())
}

/// `programs.rustyfunplayer.settings.source_icons` replaces the icons of
/// sources on the Source page, keyed like `source_names`.
#[test]
fn managed_source_icons_load_and_save() -> Result<(), Box<dyn std::error::Error>> {
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "vlc": {"visible": true},
        "source_instances": {"vlc": {"1": {"endpoint": "192.168.1.20:8080"}}},
        "source_icons": {"vlc": "/srv/icons/vlc.png", "vlc:1": "/srv/icons/living-room.png"}
    }))?;
    settings.validate()?;
    assert_eq!(
        settings.source_icons[&SourceId::new(SourceKind::Vlc, 1)],
        PathBuf::from("/srv/icons/living-room.png")
    );
    let saved = serde_json::to_value(&settings)?;
    assert_eq!(saved["source_icons"]["vlc"], "/srv/icons/vlc.png");
    let defaults = serde_json::to_value(DesktopSettings::default())?;
    assert!(defaults.get("source_icons").is_none());
    Ok(())
}

#[test]
fn update_checks_default_on_and_persist_their_channel() -> Result<(), serde_json::Error> {
    use rfp_adapters::update::UpdateChannel;

    let legacy: DesktopSettings = serde_json::from_str("{}")?;
    assert!(legacy.updates.check_on_startup);
    assert_eq!(legacy.updates.channel, UpdateChannel::Stable);
    assert_eq!(legacy.updates.skipped_version, None);
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "updates": {"check_on_startup": false, "channel": "prerelease"}
    }))?;
    assert!(!settings.updates.check_on_startup);
    assert_eq!(settings.updates.channel, UpdateChannel::Prerelease);
    let restored: DesktopSettings = serde_json::from_str(&serde_json::to_string(&settings)?)?;
    assert_eq!(restored.updates, settings.updates);
    Ok(())
}

#[test]
fn the_ive_source_plays_the_bridge_feed_and_keeps_its_own_settings() -> Result<(), serde_json::Error>
{
    let old: DesktopSettings = serde_json::from_str(r#"{"ive":{"enabled":false}}"#)?;
    assert_eq!(old.ive_source.endpoint, "ws://127.0.0.1:47278/ofs");
    assert!(!old.ive_source.visible && !old.ive.enabled);
    let edited: DesktopSettings = serde_json::from_str(
        r#"{"ive_source":{"visible":true,"auto_connect":true},"source_order":["ive"]}"#,
    )?;
    assert!(edited.ive_source.visible && edited.ive_source.auto_connect);
    assert_eq!(edited.ive_source.endpoint, "ws://127.0.0.1:47278/ofs");
    assert_eq!(edited.source_order, [SourceId::from(SourceKind::Ive)]);
    Ok(())
}

/// `programs.rustyfunplayer.settings.inputs` opens the virtual serial port
/// and the Intiface relay, both off by default.
#[test]
fn managed_profiles_configure_the_inputs() -> Result<(), Box<dyn std::error::Error>> {
    let defaults = DesktopSettings::default();
    assert!(
        !defaults.inputs.virtual_serial.enabled
            && defaults.inputs.virtual_serial.path.is_none()
            && defaults.inputs.virtual_serial.mode
                == crate::app::inputs::VirtualSerialMode::PseudoTerminal
    );
    assert!(!defaults.inputs.intiface_relay.enabled);
    assert_eq!(defaults.inputs.intiface_relay.port, 12345);
    assert_eq!(defaults.inputs.intiface_relay.axes, [AxisId::STROKE]);
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "inputs": {
            "virtual_serial": {"enabled": true, "mode": "usb_gadget", "path": "/run/user/1000/tcode"},
            "intiface_relay": {"enabled": true, "port": 12346, "axes": ["L0", "R0", "V0"]}
        }
    }))?;
    settings.validate()?;
    let restored: DesktopSettings = serde_json::from_str(&serde_json::to_string(&settings)?)?;
    for inputs in [&settings.inputs, &restored.inputs] {
        assert!(inputs.virtual_serial.enabled);
        assert_eq!(
            inputs.virtual_serial.mode,
            crate::app::inputs::VirtualSerialMode::UsbGadget
        );
        assert_eq!(
            inputs.virtual_serial.path.as_deref(),
            Some(std::path::Path::new("/run/user/1000/tcode"))
        );
        assert!(inputs.intiface_relay.enabled);
        assert_eq!(inputs.intiface_relay.port, 12346);
        assert_eq!(
            inputs.intiface_relay.axes,
            ["L0", "R0", "V0"].map(|axis| axis.parse().unwrap_or(AxisId::STROKE))
        );
    }
    // A partial object keeps the other defaults.
    let partial: DesktopSettings = serde_json::from_value(
        serde_json::json!({"inputs": {"intiface_relay": {"enabled": true}}}),
    )?;
    assert_eq!(partial.inputs.intiface_relay.port, 12345);
    assert_eq!(partial.inputs.intiface_relay.axes, [AxisId::STROKE]);
    Ok(())
}

#[test]
fn tcode_network_settings_default_to_port_8000_and_restore()
-> Result<(), Box<dyn std::error::Error>> {
    let defaults = DesktopSettings::default();
    assert!(!defaults.inputs.tcode_network.enabled);
    assert_eq!(defaults.inputs.tcode_network.udp_port, 8000);
    assert_eq!(defaults.inputs.tcode_network.tcp_port, 8000);
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "inputs": {"tcode_network": {"enabled": true, "tcp_port": 8081}}
    }))?;
    settings.validate()?;
    let restored: DesktopSettings = serde_json::from_str(&serde_json::to_string(&settings)?)?;
    for inputs in [&settings.inputs, &restored.inputs] {
        assert!(inputs.tcode_network.enabled);
        assert_eq!(inputs.tcode_network.udp_port, 8000);
        assert_eq!(inputs.tcode_network.tcp_port, 8081);
    }
    let source = SourceId::from(SourceKind::TcodeNetwork);
    assert!(restored.ordered_sources().contains(&source));
    assert!(!defaults.ordered_sources().contains(&source));
    Ok(())
}

#[test]
fn intiface_relay_is_listed_only_when_enabled() -> Result<(), serde_json::Error> {
    let mut settings = DesktopSettings::default();
    let relay = SourceId::from(SourceKind::IntifaceRelay);
    assert!(!settings.ordered_sources().contains(&relay));
    settings.inputs.intiface_relay.enabled = true;
    assert_eq!(
        settings
            .ordered_sources()
            .iter()
            .filter(|&&id| id == relay)
            .count(),
        1
    );
    let restored: DesktopSettings = serde_json::from_value(serde_json::to_value(&settings)?)?;
    assert!(restored.ordered_sources().contains(&relay));
    settings.inputs.intiface_relay.enabled = false;
    assert!(!settings.ordered_sources().contains(&relay));
    Ok(())
}

#[test]
fn virtual_serial_source_preserves_settings_and_cannot_have_instances()
-> Result<(), serde_json::Error> {
    let mut settings = DesktopSettings::default();
    let source = SourceId::from(SourceKind::VirtualSerial);
    assert!(!settings.ordered_sources().contains(&source));
    settings.inputs.virtual_serial.enabled = true;
    settings.inputs.virtual_serial.usb_name = "My USB device".into();
    settings.inputs.virtual_serial.mode = super::super::inputs::VirtualSerialMode::UsbGadget;
    let restored: DesktopSettings = serde_json::from_value(serde_json::to_value(&settings)?)?;
    assert_eq!(
        restored
            .ordered_sources()
            .iter()
            .filter(|&&id| id == source)
            .count(),
        1
    );
    assert_eq!(restored.inputs.virtual_serial.usb_name, "My USB device");
    assert!(!SourceKind::VirtualSerial.has_instances());
    assert!(!SourceKind::VirtualSerial.supports_auto_connect());
    settings.inputs.virtual_serial.enabled = false;
    assert!(!settings.ordered_sources().contains(&source));
    assert_eq!(settings.inputs.virtual_serial.usb_name, "My USB device");
    Ok(())
}

/// The web pages a profile, such as the Nix modules' managed one, allows or
/// blocks for the TCode network input and the Intiface relay.
#[test]
fn web_page_answers_load_from_the_profile_and_restore() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(
        DesktopSettings::default().inputs.web_pages,
        Default::default()
    );
    let settings: DesktopSettings = serde_json::from_value(serde_json::json!({
        "inputs": {"web_pages": {
            "allowed": [{"id": "https://allowed.example", "name": "allowed.example"}],
            "blocked": [{"id": "https://blocked.example", "name": "blocked.example"}]
        }}
    }))?;
    settings.validate()?;
    let restored: DesktopSettings = serde_json::from_str(&serde_json::to_string(&settings)?)?;
    for inputs in [&settings.inputs, &restored.inputs] {
        let pages = &inputs.web_pages;
        assert_eq!(pages.allowed.len(), 1);
        assert_eq!(pages.allowed[0].id, "https://allowed.example");
        assert_eq!(pages.blocked[0].name, "blocked.example");
    }
    Ok(())
}
