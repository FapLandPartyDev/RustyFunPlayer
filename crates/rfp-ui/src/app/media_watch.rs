//! Follows a connected media source: resolves its paths, forwards its clock to
//! playback and starts script searches for new media.

use tokio::sync::oneshot;

use super::*;

/// What the watcher remembers between media events.
#[derive(Default)]
struct MediaWatch {
    last_path: Option<Arc<str>>,
    resolved_item_revision: Option<u64>,
    internal_lookup: Option<internal::ScriptLookup>,
}

impl MediaWatch {
    /// Reports playlist item changes as their path and item revision.
    fn item(&mut self, event: Option<MediaEvent>) -> (Option<MediaEvent>, Option<u64>) {
        match event {
            Some(MediaEvent::ItemChanged { path, revision }) => {
                self.resolved_item_revision = Some(revision);
                (Some(MediaEvent::Path(path)), Some(revision))
            }
            Some(MediaEvent::InternalItemChanged {
                path,
                revision,
                load_additional_scripts,
            }) => {
                let media_path = path.to_string_lossy().into_owned().into();
                self.internal_lookup = Some(internal::ScriptLookup {
                    path,
                    load_additional_scripts,
                });
                self.resolved_item_revision = Some(revision);
                (Some(MediaEvent::Path(media_path)), Some(revision))
            }
            event => (event, None),
        }
    }

    /// Whether `event` repeats the current path with nothing new to resolve.
    fn repeats(
        &self,
        event: &Option<MediaEvent>,
        item_revision: Option<u64>,
        modifiers_changed: bool,
    ) -> bool {
        if let Some(MediaEvent::Path(path)) = event
            && item_revision.is_none()
            && self.last_path.as_ref() == Some(path)
            && !modifiers_changed
        {
            return true;
        }
        false
    }

    fn record(&mut self, event: &Option<MediaEvent>) {
        match event {
            Some(MediaEvent::Path(path)) => self.last_path = Some(path.clone()),
            Some(MediaEvent::Reset) => {
                self.last_path = None;
                self.resolved_item_revision = None;
                self.internal_lookup = None;
            }
            _ => {}
        }
    }
}

type PathBarrier = (watch::Sender<()>, watch::Receiver<()>);

/// A resolved media event on its way to the player.
struct ResolvedMedia {
    event: MediaEvent,
    motion: Result<Option<MediaUpdate>, String>,
    receipt: Option<MediaReceipt<std::io::Error>>,
    modifiers_changed: bool,
    path_revision: Option<u64>,
    path_barrier: Option<PathBarrier>,
}

