//! Opening and closing the main window: restores every panel from the saved
//! settings, then saves them again when the window closes.

use std::path::Path;

use super::source_list::{InstanceSettings, SourcePanel};
use super::*;
use gpui::App;

/// The media-source panels besides mpv, restored from their saved settings.
struct SourcePanels {
    ofs: BTreeMap<SourceId, ofs::OfsPanel>,
    vlc: BTreeMap<usize, vlc::VlcPanel>,
    tcp_sources: BTreeMap<SourceId, TcpSourcePanel>,
    servers: BTreeMap<SourceId, media_server::ServerPanel>,
    observers: BTreeMap<SourceId, Vec<Subscription>>,
    edi: edi::EdiPanel,
    internal: internal::InternalPanel,
    #[cfg(unix)]
    web: web_source::WebPanel,
}

impl SourcePanels {
    fn restore(
        settings: &mut DesktopSettings,
        plugin_directory: &Path,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        let mut panels = Self {
            ofs: BTreeMap::new(),
            vlc: BTreeMap::new(),
            tcp_sources: BTreeMap::new(),
            servers: BTreeMap::new(),
            observers: BTreeMap::new(),
            edi: edi::EdiPanel::new(
                std::mem::take(&mut settings.edi),
                plugin_directory
                    .parent()
                    .map_or_else(|| plugin_directory.to_path_buf(), Path::to_path_buf),
                window,
                cx,
            ),
            internal: internal::InternalPanel::new(std::mem::take(&mut settings.internal)),
            #[cfg(unix)]
            web: web_source::WebPanel::new(
                std::mem::take(&mut settings.web),
                plugin_directory.with_file_name("Web"),
                window,
                cx,
            ),
        };
        for (id, settings) in InstanceSettings::take_from(settings) {
            let Some((panel, observers)) =
                SourcePanel::new(id, settings, plugin_directory, window, cx)
            else {
                continue;
            };
            match panel {
                SourcePanel::Ofs(panel) => {
                    panels.ofs.insert(id, panel);
                }
                SourcePanel::Vlc(panel) => {
                    panels.vlc.insert(id.index, panel);
                }
                SourcePanel::Tcp(panel) => {
                    panels.tcp_sources.insert(id, panel);
                }
                SourcePanel::Server(panel) => {
                    panels.servers.insert(id, panel);
                }
            }
            panels.observers.insert(id, observers);
        }
        panels
    }
}

