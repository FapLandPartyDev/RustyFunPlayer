//! Manual script loading: file reads and axis assignments for a script drop
//! or file picker, and the per-axis script menu.

use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

pub(super) use rfp_adapters::script_directory::read_funscript_file as read;
use rfp_core::{
    axis::AxisId,
    device,
    media::path::PathFlavor,
    script::{Resource, Script, extensions::ExtensionCache, matching::NameMatcher},
    text::ClrString,
};

use super::*;
use crate::i18n::tr;

#[derive(Debug)]
pub(super) struct Batch {
    pub scripts: Vec<(AxisId, Option<Arc<Resource>>)>,
    pub errors: Vec<String>,
}

pub(super) fn read_batch(
    paths: Vec<PathBuf>,
    matching: &[(AxisId, Vec<Option<ClrString>>)],
    drop_axis: AxisId,
) -> Batch {
    let axes = matching.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    let select_by_name = paths.len() > 1;
    let extensions = if select_by_name {
        preset_extensions()
    } else {
        &[]
    };
    let matcher = NameMatcher::new(extensions, PathFlavor::native());
    let mut assigned = Vec::with_capacity(axes.len());
    let mut errors = Vec::new();
    for file in paths {
        let result = read(&file, &axes).inspect(|_| {
            log::trace!("Read script {}", file.display());
        });
        match result {
            Ok(Script::Single(resource)) if !select_by_name => {
                assign(
                    &mut assigned,
                    drop_axis,
                    Some(Arc::new(resource)),
                    AssignmentSource::DropTarget,
                );
            }
            Ok(Script::Single(resource)) => {
                let name = resource.origin.name.as_ref();
                // Explicit filename aliases outrank the drop target. A file
                // with no recognized suffix belongs to the pointed-at axis.
                let mut targets = matcher
                    .axes_for_name_kind(
                        matching
                            .iter()
                            .map(|(id, aliases)| (*id, aliases.as_slice())),
                        name,
                        false,
                    )
                    .unwrap_or_default();
                let source = if targets.is_empty() {
                    if !matcher
                        .base_name_with_extension(name)
                        .is_ok_and(|base| base.as_ref() == name)
                    {
                        // A known device suffix names an unavailable axis.
                        continue;
                    }
                    targets.push(drop_axis);
                    AssignmentSource::DropTarget
                } else {
                    AssignmentSource::Filename
                };
                let resource = Some(Arc::new(resource));
                for axis in targets {
                    assign(&mut assigned, axis, resource.clone(), source);
                }
            }
            Ok(Script::Multi { resources, .. }) if resources.is_empty() && !select_by_name => {
                assign(&mut assigned, drop_axis, None, AssignmentSource::DropTarget);
            }
            Ok(Script::Multi { resources, .. }) => {
                for (axis, resource) in resources {
                    assign(
                        &mut assigned,
                        axis,
                        Some(Arc::new(resource)),
                        AssignmentSource::Embedded,
                    );
                }
            }
            Err(error) => {
                let detail = format!("{}: {error}", file.display());
                log::error!("Cannot load script {detail}");
                errors.push(detail);
            }
        }
    }
    Batch {
        scripts: assigned
            .into_iter()
            .map(|assignment| (assignment.axis, assignment.resource))
            .collect(),
        errors,
    }
}

fn preset_extensions() -> &'static [ClrString] {
    static EXTENSIONS: OnceLock<Arc<[ClrString]>> = OnceLock::new();
    EXTENSIONS.get_or_init(|| {
        let aliases = device::presets()
            .into_iter()
            .flat_map(|device| device.axes.into_iter().flatten().flatten())
            .flat_map(|axis| axis.funscript_names.into_iter().flatten())
            .map(|alias| alias.map(ClrString::from))
            .collect::<Vec<_>>();
        ExtensionCache::default().get_or_init(aliases.iter().map(Option::as_ref), |left, right| {
            left.utf16_units().cmp(right.utf16_units())
        })
    })
}

