//! Script repositories run on the I/O executor. Each result is
//! admitted only for axes that have not changed since the search started.

use std::{
    collections::BTreeMap,
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{Context, EventEmitter, Task};
use rfp_adapters::{
    library::catalog::{self, AxisNames, MatchContext},
    playback::PlaybackAction,
    script_directory::{
        GroupKey, LibraryIndexes, LocalRepositoryQuery, LocalRepositorySettings, LocalScriptGroup,
        internal_repository_scripts, read_funscript_file, visit_local_script_groups,
    },
    sources::media::path_text,
};
use rfp_core::{
    axis::AxisId,
    device,
    media::{MediaContext, ResourceInfo, path::PathFlavor},
    playback::SyncReason,
    script::{Resource, Script, extensions::ExtensionCache, matching::NameMatcher},
    text::ClrString,
};

use tokio::{runtime::Handle, sync::mpsc};
use tokio_util::sync::CancellationToken;

use super::{Player, internal::ScriptLookup};
use crate::i18n::tr;

mod selector;

#[derive(Clone, Debug, Default)]
pub(super) struct SearchCancellation {
    files: Arc<AtomicBool>,
    network: CancellationToken,
}

impl SearchCancellation {
    pub fn cancel(&self) {
        self.files.store(true, Ordering::Relaxed);
        self.network.cancel();
    }
}

struct LocalSearch {
    settings: LocalRepositorySettings,
    indexes: LibraryIndexes,
    enabled: Vec<AxisId>,
    matching: Vec<AxisNames>,
    extensions: Arc<[ClrString]>,
    cancelled: SearchCancellation,
}

struct CatalogExtended {
    revision: u64,
}

impl EventEmitter<CatalogExtended> for Player {}

fn compare(a: &ClrString, b: &ClrString) -> std::cmp::Ordering {
    // Keep the desktop's stable UTF-16 search precedence.
    a.utf16_units().cmp(b.utf16_units())
}

impl LocalSearch {
    async fn run(
        self: &Arc<Self>,
        runtime: &Handle,
        directory: ClrString,
        name: ClrString,
        explicit_match: bool,
        publish: Option<mpsc::Sender<Vec<LocalScriptGroup>>>,
    ) -> io::Result<Vec<LocalScriptGroup>> {
        let this = self.clone();
        runtime
            .spawn_blocking(move || {
                let override_settings;
                let settings = if explicit_match && !this.settings.enabled {
                    override_settings = LocalRepositorySettings {
                        enabled: true,
                        ..this.settings.clone()
                    };
                    &override_settings
                } else {
                    &this.settings
                };
                let mut groups = Vec::new();
                visit_local_script_groups(
                    LocalRepositoryQuery {
                        directory: &directory,
                        media_name: &name,
                        settings,
                        cancelled: &this.cancelled.files,
                        indexes: Some(&this.indexes),
                    },
                    &this.enabled,
                    &this.matching,
                    &this.extensions,
                    compare,
                    |batch| {
                        if let Some(sender) = &publish {
                            sender.blocking_send(batch).map_err(|_| {
                                io::Error::new(io::ErrorKind::Interrupted, "script search closed")
                            })?;
                        } else {
                            groups.extend(batch);
                        }
                        Ok(())
                    },
                )?;
                Ok(groups)
            })
            .await
            .map_err(io::Error::other)?
    }
}

#[derive(Debug)]
pub(super) struct ScriptCatalog {
    groups: Arc<Vec<LocalScriptGroup>>,
    active: Option<GroupKey>,
    preferred: BTreeMap<AxisId, Arc<Resource>>,
    revision: u64,
    refreshing: bool,
    streaming: bool,
}

const GROUP_COLORS: [u32; 6] = [0xffab00, 0xaa00ff, 0x008cc9, 0x008443, 0xd94b59, 0x5754bd];

fn group_color(group: &LocalScriptGroup, index: usize) -> Option<u32> {
    (!group.is_single()).then_some(GROUP_COLORS[index % GROUP_COLORS.len()])
}

fn describes(resource: Option<&Resource>, candidate: &Resource) -> bool {
    resource.is_some_and(|resource| {
        !resource.is_linked()
            && resource.origin.name == candidate.origin.name
            && resource.origin.source == candidate.origin.source
    })
}

impl Player {
    pub(super) fn reload_script(&mut self, cx: &mut Context<Self>) {
        self.reload_axis_script(self.selected, cx);
    }

    pub(super) fn reload_axis_script(&mut self, axis_index: usize, cx: &mut Context<Self>) {
        if self.pending_media.is_none()
            && let Some(media) = self.repository_media.clone()
        {
            let axis = &mut self.axes[axis_index];
            self.script_revision = self.script_revision.wrapping_add(1);
            axis.revision = self.script_revision;
            let id = axis.id;
            self.find_scripts(media, vec![id], self.script_revision, cx);
        }
    }

    pub(super) fn apply_link_shortcut(
        &mut self,
        axis: AxisId,
        action: PlaybackAction,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let source = self.playback_source();
        let media = self.repository_media.clone();
        let admitted = self.playback.client().queue_for_source(action, source);
        cx.spawn(async move |this, cx| {
            let result = match admitted {
                Ok(completion) => completion.wait().await,
                Err(error) => Err(error),
            };
            this.update(cx, |player, cx| {
                if let Err(error) = result {
                    player.errors.report(error.to_string().into());
                    cx.notify();
                } else if player.playback_source() == source
                    && player.repository_media == media
                    && let Some(index) = player.axes.iter().position(|model| model.id == axis)
                {
                    // An explicit Link action also reruns repository discovery
                    // when the configured target is already selected.
                    player.reload_axis_script(index, cx);
                }
            })
            .map_err(|error| error.to_string())
        })
    }

    pub(super) fn find_scripts(
        &mut self,
        media: Arc<ResourceInfo<MediaContext>>,
        requested: Vec<AxisId>,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        if requested.is_empty() {
            return;
        }
        self.playback_command(
            PlaybackAction::SyncFor {
                reason: SyncReason::ScriptReload,
                axes: Some(requested.clone()),
            },
            cx,
        );
        let Some(name) = media.name.clone() else {
            return;
        };
        let foreign_path = self
            .current_kind()
            .is_some_and(super::SourceKind::remote_paths)
            && media
                .path()
                .and_then(ClrString::as_str)
                .is_some_and(|path| {
                    rfp_adapters::sources::media::remote_path_flavor(path) != PathFlavor::native()
                });
        let directory = if foreign_path {
            ClrString::empty()
        } else {
            media.source.clone().unwrap_or_else(ClrString::empty)
        };
        let cancelled = self.repository_search.clone();
        let search = Arc::new(self.local_search(cancelled.clone(), cx));
        if let Some(lookup) = self.internal.script_lookup.clone() {
            self.read_internal_script(lookup, search, requested, revision, cx);
            return;
        }
        let repository = self.local_repository.read(cx);
        let stash = repository.remote.stash.clone();
        let key = repository.remote.key(cx);
        let xbvr = repository.remote.xbvr.clone();
        let faptap = repository.remote.faptap.clone();
        let media_path = media.path().map(|path| path.to_utf8_lossy().into_owned());
        let runtime = self.runtime.clone();
        let publish_early =
            self.script_catalog.is_none() && !self.plugins.read(cx).watches_script_search();
        let (batches, mut incoming) = mpsc::channel(8);
        let task = self.runtime.spawn(async move {
            let context = MatchContext {
                axes: &search.enabled,
                aliases: &search.matching,
                extensions: &search.extensions,
                cancel: &search.cancelled.network,
            };
            // Local matching from a remote repository uses the same libraries,
            // even when direct discovery is disabled.
            let match_primary = |directory: String, name: String| {
                let runtime = runtime.clone();
                let search = search.clone();
                async move {
                    search
                        .run(
                            &runtime,
                            ClrString::from(catalog::local_directory(&directory)),
                            ClrString::from(name),
                            true,
                            None,
                        )
                        .await
                }
            };
            let path = media_path.as_deref().unwrap_or_default();
            let (local, stash, xbvr, faptap) = tokio::join!(
                search.run(&runtime, directory, name, false, Some(batches)),
                catalog::stash(stash, key.as_deref(), path, context, &match_primary),
                catalog::xbvr(xbvr, path, context, &match_primary),
                catalog::faptap(faptap, path, context),
            );
            let mut remote_groups = Vec::new();
            let mut errors = Vec::new();
            if let Err(error) = local {
                errors.push(tr().msg_library_repository_local_error(error.to_string()));
            }
            for (name, result) in [("Stash", stash), ("XBVR", xbvr), ("FapTap", faptap)] {
                match result {
                    Ok(remote) => remote_groups.extend(remote),
                    Err(error) => errors
                        .push(tr().msg_library_repository_remote_error(name, error.to_string())),
                }
            }
            Ok::<_, io::Error>((remote_groups, errors))
        });
        cx.spawn(async move |this, cx| {
            let mut groups = Vec::new();
            let mut published = false;
            loop {
                let batch = tokio::select! {
                    biased;
                    _ = cancelled.network.cancelled() => return,
                    batch = incoming.recv() => batch,
                };
                let Some(batch) = batch else {
                    break;
                };
                groups.extend(batch);
                if publish_early {
                    let _ = this.update(cx, |this, cx| {
                        this.publish_streamed_scripts(
                            &requested,
                            revision,
                            &mut groups,
                            &mut published,
                            cx,
                        );
                    });
                }
            }
            let result = super::task_result(task.await);
            if cancelled.network.is_cancelled() {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.finish_script_search(&requested, revision, groups, published, result, cx);
            });
        })
        .detach();
    }

    /// The local repository query for the enabled axes and their known aliases.
    fn local_search(&self, cancelled: SearchCancellation, cx: &Context<Self>) -> LocalSearch {
        let repository = self.local_repository.read(cx);
        let settings = repository.settings.clone();
        let indexes = repository.indexes.clone();
        let mut enabled = Vec::with_capacity(self.axes.len());
        let mut matching = Vec::with_capacity(self.axes.len());
        for (id, axis) in self.playback.axes() {
            enabled.push(*id);
            let aliases = axis
                .funscript_names
                .iter()
                .flatten()
                .map(|alias| alias.as_deref().map(ClrString::from))
                .collect();
            matching.push((*id, aliases));
        }
        let aliases = device::presets()
            .into_iter()
            .flat_map(|device| device.axes.into_iter().flatten().flatten())
            .flat_map(|axis| axis.funscript_names.into_iter().flatten())
            .map(|alias| alias.map(ClrString::from))
            .chain(
                matching
                    .iter()
                    .flat_map(|(_, names): &AxisNames| names.iter().cloned()),
            )
            .collect::<Vec<_>>();
        let extensions =
            ExtensionCache::default().get_or_init(aliases.iter().map(Option::as_ref), compare);
        LocalSearch {
            settings,
            indexes,
            enabled,
            matching,
            extensions,
            cancelled,
        }
    }

    /// Publishes streamed local matches before remote repositories finish,
    /// once a requested axis without a manual selection has a match.
    fn publish_streamed_scripts(
        &mut self,
        requested: &[AxisId],
        revision: u64,
        groups: &mut Vec<LocalScriptGroup>,
        published: &mut bool,
        cx: &mut Context<Self>,
    ) {
        if *published {
            self.extend_script_catalog(revision, std::mem::take(groups), cx);
        } else if self.script_catalog.is_none() {
            let axes = self.catalog_axes(requested, revision);
            let has_selection = self.axes.iter().any(|axis| {
                axes.contains(&axis.id)
                    && !axis.settings.has_script_link_priority()
                    && !axis.settings.lock_script
                    && axis
                        .resource
                        .as_ref()
                        .is_some_and(|script| !script.is_linked())
            });
            if !has_selection
                && groups.iter().any(|group| {
                    self.axes.iter().any(|axis| {
                        axes.contains(&axis.id)
                            && !axis.settings.has_script_link_priority()
                            && group.scripts.contains_key(&axis.id)
                    })
                })
            {
                self.apply_script_catalog(std::mem::take(groups), axes, revision, true, cx);
                *published = true;
            }
        }
    }

    /// Applies the completed search to axes still at the searched revision.
    fn finish_script_search(
        &mut self,
        requested: &[AxisId],
        revision: u64,
        mut groups: Vec<LocalScriptGroup>,
        published: bool,
        result: Result<(Vec<LocalScriptGroup>, Vec<String>), String>,
        cx: &mut Context<Self>,
    ) {
        let axes = self.catalog_axes(requested, revision);
        if axes.is_empty() && !published {
            return;
        }
        if published
            && let Some(catalog) = &mut self.script_catalog
            && catalog.revision == revision
        {
            catalog.streaming = false;
        }
        match result {
            Ok((remote, errors)) => {
                if !errors.is_empty() {
                    self.errors.report(errors.join("\n").into());
                }
                if published {
                    self.extend_script_catalog(revision, remote, cx);
                } else {
                    for group in remote {
                        if !groups.iter().any(|known| known.key == group.key) {
                            groups.push(group);
                        }
                    }
                    self.apply_script_catalog(groups, axes, revision, false, cx);
                }
            }
            Err(error) => {
                self.errors.report(error.into());
                cx.notify();
            }
        }
    }

    fn read_internal_script(
        &self,
        lookup: ScriptLookup,
        search: Arc<LocalSearch>,
        requested: Vec<AxisId>,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        let cancelled = search.cancelled.network.clone();
        let task = self.runtime.spawn_blocking(move || {
            let path = lookup.path;
            if lookup.load_additional_scripts {
                let directory = path.parent().map_or_else(ClrString::empty, path_text);
                let name = path.file_name().map(|name| path_text(name.as_ref()));
                let matcher = NameMatcher::new(&search.extensions, PathFlavor::native());
                let Some(name) = matcher
                    .base_name_with_extension(name.as_ref())
                    .map_err(io::Error::other)?
                else {
                    return Ok(BTreeMap::new());
                };
                return internal_repository_scripts(
                    LocalRepositoryQuery {
                        directory: &directory,
                        media_name: &name,
                        settings: &search.settings,
                        cancelled: &search.cancelled.files,
                        indexes: Some(&search.indexes),
                    },
                    &search.enabled,
                    &search.matching,
                    &search.extensions,
                    compare,
                );
            }
            Ok(match read_funscript_file(&path, &search.enabled) {
                Ok(Script::Single(resource)) => {
                    // A playlist entry in this mode is the primary script even
                    // when its filename ends in a known axis suffix.
                    let matcher = NameMatcher::new(&[], PathFlavor::native());
                    let axes = matcher
                        .axes_for_name_kind(
                            search
                                .matching
                                .iter()
                                .map(|(axis, aliases)| (*axis, aliases.as_slice())),
                            resource.origin.name.as_ref(),
                            true,
                        )
                        .unwrap_or_default();
                    let resource = Arc::new(resource);
                    axes.into_iter()
                        .map(|axis| (axis, resource.clone()))
                        .collect()
                }
                Ok(Script::Multi { resources, .. }) => resources
                    .into_iter()
                    .map(|(axis, resource)| (axis, Arc::new(resource)))
                    .collect(),
                Err(error) => {
                    log::debug!(
                        "Cannot read Internal playlist script {}: {error}",
                        path.display()
                    );
                    BTreeMap::new()
                }
            })
        });
        cx.spawn(async move |this, cx| {
            let resources = tokio::select! {
                biased;
                _ = cancelled.cancelled() => return,
                result = task => super::task_result(result),
            };
            let _ = this.update(cx, |this, cx| {
                let axes = this.catalog_axes(&requested, revision);
                if axes.is_empty() {
                    return;
                }
                match resources {
                    Ok(resources) => {
                        if resources.is_empty() {
                            this.internal_control_for_item(
                                rfp_adapters::sources::internal::InternalControl::Play(false),
                                this.internal.item_revision,
                                cx,
                            );
                        }
                        let scripts = axes
                            .iter()
                            .map(|&axis| (axis, resources.get(&axis).cloned()))
                            .collect();
                        this.playback_command(
                            PlaybackAction::RepositoryScripts { axes, scripts },
                            cx,
                        );
                    }
                    Err(error) => this.errors.report(error.to_string().into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn catalog_axes(&self, requested: &[AxisId], revision: u64) -> Vec<AxisId> {
        requested
            .iter()
            .copied()
            .filter(|id| {
                self.axes
                    .iter()
                    .any(|axis| axis.id == *id && axis.revision == revision)
            })
            .collect()
    }

    fn extend_script_catalog(
        &mut self,
        revision: u64,
        groups: Vec<LocalScriptGroup>,
        cx: &mut Context<Self>,
    ) {
        if let Some(catalog) = self
            .script_catalog
            .as_mut()
            .filter(|catalog| catalog.revision == revision && !catalog.refreshing)
            && !groups.is_empty()
        {
            let current = Arc::make_mut(&mut catalog.groups);
            let first_new_group = current.len();
            for group in groups {
                if !current.iter().any(|known| known.key == group.key) {
                    current.push(group);
                }
            }
            if current.len() != first_new_group {
                cx.emit(CatalogExtended { revision });
            }
        }
        cx.notify();
    }
    pub(super) fn repository_catalog_needs_search(&self) -> bool {
        self.script_catalog
            .as_ref()
            .is_none_or(|catalog| catalog.refreshing)
    }

    pub(super) fn repository_settings_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(catalog) = &mut self.script_catalog {
            catalog.refreshing = true;
        }
        cx.notify();
        if self.pending_media.is_some() {
            return;
        }
        let Some(media) = self.repository_media.clone() else {
            return;
        };
        self.invalidate_script_reads();
        let axes = self.axes.iter().map(|axis| axis.id).collect();
        self.find_scripts(media, axes, self.script_revision, cx);
    }

    fn apply_script_catalog(
        &mut self,
        groups: Vec<LocalScriptGroup>,
        axes: Vec<AxisId>,
        revision: u64,
        streaming: bool,
        cx: &mut Context<Self>,
    ) {
        let eligible = |axis: &super::AxisScript| {
            axes.contains(&axis.id) && !axis.settings.has_script_link_priority()
        };
        let previous = self.script_catalog.as_ref();
        if previous.is_none_or(|catalog| catalog.revision <= revision) {
            // Reload should keep the current group. If it disappeared, another
            // group can still be selected explicitly and applied to every axis.
            let active = previous
                .and_then(|catalog| {
                    catalog.active.as_ref().filter(|key| {
                        !catalog.refreshing || groups.iter().any(|group| group.key == **key)
                    })
                })
                .cloned()
                .or_else(|| {
                    self.axes
                        .iter()
                        .filter(|axis| eligible(axis) && !axis.settings.lock_script)
                        .find_map(|axis| {
                            groups.iter().find(|group| {
                                group.scripts.get(&axis.id).is_some_and(|scripts| {
                                    scripts
                                        .iter()
                                        .any(|script| describes(axis.resource.as_deref(), script))
                                })
                            })
                        })
                        .map(|group| group.key.clone())
                })
                .or_else(|| {
                    groups
                        .iter()
                        .find(|group| {
                            self.axes
                                .iter()
                                .filter(|axis| eligible(axis))
                                .any(|axis| group.scripts.contains_key(&axis.id))
                        })
                        .map(|group| group.key.clone())
                });
            self.script_catalog = Some(ScriptCatalog {
                groups: Arc::new(groups),
                preferred: previous
                    .filter(|catalog| catalog.active == active)
                    .map(|catalog| catalog.preferred.clone())
                    .unwrap_or_default(),
                active,
                revision,
                refreshing: false,
                streaming,
            });
        }
        let mut scripts = Vec::new();
        if let Some(catalog) = &self.script_catalog
            && let Some(key) = &catalog.active
            && let Some(group) = catalog.groups.iter().find(|group| &group.key == key)
        {
            for axis in self.axes.iter().filter(|axis| eligible(axis)) {
                if let Some(candidates) = group.scripts.get(&axis.id) {
                    let selected = candidates
                        .iter()
                        .find(|candidate| describes(axis.resource.as_deref(), candidate))
                        .or_else(|| {
                            let preferred = catalog.preferred.get(&axis.id).map(Arc::as_ref);
                            candidates
                                .iter()
                                .find(|candidate| describes(preferred, candidate))
                        });
                    scripts.push((axis.id, selected.or_else(|| candidates.first()).cloned()));
                } else if group.is_multi_axis_file() {
                    scripts.push((axis.id, None));
                }
            }
        }
        self.playback_command(PlaybackAction::RepositoryScripts { axes, scripts }, cx);
        cx.notify();
    }

    fn choose_catalog_script(
        &mut self,
        revision: u64,
        axis_index: usize,
        key: &GroupKey,
        script: &Arc<Resource>,
        cx: &mut Context<Self>,
    ) {
        let Some(catalog) = &mut self.script_catalog else {
            return;
        };
        if self.pending_media.is_some()
            || catalog.refreshing
            || axis_index != self.selected
            || catalog.revision != revision
        {
            return;
        }
        let axis = &self.axes[axis_index];
        if axis.settings.has_script_link_priority()
            || (axis.settings.lock_script && axis.resource.is_some())
        {
            return;
        }
        let id = axis.id;
        let Some(group) = catalog.groups.iter().find(|group| &group.key == key) else {
            return;
        };
        let Some(script) = group.scripts.get(&id).and_then(|scripts| {
            scripts
                .iter()
                .find(|candidate| Arc::ptr_eq(candidate, script))
                .cloned()
        }) else {
            return;
        };
        let switching = catalog.active.as_ref() != Some(&group.key);
        if switching {
            catalog.preferred.clear();
        }
        catalog.preferred.insert(id, script.clone());
        catalog.active = Some(group.key.clone());
        self.script_revision = self.script_revision.wrapping_add(1);
        let defaults: Option<rfp_adapters::script_directory::RepositoryScripts> =
            switching.then(|| {
                self.axes
                    .iter_mut()
                    .filter(|axis| axis.id != id)
                    .map(|axis| {
                        axis.revision = self.script_revision;
                        (
                            axis.id,
                            group
                                .scripts
                                .get(&axis.id)
                                .and_then(|scripts| scripts.first())
                                .cloned(),
                        )
                    })
                    .collect()
            });
        self.axes[axis_index].revision = self.script_revision;
        self.playback_command(
            PlaybackAction::SelectRepositoryScript {
                id,
                script,
                defaults,
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn preferred_link_script(&self, axis: AxisId) -> Option<Arc<Resource>> {
        let catalog = self.script_catalog.as_ref()?;
        let active = catalog.active.as_ref()?;
        let group = catalog.groups.iter().find(|group| &group.key == active)?;
        let candidates = group.scripts.get(&axis)?;
        let previous = catalog.preferred.get(&axis).map(Arc::as_ref);
        candidates
            .iter()
            .find(|candidate| describes(previous, candidate))
            .or_else(|| candidates.first())
            .cloned()
    }
}