impl Player {
    pub fn new(
        runtime: Handle,
        playback: DesktopPlayback,
        mut settings: DesktopSettings,
        saved: Arc<Mutex<Option<SavedDesktop>>>,
        plugin_directory: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let endpoint = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.mpv_endpoint.clone())
                .placeholder(crate::i18n::tr().msg_app_mpv_endpoint_placeholder())
        });
        let markers = cx.new(|_| markers::Markers::default());
        let (mpv_source, executable, arguments) = restore_mpv_source(&settings, window, cx);
        let mut subscriptions = vec![subscribe_markers(&markers, window, cx)];
        let axes = restore_axes(&playback, window, cx);
        let mut axis_subscriptions = Vec::new();
        subscribe_axes(&axes, &mut axis_subscriptions, window, cx);
        let mut window_location = settings.window_location;
        let window_position_supported = WindowLocation::supported(window);
        window.set_inactive_frame_interval(
            settings
                .throttle_background_fps
                .then_some(std::time::Duration::from_micros(33_333)),
        );
        let window_stacking = WindowStacking::new(window, settings.always_on_top);
        let window_resize =
            WindowResize::new(window, settings.allow_window_resize, settings.window_height);
        window_location.observe(window);
        subscriptions.extend(observe_window(window, cx));
        // macOS quits from inside AppKit, which ends the process without
        // releasing the player; its quit hook hands over the state instead.
        let released = std::rc::Rc::new(std::cell::Cell::new(false));
        #[cfg(target_os = "macos")]
        subscriptions.push(cx.on_app_quit({
            let saved = saved.clone();
            let released = released.clone();
            move |this, cx| {
                if !released.replace(true) {
                    this.release(&saved, cx);
                }
                crate::finish_on_quit(cx);
                async {}
            }
        }));
        subscriptions.push(cx.on_release(move |this, cx| {
            if !released.replace(true) {
                this.release(&saved, cx);
            }
        }));
        let (buttons, button_input) = shortcuts::ShortcutInput::channel();
        let output_order = settings.ordered_outputs();
        let selected_output = settings.selected_output(&output_order);
        let output_tabs_scroll = gpui::ScrollHandle::new();
        let output_expanded = settings.output_is_expanded(selected_output);
        let handy_profile = plugin_directory.clone();
        let outputs = output::RestoredOutputs::new(
            &mut settings,
            &playback,
            &runtime,
            &buttons,
            &handy_profile,
            window,
            cx,
        );
        let source_tabs = settings.ordered_sources();
        let sources_arranged = !settings.source_order.is_empty();
        let selected_source = settings.selected_source(&source_tabs);
        let source_names = std::mem::take(&mut settings.source_names)
            .into_iter()
            .filter(|(id, name)| {
                (id.index == 0 || source_tabs.contains(id)) && !name.trim().is_empty()
            })
            .map(|(id, name)| (id, SharedString::from(name)))
            .collect();
        let source_launch = std::mem::take(&mut settings.source_launch)
            .into_iter()
            .filter(|(id, _)| id.index == 0 || source_tabs.contains(id))
            .collect();
        let source_icons = std::mem::take(&mut settings.source_icons)
            .into_iter()
            .filter(|(id, _)| id.index == 0 || source_tabs.contains(id))
            .collect();
        let source_focus = source_tabs
            .iter()
            .map(|&id| (id, cx.focus_handle()))
            .collect();
        let sources = SourcePanels::restore(&mut settings, &plugin_directory, window, cx);
        let local_repository = restore_repository(
            &mut settings,
            &playback,
            &plugin_directory,
            &runtime,
            window,
            cx,
        );
        let (plugin_media, plugins, shortcuts) = start_plugins(
            settings.shortcuts,
            plugin_directory,
            &playback,
            &runtime,
            buttons,
            window,
            cx,
        );
        let plugin_strip = cx.new(|cx| {
            plugins::PluginStrip::new(plugins.clone(), settings.plugin_views_expanded, cx)
        });
        let sync_editor = cx.new(|cx| sync_settings::SyncEditor::new(settings.sync, window, cx));
        let (media_navigation, navigation_edits) =
            media_navigation::MediaNavigation::new(settings.auto_skip, window, cx);
        subscriptions.push(navigation_edits);
        let global_offset_input = global_offset_input(settings.global_offset, window, cx);
        subscriptions.extend(subscribe_editors(
            &sync_editor,
            &global_offset_input,
            &plugins,
            cx,
        ));
        forward_button_input(button_input, cx);
        let devices = cx.new(|_| settings.devices.devices());
        let mut active_device = serde_json::to_value(devices.read(cx).selected()).ok();
        subscriptions.push(
            cx.observe_in(&devices, window, move |player, devices, window, cx| {
                let definition = devices.read(cx).selected().clone();
                let value = serde_json::to_value(&definition).ok();
                if value == active_device {
                    return;
                }
                active_device = value;
                let (runtime_device, recovery) = devices.read(cx).catalog().active();
                let axes: Vec<_> = match runtime_device.active_axes() {
                    Ok(axes) => axes
                        .into_iter()
                        .map(|(id, axis)| (id, axis.clone()))
                        .collect(),
                    Err(error) => {
                        player.errors.report(error.to_string().into());
                        return;
                    }
                };
                for id in player.output_order.clone() {
                    player.begin_output_disconnect(id, cx);
                }
                let action = rfp_adapters::playback::PlaybackAction::ConfigureAxes(
                    axes.iter()
                        .map(|(id, axis)| (*id, axis.default_value))
                        .collect(),
                );
                player.repository_search.cancel();
                player.repository_search = Default::default();
                player.script_catalog = None;
                player.playback.device_recovery = true;
                let completion = match player.playback.client().queue(action) {
                    Ok(completion) => completion,
                    Err(error) => {
                        player.errors.report(error.to_string().into());
                        return;
                    }
                };
                cx.spawn_in(window, async move |this, cx| {
                    let result = completion.wait().await;
                    let _ = Self::update_desktop(&this, cx, |player, window, cx| {
                        if let Err(error) = result {
                            player.errors.report(error.to_string().into());
                            return;
                        }
                        if serde_json::to_value(player.devices.read(cx).selected()).ok()
                            != serde_json::to_value(&definition).ok()
                        {
                            return;
                        }
                        player.motion_settings.retain(|id, _| {
                            !recovery && axes.iter().any(|(active, _)| active == id)
                        });
                        player.playback.axes = axes;
                        player.playback.output_precision = runtime_device.output_precision as u8;
                        player.playback.device_recovery = recovery;
                        player.sync_output_ranges(window, cx);
                        player.axes = restore_axes(&player.playback, window, cx);
                        player.axis_subscriptions.clear();
                        subscribe_axes(&player.axes, &mut player.axis_subscriptions, window, cx);
                        player.selected = 0;
                        for index in 0..player.axes.len() {
                            player.reload_axis_script(index, cx);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }),
        );
        let startup_error = playback
            .device_recovery()
            .then(|| device_catalog::device_recovery().into());
        log::info!(target: crate::logging::UI, "Main window opened");
        let mut player = Self {
            serial_discovery: Some(crate::serial_discovery::Discovery::start(&runtime)),
            runtime,
            serial: outputs.serial,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            serial_popup: None,
            output_expanded,
            networks: outputs.networks,
            recordings: outputs.recordings,
            buttplugs: outputs.buttplugs,
            handy_outputs: outputs.handy,
            handy_profile,
            scene_catalog: rfp_adapters::catalog::channel().0,
            selected_output,
            output_order,
            output_tabs_scroll,
            playback,
            plugins,
            plugin_strip,
            shortcuts,
            plugin_media,
            motion_settings: settings.motion,
            session: None,
            pending_media_shutdown: None,
            current_source: None,
            sync_editor,
            media_expanded: settings.media_expanded,
            global_offset: settings.global_offset,
            global_offset_input,
            media_navigation,
            media_path_modifiers: watch::channel(Arc::from(settings.media_path_modifiers)).0,
            media_path_editor: None,
            media_epoch: 0,
            per_integration_device_range: settings.per_integration_device_range,
            integration_device_ranges: settings.integration_device_ranges,
            integration_motion_providers: settings.integration_motion_providers,
            range_source: None,
            selected_source,
            sources_arranged,
            source_tabs,
            source_names,
            source_launch,
            source_icons,
            source_tabs_scroll: gpui::ScrollHandle::new(),
            generation: 0,
            connection: Connection::Disconnected,
            source_admission: Arc::new(tokio::sync::Mutex::new(())),
            media: PlaybackState::default(),
            media_resource: None,
            presented_item_revision: None,
            pending_media: None,
            endpoint,
            mpv_connected: None,
            web_connected: None,
            mpv_source,
            executable,
            arguments,
            source_expanded: settings.source_expanded,
            source_visible: settings.source_visible,
            devices,
            #[cfg(unix)]
            web: sources.web,
            source_focus,
            source_subscriptions: sources.observers,
            source_scan: source::ScanEditor::new(settings.source_scan, window, cx),
            output_scan: source::ScanEditor::new(settings.output_scan, window, cx),
            ofs: sources.ofs,
            vlc: sources.vlc,
            tcp_sources: sources.tcp_sources,
            edi: sources.edi,
            funlink: funlink::FunlinkPanel::new(
                std::mem::take(&mut settings.funlink),
                std::mem::take(&mut settings.ive),
                cx.try_global::<crate::ProfilePath>()
                    .map(|profile| profile.0.as_path()),
            ),
            inputs: inputs::Inputs::new(
                std::mem::take(&mut settings.inputs),
                cx.try_global::<crate::ProfilePath>()
                    .map(|profile| profile.0.as_path()),
            ),
            internal: sources.internal,
            servers: sources.servers,
            remove_source_after_disconnect: None,
            axis_expanded: settings.axis_expanded,
            values_expanded: settings.values_expanded,
            orientation: settings.orientation,
            window_location,
            window_position_supported,
            window_stacking,
            logging: settings.logging,
            window_resize,
            throttle_background_fps: settings.throttle_background_fps,
            fitted_size: None,
            axes,
            selected: 0,
            selection_started: None,
            script_revision: 0,
            script_catalog: None,
            repository_search: Default::default(),
            local_repository,
            repository_media: None,
            cursor: f64::NAN,
            markers,
            _subscriptions: subscriptions,
            axis_subscriptions,
            timeline: timeline::Timeline::new(settings.heatmap, cx),
            errors: errors::Errors::new(settings.error_display),
            updates: std::mem::take(&mut settings.updates),
            update_install: Default::default(),
            modern: Default::default(),
            main_window: window.window_handle(),
        };
        if let Some(error) = startup_error {
            player.errors.report(error);
        }
        player.start(window, cx);
        player
    }

    /// Starts what a restored window runs: playback and source observers,
    /// saved credentials, port refreshes, scans and the tray.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.watch_playback(window, cx);
        self.start_inputs(cx);
        self.restore_looping_motion_files(cx);
        for index in self.vlc.keys().copied().collect::<Vec<_>>() {
            self.restore_vlc_password(index, window, cx);
        }
        self.restore_handy_keys(window, cx);
        for id in self.servers.keys().copied().collect::<Vec<_>>() {
            self.restore_server_key(id, window, cx);
        }
        let serial = self
            .serial
            .iter()
            .filter(|(_, output)| output.visible)
            .map(|(&index, _)| index)
            .collect::<Vec<_>>();
        for index in serial {
            self.refresh_ports(index, cx);
        }
        self.prepare_edi_library(cx);
        self.start_funlink(cx);
        self.start_source_scan(window, cx);
        self.register_output_connections(cx);
        self.start_output_scan(cx);
        self.check_for_updates(window, cx);
        let view = cx.entity().downgrade();
        window.defer(cx, move |window, cx| {
            let _ = view.update(cx, |player, cx| player.sync_tray(window, cx));
        });
    }

    /// Saves the window's settings and hands its live workers to the
    /// process, which finishes them after the window has closed.
    fn release(&mut self, saved: &Mutex<Option<SavedDesktop>>, cx: &mut App) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        self.close_serial_popup(cx);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        ui::tray::Tray::stop(cx);
        for serial in self.serial.values_mut() {
            serial.cancel_refresh();
        }
        self.repository_search.cancel();
        self.funlink.stop_detector();
        self.inputs.stop();
        log::info!(target: crate::logging::UI, "Main window closed");
        let configuration = self.saved_settings(cx);
        let repository = self.local_repository.read(cx);
        let stash_key = repository.remote.save_key(cx);
        let shortcut_keys = self.shortcuts.update(cx, |shortcuts, _| {
            shortcuts.take_shortcut_key_writes(&self.handy_profile)
        });
        if let Some(editor) = self.shortcuts.read(cx).editor {
            let _ = editor.update(cx, |_, window, _| window.remove_window());
        }
        self.playback.set_source(None);
        self.plugin_media.send_replace(None);
        for output in self.buttplugs.values_mut() {
            output.stop(&self.runtime);
        }
        let handy_keys = self
            .handy_outputs
            .iter_mut()
            .filter_map(|(&index, output)| {
                output.stop(&self.runtime);
                output
                    .secret(&self.handy_profile, index, cx)
                    .map(|key| (index, key))
            })
            .collect();
        if let Ok(mut saved) = saved.lock() {
            *saved = Some(SavedDesktop {
                settings: configuration,
                serial_discovery: self.serial_discovery.take(),
                outputs: self
                    .serial
                    .values_mut()
                    .map(|serial| std::mem::take(&mut serial.live))
                    .chain(
                        self.networks
                            .values_mut()
                            .map(|network| std::mem::take(&mut network.live)),
                    )
                    .chain(
                        self.recordings
                            .values_mut()
                            .map(|output| std::mem::take(&mut output.live)),
                    )
                    .chain(
                        self.buttplugs
                            .values_mut()
                            .map(|output| std::mem::take(&mut output.live)),
                    )
                    .chain(
                        self.handy_outputs
                            .values_mut()
                            .map(|output| std::mem::take(&mut output.live)),
                    )
                    .collect(),
                playback: self.playback.take_owner(),
                media: self.session.take(),
                pending_media_shutdown: self.pending_media_shutdown.take(),
                closing_internal_modes: self.internal.take_closing_modes(),
                #[cfg(unix)]
                pending_web: self.web.pending.take(),
                plugins: self.plugins.update(cx, |plugins, _| plugins.take_workers()),
                vlc_passwords: self
                    .vlc
                    .iter()
                    .filter_map(|(&index, panel)| Some((index, panel.password_update(cx)?)))
                    .collect(),
                handy_keys,
                shortcut_keys,
                server_keys: self
                    .servers
                    .iter()
                    .filter_map(|(&id, panel)| Some((id, panel.secret(cx)?)))
                    .collect(),
                stash_key,
            });
        }
    }

    /// The settings to save, read from every panel.
    pub(super) fn saved_settings(&self, cx: &App) -> DesktopSettings {
        let repository = self.local_repository.read(cx);
        let mut network_instances = settings::NetworkInstances::default();
        for (&id, output) in &self.networks {
            if id.index != 0 && output.visible {
                network_instances.insert(id, output.settings(self.output_expanded, cx));
            }
        }
        DesktopSettings {
            schema: SETTINGS_SCHEMA,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            mcp_enabled: crate::mcp::enabled(cx),
            logging: self.logging,
            language: crate::i18n::tr().preferences().0.clone(),
            regional_format: crate::i18n::tr().preferences().1.clone(),
            orientation: self.orientation,
            window_location: self.window_location.saved(),
            always_on_top: self.window_stacking.always_on_top,
            allow_window_resize: self.window_resize.enabled,
            throttle_background_fps: self.throttle_background_fps,
            window_height: self.window_resize.height,
            error_display: self.errors.mode,
            source_visible: self.source_visible,
            devices: self.devices.read(cx).catalog(),
            source_expanded: self.source_expanded,
            axis_expanded: self.axis_expanded,
            values_expanded: self.values_expanded,
            sync: self.sync_editor.read(cx).preferences.clone(),
            media_expanded: self.media_expanded,
            global_offset: self.global_offset,
            auto_skip: self.media_navigation.settings(),
            media_path_modifiers: self.saved_media_path_modifiers(cx),
            mpv_endpoint: self.endpoint.read(cx).value().to_string(),
            mpv_executable: self.mpv_source.executable.clone(),
            mpv_arguments: self.arguments.read(cx).value().to_string(),
            mpv_auto_connect: self.mpv_source.auto_connect,
            mpv_auto_start: self.mpv_source.auto_start(),
            per_integration_device_range: self.per_integration_device_range,
            integration_device_ranges: self.saved_integration_device_ranges(),
            integration_motion_providers: self.saved_integration_motion_providers(),
            selected_source: self.selected_source.kind,
            selected_source_index: self.selected_source.index,
            source_order: if self.sources_arranged {
                self.source_tabs.clone()
            } else {
                Vec::new()
            },
            source_names: self
                .source_names
                .iter()
                .map(|(&id, name)| (id, name.to_string()))
                .collect(),
            source_launch: self.source_launch.clone(),
            source_icons: self.source_icons.clone(),
            source_scan: self.source_scan.settings(cx),
            output_scan: self.output_scan.settings(cx),
            script_repository: repository.settings.clone(),
            stash_repository: repository.remote.stash.clone(),
            xbvr_repository: repository.remote.xbvr.clone(),
            faptap_repository: repository.remote.faptap.clone(),
            ofs: self.saved_ofs(SourceKind::Ofs.into(), cx),
            fapland: self.saved_ofs(SourceKind::FapLand.into(), cx),
            ive_source: self.saved_ofs(SourceKind::Ive.into(), cx),
            vlc: self.saved_vlc(0, cx),
            mpc: self.saved_tcp_source(SourceKind::Mpc.into(), cx),
            whirligig: self.saved_tcp_source(SourceKind::Whirligig.into(), cx),
            deovr: self.saved_tcp_source(SourceKind::DeoVr.into(), cx),
            heresphere: self.saved_tcp_source(SourceKind::HereSphere.into(), cx),
            edi: self.edi.saved_settings(cx),
            funlink: self.funlink.saved_settings(),
            ive: self.funlink.ive.clone(),
            inputs: self.inputs.settings.clone(),
            internal: self.saved_internal_settings(),
            emby: self.saved_server(SourceKind::Emby.into()),
            jellyfin: self.saved_server(SourceKind::Jellyfin.into()),
            plex: self.saved_server(SourceKind::Plex.into()),
            #[cfg(unix)]
            web: self.web.settings(cx),
            source_instances: self.saved_source_instances(cx),
            inverted_axes: self
                .axes
                .iter()
                .filter(|axis| axis.settings.invert_script)
                .map(|axis| axis.id)
                .collect(),
            motion: self.motion_settings.clone(),
            serial: self.serial.get(&0).map_or_else(Default::default, |serial| {
                serial.settings(self.output_expanded, cx)
            }),
            serial_instances: self
                .serial
                .iter()
                .filter(|(index, output)| **index != 0 && output.visible)
                .map(|(&index, output)| (index, output.settings(self.output_expanded, cx)))
                .collect(),
            udp: self.networks[&OutputKind::Udp.into()].settings(self.output_expanded, cx),
            tcp: self.networks[&OutputKind::Tcp.into()].settings(self.output_expanded, cx),
            websocket: self.networks[&OutputKind::WebSocket.into()]
                .settings(self.output_expanded, cx),
            pipe: self.networks[&OutputKind::Pipe.into()].settings(self.output_expanded, cx),
            network_instances,
            recording: self
                .recordings
                .get(&0)
                .map_or_else(Default::default, |output| {
                    output.settings(self.output_expanded)
                }),
            recording_instances: self
                .recordings
                .iter()
                .filter(|(index, output)| **index != 0 && output.visible)
                .map(|(&index, output)| (index, output.settings(self.output_expanded)))
                .collect(),
            buttplug: self
                .buttplugs
                .get(&0)
                .map_or_else(Default::default, |output| {
                    output.settings(self.output_expanded, cx)
                }),
            buttplug_instances: self
                .buttplugs
                .iter()
                .filter(|(index, output)| **index != 0 && output.visible)
                .map(|(&index, output)| (index, output.settings(self.output_expanded, cx)))
                .collect(),
            handy: self
                .handy_outputs
                .get(&0)
                .map_or_else(Default::default, |output| {
                    output.settings(self.output_expanded)
                }),
            handy_instances: self
                .handy_outputs
                .iter()
                .filter(|(index, output)| **index != 0 && output.visible)
                .map(|(&index, output)| (index, output.settings(self.output_expanded)))
                .collect(),
            output_expanded: Some(self.output_expanded),
            selected_output: self.selected_output.kind,
            selected_output_index: self.selected_output.index,
            output_order: self.output_order.clone(),
            heatmap: self.timeline.settings,
            shortcuts: self.shortcuts.read(cx).settings.clone(),
            plugin_views_expanded: self.plugin_strip.read(cx).expanded,
            updates: self.updates.clone(),
            theme: theme::Palette::get(cx).saved,
            interface: ui::Interface::get(cx).settings.clone(),
        }
    }

    /// Accepts a shortcut gesture while its input is still live.
    fn receive_button(&mut self, event: shortcuts::InputGesture, cx: &mut Context<Self>) {
        let live = match event.owner {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            shortcuts::InputOwner::Keyboard
            | shortcuts::InputOwner::WaylandGlobal
            | shortcuts::InputOwner::Mouse
            | shortcuts::InputOwner::Gamepad(_) => true,
            shortcuts::InputOwner::Output(id, generation) => match id.kind {
                OutputKind::Serial => self.serial.get(&id.index).is_some_and(|output| {
                    output.visible && output.live.accepts_gesture(generation)
                }),
                OutputKind::Udp => self.networks.get(&id).is_some_and(|output| {
                    output.visible && output.live.accepts_gesture(generation)
                }),
                _ => false,
            },
        };
        if live
            && let Err(error) = self
                .shortcuts
                .update(cx, |shortcuts, cx| shortcuts.receive(event, cx))
        {
            self.errors.report(error.into());
            cx.notify();
        }
    }
}

/// Seeks requested from the marker list.
fn subscribe_markers(
    markers: &Entity<markers::Markers>,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> Subscription {
    cx.subscribe_in(
        markers,
        window,
        |this: &mut Player, _, request: &markers::SeekRequest, _, cx| {
            match request.0 {
                Ok(time) => this.seek_time(time, cx),
                Err(error) => this.errors.report(error.to_string().into()),
            }
            cx.notify();
        },
    )
}

fn restore_mpv_source(
    settings: &DesktopSettings,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> (MpvSource, Entity<InputState>, Entity<InputState>) {
    let mut mpv_source = MpvSource::default();
    mpv_source.executable.clone_from(&settings.mpv_executable);
    mpv_source.arguments = settings.mpv_arguments.as_str().into();
    mpv_source.auto_connect = settings.mpv_auto_connect;
    mpv_source.set_auto_start(settings.mpv_auto_start);
    let executable = cx.new(|cx| {
        InputState::new(window, cx).default_value(
            settings
                .mpv_executable
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
    });
    let arguments = cx.new(|cx| {
        InputState::new(window, cx).default_value(mpv_source.arguments.to_utf8_lossy().as_ref())
    });
    (mpv_source, executable, arguments)
}

/// The axis editors, from the owner's initial snapshot.
fn restore_axes(
    playback: &DesktopPlayback,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> Vec<AxisScript> {
    let has_stroke = playback.axes().iter().any(|(id, _)| *id == AxisId::STROKE);
    let initial = playback.client().snapshot();
    playback
        .axes()
        .iter()
        .map(|(id, definition)| {
            let settings = initial
                .axis(*id)
                .map(|axis| axis.settings.clone())
                .unwrap_or_else(|| {
                    Arc::new(AxisSettings::new(*id, definition.default_value, has_stroke))
                });
            AxisScript {
                id: *id,
                label: id.to_string().into(),
                friendly_name: definition.friendly_name.clone().unwrap_or_default().into(),
                default_value: definition.default_value,
                resource: None,
                state: AxisState::default(),
                focus: cx.focus_handle(),
                revision: 0,
                motion: motion::MotionEditor::new(&settings, window, cx),
                provider_configuration: initial
                    .axis(*id)
                    .map(|axis| axis.provider_configuration)
                    .unwrap_or_default(),
                looping_file: initial.axis(*id).and_then(|axis| axis.looping_file.clone()),
                looping_script: initial
                    .axis(*id)
                    .and_then(|axis| axis.looping_script.clone()),
                looping_revision: 0,
                curve_points: initial.axis(*id).and_then(|axis| axis.curve_points.clone()),
                curve_time: initial.axis(*id).map_or(0.0, |axis| axis.curve_time),
                settings,
            }
        })
        .collect()
}

/// Motion edits of every axis, and the axis selection that follows focus.
fn subscribe_axes(
    axes: &[AxisScript],
    subscriptions: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<Player>,
) {
    for (index, axis) in axes.iter().enumerate() {
        subscriptions.extend(axis.motion.subscribe(axis.id, window, cx));
        subscriptions.push(cx.on_focus(&axis.focus, window, move |this, _, cx| {
            if this.selected != index {
                this.selected = index;
                this.selection_started = Some(Instant::now());
                cx.notify();
            }
        }));
    }
}

/// Shows queued snackbars once the window is visible again, and keeps the
/// saved location and the resize policy current.
fn observe_window(window: &mut Window, cx: &mut Context<Player>) -> [Subscription; 2] {
    [
        cx.observe_window_visibility(window, |this, visible, _, cx| {
            if visible.is_visible() && this.errors.has_queued_snackbars() {
                cx.notify();
            }
        }),
        cx.observe_window_bounds(window, |this, window, cx| {
            this.window_location.observe(window);
            this.window_resize.observe(window);
            // The first start page resizes freely, like the mixer.
            let policy = if ui::Interface::get(cx).settings.style != ui::InterfaceStyle::Classic {
                this.window_resize.release(window)
            } else {
                this.window_resize.apply(window, this.orientation.width())
            };
            if let Err(error) = policy {
                this.errors
                    .report(crate::i18n::tr().msg_app_window_resize_failed(error).into());
                cx.notify();
            }
        }),
    ]
}

fn restore_repository(
    settings: &mut DesktopSettings,
    playback: &DesktopPlayback,
    plugin_directory: &Path,
    runtime: &Handle,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> Entity<repository_settings::LocalRepositoryEditor> {
    let owner = cx.entity().downgrade();
    let remote = library_settings::LibraryEditor::new(
        std::mem::take(&mut settings.stash_repository),
        std::mem::take(&mut settings.xbvr_repository),
        std::mem::take(&mut settings.faptap_repository),
        playback.axes().iter().map(|(id, _)| *id).collect(),
        plugin_directory.to_path_buf(),
        window,
        cx,
    );
    let script_repository = std::mem::take(&mut settings.script_repository);
    cx.new(|cx| {
        repository_settings::LocalRepositoryEditor::new(
            script_repository,
            owner,
            SettingsFile::new(plugin_directory.with_file_name("script-library-indexes.json")),
            runtime.clone(),
            remote,
            window,
            cx,
        )
    })
}

type PluginServices = (
    watch::Sender<Option<(u64, plugins::MediaSource)>>,
    Entity<plugins::Plugins>,
    Entity<shortcuts::Shortcuts>,
);

/// Starts the plugin host and the shortcuts that can reach its actions.
fn start_plugins(
    shortcut_settings: shortcuts::ShortcutSettings,
    plugin_directory: PathBuf,
    playback: &DesktopPlayback,
    runtime: &Handle,
    buttons: shortcuts::ShortcutInput,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> PluginServices {
    let (plugin_media, media_requests) = plugins::media_service(runtime);
    let axis_service = plugins::axis_service(playback, plugin_media.subscribe(), runtime);
    let plugin_notifications = playback.plugin_notifications();
    let plugins = cx.new(|cx| {
        plugins::Plugins::start(
            plugin_directory,
            runtime,
            plugin_media.subscribe(),
            media_requests,
            axis_service,
            plugin_notifications,
            cx,
        )
    });
    let action_owner = cx.entity().downgrade();
    let shortcuts = cx.new(|cx| {
        shortcuts::Shortcuts::new(
            shortcut_settings,
            plugins.clone(),
            action_owner,
            buttons,
            runtime,
            window,
            cx,
        )
    });
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    shortcuts::mcp::register(&shortcuts, cx);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    mcp_state::register(cx.entity().downgrade(), cx);
    #[cfg(target_os = "linux")]
    if let Some(mouse) = &shortcuts.read(cx).focused_mouse {
        mouse.observe_activation(window, cx);
    }
    (plugin_media, plugins, shortcuts)
}

fn global_offset_input(
    offset: f64,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(format!("{offset:.2}"))
            .step(0.1)
    })
}

/// Applies sync and media-offset edits, and repaints for plugin view changes.
fn subscribe_editors(
    sync_editor: &Entity<sync_settings::SyncEditor>,
    global_offset_input: &Entity<InputState>,
    plugins: &Entity<plugins::Plugins>,
    cx: &mut Context<Player>,
) -> [Subscription; 3] {
    [
        cx.subscribe(
            sync_editor,
            |player, editor, _: &sync_settings::SyncEdited, cx| {
                let action = editor.read(cx).action();
                player.playback_command(action, cx);
                cx.notify();
            },
        ),
        cx.subscribe(
            global_offset_input,
            |player, input, event: &InputEvent, cx| {
                let offset = input
                    .read(cx)
                    .value()
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite());
                match (event, offset) {
                    (InputEvent::Change, Some(offset)) => player.set_media_offset(offset, cx),
                    (InputEvent::Blur | InputEvent::PressEnter { .. }, None) => {
                        player
                            .errors
                            .report(crate::i18n::tr().msg_app_media_offset_invalid().into());
                        cx.notify();
                    }
                    _ => {}
                }
            },
        ),
        cx.subscribe(plugins, |_, _, _: &plugins::PluginVisibilityChanged, cx| {
            cx.notify();
        }),
    ]
}

/// Delivers shortcut gestures from every input to the player, in order.
fn forward_button_input(
    mut button_input: tokio::sync::mpsc::UnboundedReceiver<shortcuts::InputGesture>,
    cx: &mut Context<Player>,
) {
    cx.spawn(async move |this, cx| {
        while let Some(event) = button_input.recv().await {
            if this
                .update(cx, |this, cx| this.receive_button(event, cx))
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}