impl Player {
    pub(super) fn watch_media(
        &self,
        updates: MediaEvents,
        generation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let runtime = self.runtime.clone();
        let mut updates = updates.relay_motion(&runtime, self.playback.client(), generation);
        let remote_paths = self.current_kind().is_some_and(SourceKind::remote_paths);
        let mut modifiers = self.media_path_modifiers.subscribe();
        cx.spawn_in(window, async move |this, cx| {
            let mut watch = MediaWatch::default();
            loop {
                // A resource delivery stays held until this event is handled.
                let (event, receipt, _order, modifiers_changed) = tokio::select! {
                    biased;
                    event = updates.recv() => received(event),
                    changed = modifiers.changed() => {
                        if changed.is_err() {
                            break;
                        }
                        let Some(path) = watch.last_path.clone() else {
                            continue;
                        };
                        (Some(MediaEvent::Path(path)), None, None, true)
                    }
                };
                let (event, item_revision) = match event {
                    Some(MediaEvent::ControlsChanged) => {
                        if this
                            .update(cx, |this, cx| {
                                if this.generation == generation {
                                    cx.notify();
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    Some(MediaEvent::PlaylistEnd { revision, attempt }) => {
                        if this
                            .update(cx, |this, cx| {
                                if this.generation == generation {
                                    this.complete_internal_item(revision, attempt, cx);
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    event => watch.item(event),
                };
                if watch.repeats(&event, item_revision, modifiers_changed) {
                    continue;
                }
                watch.record(&event);
                let path_barrier = (!modifiers_changed
                    && matches!(event, Some(MediaEvent::Path(_))))
                .then(|| watch::channel(()));
                let mut path_revision = None;
                if !modifiers_changed
                    && matches!(event, Some(MediaEvent::Path(_) | MediaEvent::Reset) | None)
                {
                    let active = this.update(cx, |this, _| {
                        this.begin_media_change(
                            generation,
                            item_revision,
                            &watch.internal_lookup,
                            path_barrier.as_ref(),
                        )
                    });
                    match active {
                        Ok(Some(revision)) => path_revision = revision,
                        _ => break,
                    }
                }
                let Some(event) = event else {
                    let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                        if this.generation == generation {
                            this.disconnect_source(None, window, cx);
                        }
                    });
                    break;
                };
                let motion = resolve_update(
                    &event,
                    remote_paths,
                    &runtime,
                    &mut modifiers,
                    watch.resolved_item_revision,
                )
                .await;
                let resolved = ResolvedMedia {
                    event,
                    motion,
                    receipt,
                    modifiers_changed,
                    path_revision,
                    path_barrier,
                };
                let active = this.update(cx, |this, cx| {
                    this.apply_media_event(generation, resolved, cx)
                });
                if !matches!(active, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Retires the old media's script reads before a new path or a reset.
    /// Returns `None` once `generation` is no longer the connected source,
    /// otherwise the script revision a new path starts.
    fn begin_media_change(
        &mut self,
        generation: u64,
        item_revision: Option<u64>,
        internal_lookup: &Option<internal::ScriptLookup>,
        path_barrier: Option<&PathBarrier>,
    ) -> Option<Option<u64>> {
        if self.generation != generation {
            return None;
        }
        self.media_epoch = self.media_epoch.wrapping_add(1);
        if matches!(self.session, Some(SourceSession::Internal(_))) {
            self.internal.item_revision = item_revision;
        }
        // EDI names each scene's scripts directly, like an Internal playlist item.
        if matches!(
            self.session,
            Some(SourceSession::Internal(_) | SourceSession::Edi(_))
        ) {
            self.internal.script_lookup.clone_from(internal_lookup);
        }
        self.media_navigation.cancel_skip();
        // A read admitted for the old media must not reappear
        // after the source clears its scripts for a new path.
        if let Some((_, receiver)) = path_barrier {
            self.invalidate_script_reads();
            self.pending_media = Some(receiver.clone());
            Some(Some(self.script_revision))
        } else {
            self.invalidate_script_loads();
            Some(None)
        }
    }

    /// Applies one media event. Returns false once `generation` is no longer
    /// the connected source.
    fn apply_media_event(
        &mut self,
        generation: u64,
        resolved: ResolvedMedia,
        cx: &mut Context<Self>,
    ) -> bool {
        let ResolvedMedia {
            event,
            motion,
            receipt,
            modifiers_changed,
            mut path_revision,
            path_barrier,
        } = resolved;
        if self.generation != generation {
            return false;
        }
        // The playback snapshot drives both scrubbers. Position
        // packets also feed shortcuts, which read the source clock.
        let mut redraw = !matches!(event, MediaEvent::Position { .. });
        match motion {
            Ok(Some(update)) => {
                // A source can announce duration before its path, or
                // keep the duration when replacing a same-length file.
                let auto_skip = !modifiers_changed
                    && matches!(
                        update,
                        MediaUpdate::Duration(_)
                            | MediaUpdate::Resource {
                                resource: Some(_),
                                ..
                            }
                    );
                // Use the watcher's ordered resource updates. The
                // presentation snapshot may coalesce A → B → A.
                let reload = match &update {
                    MediaUpdate::Resource { resource, .. } => {
                        if modifiers_changed {
                            if self.repository_media == *resource {
                                return true;
                            }
                            self.media_navigation.cancel_skip();
                            self.invalidate_script_reads();
                            path_revision = Some(self.script_revision);
                        }
                        if self.repository_media != *resource
                            || self.repository_catalog_needs_search()
                        {
                            resource.clone()
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                self.publish_playback_command(
                    PlaybackAction::Media(update),
                    generation,
                    receipt,
                    cx,
                );
                if let (Some(resource), Some(revision)) = (reload, path_revision) {
                    let axes = self
                        .axes
                        .iter()
                        .filter(|axis| axis.revision == revision)
                        .map(|axis| axis.id)
                        .collect();
                    self.find_scripts(resource, axes, revision, cx);
                }
                if auto_skip {
                    self.schedule_auto_skip(generation, cx);
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.errors.report(error.into());
                redraw = true;
            }
        }
        if let Some((sender, _)) = path_barrier {
            self.pending_media = None;
            // Manual actions admitted during path resolution can now
            // apply behind the already queued media reset.
            sender.send_replace(());
        }
        self.media.apply(event);
        if redraw {
            cx.notify();
        }
        true
    }
}

type Received = (
    Option<MediaEvent>,
    Option<MediaReceipt<std::io::Error>>,
    Option<oneshot::Sender<()>>,
    bool,
);

/// Splits a delivery into its event, its clock receipt and the hold on a
/// resource delivery.
fn received(delivery: Option<MediaDelivery<std::io::Error>>) -> Received {
    match delivery {
        Some(MediaDelivery::Clock(event, receipt)) => (Some(event), Some(receipt), None, false),
        Some(MediaDelivery::Resource(event, resume)) => (Some(event), None, Some(resume), false),
        None => (None, None, None, false),
    }
}

/// The playback update for `event`, resolving a path with the latest
/// media-path modifiers.
async fn resolve_update(
    event: &MediaEvent,
    remote_paths: bool,
    runtime: &Handle,
    modifiers: &mut watch::Receiver<Arc<[MediaPathModifier]>>,
    item_revision: Option<u64>,
) -> Result<Option<MediaUpdate>, String> {
    match event {
        MediaEvent::Path(path) => media_path::resolve_latest_resource(
            ClrString::from(path.clone()),
            remote_paths,
            runtime,
            modifiers,
        )
        .await
        .map(|resource| {
            Some(MediaUpdate::Resource {
                resource,
                reload_scripts: false,
                item_revision,
            })
        }),
        MediaEvent::Reset => Ok(Some(MediaUpdate::Reset)),
        MediaEvent::Playing(playing) => Ok(Some(MediaUpdate::Playing(*playing))),
        MediaEvent::Duration(time) => Ok(Some(MediaUpdate::Duration(*time))),
        MediaEvent::DurationCleared => Ok(Some(MediaUpdate::DurationCleared)),
        MediaEvent::Position { time, force_seek } => Ok(Some(MediaUpdate::Position {
            time: *time,
            force_seek: *force_seek,
        })),
        MediaEvent::Speed(speed) => Ok(Some(MediaUpdate::Speed(*speed))),
        MediaEvent::ItemChanged { .. }
        | MediaEvent::InternalItemChanged { .. }
        | MediaEvent::PlaylistEnd { .. }
        | MediaEvent::ControlsChanged => Ok(None),
    }
}