struct Assignment {
    axis: AxisId,
    resource: Option<Arc<Resource>>,
    source: AssignmentSource,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum AssignmentSource {
    DropTarget,
    Filename,
    Embedded,
}

fn assign(
    assignments: &mut Vec<Assignment>,
    axis: AxisId,
    resource: Option<Arc<Resource>>,
    source: AssignmentSource,
) {
    let candidate = Assignment {
        axis,
        resource,
        source,
    };
    if let Some(previous) = assignments.iter_mut().find(|entry| entry.axis == axis) {
        if previous.source < source {
            *previous = candidate;
        }
    } else {
        assignments.push(candidate);
    }
}

impl Player {
    pub(super) fn open_script(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected;
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr().msg_media_script_load_prompt().into()),
        });
        cx.spawn(async move |this, cx| {
            let path = match prompt.await {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => paths.remove(0),
                Ok(Ok(_)) => return,
                result => {
                    let _ = this.update(cx, |this, cx| {
                        this.errors.report(
                            tr().msg_media_script_picker_failed(format!("{result:?}"))
                                .into(),
                        );
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.load_scripts(vec![path], selected, ScriptLoad::Manual, cx)
                    .detach();
            });
        })
        .detach();
    }

    pub(super) fn clear_script(&mut self, cx: &mut Context<Self>) {
        self.clear_axis_script(self.selected, cx);
    }

    pub(super) fn clear_axis_script(&mut self, axis_index: usize, cx: &mut Context<Self>) {
        self.timeline.clear_preview();
        self.script_revision = self.script_revision.wrapping_add(1);
        let axis = &mut self.axes[axis_index];
        axis.revision = self.script_revision;
        let id = axis.id;
        self.playback_command(PlaybackAction::ClearScript(id), cx);
        cx.notify();
    }

    pub(super) fn invalidate_script_loads(&mut self) {
        self.script_catalog = None;
        self.repository_media = None;
        self.invalidate_script_reads();
    }

    pub(super) fn invalidate_script_reads(&mut self) {
        self.repository_search.cancel();
        self.repository_search = Default::default();
        self.script_revision = self.script_revision.wrapping_add(1);
        for axis in &mut self.axes {
            axis.revision = self.script_revision;
        }
    }

    pub(super) fn open_script_location(&self, cx: &mut Context<Self>) {
        let Some(source) = self.axes[self.selected]
            .resource
            .as_ref()
            .and_then(|resource| resource.origin.source.clone())
        else {
            return;
        };
        let task = cx.background_executor().spawn(async move {
            let path = rfp_adapters::sources::media::native_path(&source)?;
            if path.is_dir() {
                Some(path)
            } else {
                path.parent()
                    .filter(|directory| directory.is_dir())
                    .map(PathBuf::from)
            }
        });
        cx.spawn(async move |this, cx| {
            if let Some(directory) = task.await {
                let _ = this.update(cx, |_, cx| cx.open_with_system(&directory));
            }
        })
        .detach();
    }

    pub(super) fn script_menu(&self, cx: &Context<Self>) -> impl IntoElement {
        let axis = &self.axes[self.selected];
        let has_script = axis.resource.is_some();
        let id = axis.id;
        let locked = axis.settings.lock_script;
        let lock_text = move || {
            if locked {
                tr().msg_media_script_unlock()
            } else {
                tr().msg_media_script_lock()
            }
        };
        let lock_icon = if locked {
            "rfp/lock.svg"
        } else {
            "rfp/lock-open-variant-outline.svg"
        };
        let has_media = self.repository_media.is_some() && self.pending_media.is_none();
        let view = cx.entity().downgrade();
        popup_toolbar_button("axis-script", Icon::default().path("rfp/file.svg"), 19.0)
            .focus_ring(super::ui::Interface::modern(cx))
            .tooltip(tr().msg_media_script())
            .accessibility_label(tr().msg_media_script_menu())
            .dropdown_menu(move |menu, _, _| {
                let text = tr();
                menu.item(
                    PopupMenuItem::new(text.msg_media_script_open_folder())
                        .icon(Icon::default().path("rfp/folder-open.svg"))
                        .disabled(!has_script)
                        .on_click({
                            let view = view.clone();
                            move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| this.open_script_location(cx));
                            }
                        }),
                )
                .item(
                    PopupMenuItem::new(text.msg_media_script_load())
                        .icon(Icon::default().path("rfp/file-download.svg"))
                        .disabled(!has_media)
                        .on_click({
                            let view = view.clone();
                            move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| this.open_script(cx));
                            }
                        }),
                )
                .item(
                    PopupMenuItem::new(text.msg_media_script_clear())
                        .icon(Icon::default().path("rfp/close.svg"))
                        .disabled(!has_script)
                        .on_click({
                            let view = view.clone();
                            move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| this.clear_script(cx));
                            }
                        }),
                )
                .item(
                    PopupMenuItem::new(text.msg_media_script_reload())
                        .icon(Icon::default().path("rfp/reload.svg"))
                        .disabled(!has_media)
                        .on_click({
                            let view = view.clone();
                            move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| this.reload_script(cx));
                            }
                        }),
                )
                .item(
                    PopupMenuItem::element(move |_, _| {
                        div()
                            .when(locked, |label| label.text_color(rgb(colors::ERROR)))
                            .child(lock_text())
                    })
                    .element_accessibility_label(lock_text())
                    .icon(
                        Icon::default()
                            .path(lock_icon)
                            .when(locked, |icon| icon.text_color(rgb(colors::ERROR))),
                    )
                    .on_click({
                        let view = view.clone();
                        move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.playback_command(PlaybackAction::ToggleAxisScriptLock(id), cx);
                            });
                        }
                    }),
                )
            })
    }

    pub(super) fn drop_script(
        &mut self,
        paths: &gpui::ExternalPaths,
        axis: usize,
        cx: &mut Context<Self>,
    ) {
        let scripts = paths
            .paths()
            .iter()
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "funscript")
            })
            .cloned()
            .collect();
        self.load_scripts(scripts, axis, ScriptLoad::Manual, cx)
            .detach();
    }

    pub(super) fn load_scripts(
        &mut self,
        paths: Vec<PathBuf>,
        selected: usize,
        purpose: ScriptLoad,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        if paths.is_empty() {
            return Task::ready(Ok(()));
        }
        self.script_revision = self.script_revision.wrapping_add(1);
        let revision = self.script_revision;
        let shortcut = purpose == ScriptLoad::Shortcut;
        if !shortcut {
            self.axes[selected].revision = revision;
        }
        let drop_axis = self.axes[selected].id;
        let media_epoch = self.media_epoch;
        let pending_media = self.pending_media.clone();
        let matching = self
            .playback
            .axes()
            .iter()
            .map(|(id, axis)| {
                let aliases = axis
                    .funscript_names
                    .iter()
                    .flatten()
                    .map(|alias| alias.as_deref().map(ClrString::from))
                    .collect();
                (*id, aliases)
            })
            .collect::<Vec<_>>();
        let task = cx
            .background_executor()
            .spawn(async move { manual_scripts::read_batch(paths, &matching, drop_axis) });
        cx.spawn(async move |this, cx| {
            let manual_scripts::Batch {
                mut scripts,
                errors,
            } = task.await;
            if let Some(mut barrier) = pending_media {
                let _ = barrier.changed().await;
            }
            let (completion, error) = this
                .update(cx, |this, cx| {
                    let attempted = scripts.len();
                    scripts.retain(|(id, _)| {
                        this.axes
                            .iter()
                            .any(|axis| axis.id == *id && axis.revision <= revision)
                    });
                    if shortcut && (this.media_epoch != media_epoch || scripts.len() != attempted) {
                        return (None, Some(tr().msg_media_shortcut_script_load_superseded()));
                    }
                    let mut error = errors.first().map(|error| {
                        if errors.len() == 1 {
                            tr().msg_media_script_load_failed(error)
                        } else {
                            tr().msg_media_scripts_load_failed(errors.len(), error)
                        }
                    });
                    if shortcut
                        && (scripts.is_empty()
                            || scripts.iter().any(|(_, script)| {
                                script
                                    .as_ref()
                                    .and_then(|script| script.keyframes.as_ref())
                                    .is_none_or(|frames| frames.is_empty())
                            }))
                    {
                        error.get_or_insert_with(|| tr().msg_media_script_no_keyframes());
                    }
                    if let Some(error) = &error
                        && this.axes.iter().any(|axis| {
                            axis.id == drop_axis
                                && (axis.revision == revision
                                    || (shortcut && axis.revision < revision))
                        })
                    {
                        this.errors.report(error.clone().into());
                    }
                    let completion =
                        (!scripts.is_empty() && (!shortcut || error.is_none())).then(|| {
                            for axis in &mut this.axes {
                                if scripts.iter().any(|(id, _)| axis.id == *id) {
                                    axis.revision = revision;
                                }
                            }
                            let action = if shortcut {
                                PlaybackAction::LoadShortcutScripts(
                                    scripts
                                        .into_iter()
                                        .filter_map(|(axis, script)| {
                                            script.map(|script| (axis, script))
                                        })
                                        .collect(),
                                )
                            } else {
                                PlaybackAction::ChangeScripts(scripts)
                            };
                            this.playback
                                .client()
                                .queue_for_source(action, this.playback_source())
                        });
                    cx.notify();
                    (completion, error)
                })
                .map_err(|error| error.to_string())?;
            if let Some(completion) = completion {
                let result = match completion {
                    Ok(completion) => completion.wait().await,
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    let error = error.to_string();
                    let _ = this.update(cx, |this, cx| {
                        this.errors.report(error.clone().into());
                        cx.notify();
                    });
                    return Err(error);
                }
            } else if error.is_none() {
                return Err(tr().msg_media_script_load_superseded());
            }
            if let Some(error) = error {
                return Err(error);
            }
            if shortcut
                && this
                    .read_with(cx, |this, _| this.media_epoch != media_epoch)
                    .unwrap_or(true)
            {
                return Err(tr().msg_media_shortcut_script_load_superseded());
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_axes_and_names_take_precedence_without_hiding_valid_files()
    -> Result<(), Box<dyn std::error::Error>> {
        let files = tempfile::tempdir()?;
        let [stroke, surge, sway, twist, ..] = AxisId::SR6;
        let plain = files.path().join("clip.funscript");
        let named = files.path().join("clip.sUrGe.funscript");
        let embedded = files.path().join("axes.funscript");
        let invalid = files.path().join("broken.twist.funscript");
        let unavailable = files.path().join("unavailable.vib.funscript");
        let empty = files.path().join("empty.funscript");
        let single = r#"{"actions":[{"at":0,"pos":20},{"at":30000,"pos":20}]}"#;
        for file in [&plain, &named, &unavailable] {
            std::fs::write(file, single)?;
        }
        std::fs::write(&invalid, "{malformed")?;
        std::fs::write(
            &empty,
            r#"{"axes":[{"id":"V0","actions":[{"at":0,"pos":99}]}]}"#,
        )?;
        std::fs::write(
            &embedded,
            r#"{"axes":[{"id":"L1","actions":[{"at":0,"pos":80},{"at":30000,"pos":80}]},{"id":"L2","actions":[{"at":0,"pos":40},{"at":30000,"pos":40}]}]}"#,
        )?;
        let axes = [
            (stroke, vec![Some(ClrString::from("*"))]),
            (surge, vec![Some(ClrString::from("surge"))]),
            (sway, vec![Some(ClrString::from("sway"))]),
            (twist, vec![Some(ClrString::from("twist"))]),
        ];
        let entries = read_batch(
            vec![unavailable, empty, plain, named.clone(), invalid, embedded],
            &axes,
            stroke,
        );
        let selected: Vec<_> = entries
            .scripts
            .iter()
            .map(|(axis, file)| {
                (
                    *axis,
                    file.as_ref()
                        .and_then(|file| file.origin.name.as_ref())
                        .and_then(ClrString::as_str),
                )
            })
            .collect();
        assert_eq!(
            selected,
            [
                (stroke, Some("clip.funscript")),
                (surge, Some("axes.funscript")),
                (sway, Some("axes.funscript")),
            ]
        );
        assert_eq!(entries.errors.len(), 1);
        assert_eq!(read_batch(vec![named], &axes, twist).scripts[0].0, twist);
        Ok(())
    }
}
