//! File selection and loading for the Looping Script provider.

use crate::app::widgets::Reveal;
use crate::app::widgets::field_label;
use std::{io, path::PathBuf, sync::Arc};

use gpui::{
    Context, PathPromptOptions, SharedString, Task, WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    tooltip::Tooltip,
};
use rfp_adapters::{playback::PlaybackAction, script_directory::FunscriptFileError};
use rfp_core::{
    axis::AxisId,
    math::Interpolation,
    playback::providers::{LoopingScript, ProviderEdit},
};

use crate::app::{
    Player, manual_scripts,
    motion::{
        interpolation::{MODES, display_name},
        selection::{Choice, Selection, selection_row_with},
    },
    theme::Palette,
};

use super::details::dispatch;
use crate::i18n::tr;

pub(super) fn panel<T: 'static>(
    owner: &WeakEntity<Player>,
    axis: AxisId,
    mode: Interpolation,
    window: &mut Window,
    cx: &mut Context<T>,
) -> gpui::Div {
    let Some(player) = owner.upgrade() else {
        return div();
    };
    let Some(model) = player.read(cx).axes.iter().find(|model| model.id == axis) else {
        return div();
    };
    let path = model.looping_file.clone();
    let name = model
        .looping_script
        .as_ref()
        .and_then(|script| script.origin.name.as_ref())
        .map(|name| name.to_utf8_lossy().into_owned())
        .unwrap_or_default();
    let input = window.use_keyed_state(
        SharedString::from(format!("looping-motion-file-{axis}")),
        cx,
        |window, cx| InputState::new(window, cx).default_value(name.clone()),
    );
    if input.read(cx).value().as_str() != name {
        input.update(cx, |input, cx| input.set_value(name.clone(), window, cx));
    }
    let picker_owner = owner.clone();
    let palette = Palette::get(cx);
    let material = crate::app::ui::Interface::modern(cx);
    let text = tr();
    let script_row = if material {
        // A list row: the file name as supporting text, a standard icon
        // button to load another.
        let scheme = crate::app::ui::style::Style::get(cx).scheme;
        div()
            .id("looping-script-name")
            .flex()
            .items_center()
            .gap(px(16.0))
            .h(px(56.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(text.msg_motion_looping_script())
                    .child(
                        div()
                            .truncate()
                            .text_color(scheme.on_surface_variant.hsla())
                            .child(if name.is_empty() {
                                text.msg_common_none()
                            } else {
                                name
                            }),
                    ),
            )
            .when_some(path.as_ref(), |row, path| {
                let path = path.to_string_lossy().into_owned();
                row.tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
            })
            .child(
                Button::new("load-looping-motion-script")
                    .ghost()
                    .size(px(40.0))
                    .rounded_full()
                    .icon(
                        Icon::default()
                            .path("rfp/folder-open.svg")
                            .size(px(20.0))
                            .text_color(scheme.on_surface_variant.hsla()),
                    )
                    .tooltip(text.msg_motion_looping_load())
                    .accessibility_label(text.msg_motion_looping_load_accessible())
                    .on_click(move |_, _, cx| {
                        let _ = picker_owner
                            .update(cx, |player, cx| player.pick_looping_motion_file(axis, cx));
                    }),
            )
            .reveal_focus("reveal-looping-script", cx)
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(28.0))
            .child(field_label(text.msg_motion_looping_script_label(), cx))
            .child(
                div()
                    .id("looping-script-name")
                    .flex_1()
                    .min_w_0()
                    .border_b_1()
                    .border_color(palette.mid.opacity(0.6))
                    .child(
                        Input::new(&input)
                            .small()
                            .px_0()
                            .appearance(false)
                            .readonly(true),
                    )
                    .when_some(path.as_ref(), |row, path| {
                        let path = path.to_string_lossy().into_owned();
                        row.tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
                    }),
            )
            .child(
                Button::new("load-looping-motion-script")
                    .ghost()
                    .p_0()
                    .size(px(24.0))
                    .rounded_full()
                    .bg(palette.mid.opacity(0.20))
                    .icon(Icon::default().path("rfp/file-download.svg").size(px(15.0)))
                    .tooltip(text.msg_motion_looping_load())
                    .accessibility_label(text.msg_motion_looping_load_accessible())
                    .on_click(move |_, _, cx| {
                        let _ = picker_owner
                            .update(cx, |player, cx| player.pick_looping_motion_file(axis, cx));
                    }),
            )
            .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .child(script_row)
        .child(selection_row_with(
            axis,
            owner,
            Selection {
                id: "looping-motion-interpolation",
                label: text.msg_motion_interpolation_label().into(),
                value: display_name(mode, material).into(),
                choices: MODES
                    .into_iter()
                    .map(|interpolation| Choice {
                        name: display_name(interpolation, material).into(),
                        action: ProviderEdit::ScriptInterpolation(interpolation),
                        checked: mode == interpolation,
                        disabled: false,
                    })
                    .collect(),
                clear: None,
            },
            dispatch,
            cx,
        ))
}

impl Player {
    pub(in crate::app) fn restore_looping_motion_files(&mut self, cx: &mut Context<Self>) {
        let saved = self
            .axes
            .iter()
            .filter_map(|axis| Some((axis.id, axis.looping_file.clone()?)))
            .collect::<Vec<_>>();
        for (axis, path) in saved {
            self.read_looping_motion_file(axis, path, true, cx).detach();
        }
    }

    fn pick_looping_motion_file(&mut self, axis: AxisId, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr().msg_motion_looping_load().into()),
        });
        cx.spawn(async move |this, cx| {
            let choice = choice.await;
            let _ = this.update(cx, |this, cx| match choice {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.read_looping_motion_file(axis, Arc::new(path), false, cx)
                            .detach();
                    }
                }
                Ok(Ok(None)) => {}
                error => {
                    this.errors.report(
                        tr().msg_motion_looping_picker_failed(format!("{error:?}"))
                            .into(),
                    );
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn read_looping_motion_file(
        &mut self,
        axis: AxisId,
        path: Arc<PathBuf>,
        accept_empty_source: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(model) = self.axes.iter_mut().find(|model| model.id == axis) else {
            return Task::ready(Ok(()));
        };
        model.looping_revision = model.looping_revision.wrapping_add(1);
        let revision = model.looping_revision;
        let axes: Vec<_> = self.axes.iter().map(|model| model.id).collect();
        let file = path.clone();
        let background = cx.background_executor().spawn(async move {
            // Resolve a shortcut's relative path while loading so the saved
            // source can be restored independently of the next launch's cwd.
            let file = if file.is_absolute() {
                file
            } else {
                Arc::new(std::path::absolute(file.as_ref()).map_err(|error| error.to_string())?)
            };
            let resource = match manual_scripts::read(&file, &axes) {
                Ok(script) => LoopingScript::preferred_resource(script),
                Err(error) if accept_empty_source && empty_reader_result(&error) => None,
                Err(error) => return Err(error.to_string()),
            };
            let Some(resource) = resource else {
                // The original assigns a source even when the reader returns
                // no script. Its next update holds the previous output value.
                return if accept_empty_source {
                    Ok((file, None))
                } else {
                    Err(tr().msg_motion_looping_no_axes())
                };
            };
            if resource
                .keyframes
                .as_ref()
                .is_none_or(|frames| frames.is_empty())
            {
                return Err(tr().msg_motion_looping_no_keyframes());
            }
            Ok((file, Some(resource)))
        });
        cx.spawn(async move |this, cx| {
            let result = background.await;
            this.update(cx, |this, cx| {
                if !this
                    .axes
                    .iter()
                    .any(|model| model.id == axis && model.looping_revision == revision)
                {
                    return Ok(());
                }
                match result {
                    Ok((path, script)) => {
                        this.playback_command(
                            PlaybackAction::LoadLoopingMotionScript { axis, path, script },
                            cx,
                        );
                        Ok(())
                    }
                    Err(error) => {
                        let message =
                            tr().msg_motion_looping_load_failed(path.display().to_string(), &error);
                        this.errors.report(message.clone().into());
                        cx.notify();
                        Err(message)
                    }
                }
            })
            .map_err(|error| error.to_string())?
        })
    }
}

fn empty_reader_result(error: &FunscriptFileError) -> bool {
    match error {
        FunscriptFileError::Io(error) => matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        ),
        FunscriptFileError::NotRegularFile | FunscriptFileError::Decode(_) => true,
    }
}
