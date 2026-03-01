//! Dialogs that edit curve and smart limit points.

use super::*;

impl ShortcutEditor {
    pub(super) fn configure_curve_points(
        &self,
        selected: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let axes = self.axis_targets(cx);
        let choices = ChoiceSetting::CurveInterpolation.items(&axes);
        let shortcuts = self.shortcuts.clone();
        let duration = self.number_setting_input(
            (selected, index),
            &NumericActionSetting {
                label: Some(tr().msg_shortcut_duration()),
                description: None,
                default_value: 1.0,
                minimum: 1.0,
                maximum: 60.0,
                interval: 1.0,
                format: None,
            },
            NumberField::CurveDuration,
            window,
            cx,
        );
        window.open_modal(cx, move |dialog, window, cx| {
            let action = &shortcuts.read(cx).settings.buttons[selected].actions[index];
            let setting = action.axis_curve_points().cloned().unwrap_or_default();
            let target_owner = shortcuts.clone();
            let choice_owner = shortcuts.clone();
            let point_owner = shortcuts.clone();
            let target_row = target_axis_row(
                setting.axis.map(|axis| axis.to_string()),
                axes.clone(),
                Some(tr().msg_shortcut_target_axis()),
                None,
                true,
                move |axis, cx| {
                    target_owner.update(cx, |state, cx| {
                        state.settings.buttons[selected].actions[index].edit_curve_points(
                            |setting| setting.axis = axis.and_then(|axis| axis.parse().ok()),
                        );
                        cx.notify();
                    });
                },
            );
            let interpolation = choice_row(
                ChoiceRow {
                    id: "shortcut-curve-interpolation",
                    clear_id: "clear-shortcut-curve-interpolation",
                    label: Some(tr().msg_shortcut_interpolation_type()),
                    placeholder: tr().msg_shortcut_select(),
                    hint: None,
                    clearable: false,
                    compact: true,
                    display: Some(ChoiceSetting::CurveInterpolation),
                },
                Some(choices::interpolation_id(setting.interpolation).to_owned()),
                choices.clone(),
                move |choice, cx| {
                    if let Some(interpolation) = choice.as_deref().and_then(choices::interpolation)
                    {
                        choice_owner.update(cx, |state, cx| {
                            state.settings.buttons[selected].actions[index]
                                .edit_curve_points(|setting| setting.interpolation = interpolation);
                            cx.notify();
                        });
                    }
                },
            );
            let graph = render_curve(
                CurvePlot {
                    points: setting.points,
                    parameters: CurveParameters {
                        duration: setting.duration,
                        interpolation: setting.interpolation,
                        looping: false,
                        sync_on_end: false,
                    },
                    played_time: None,
                },
                format!("shortcut-curve-plot-{selected}-{index}"),
                move |points, cx| {
                    point_owner.update(cx, |state, cx| {
                        state.settings.buttons[selected].actions[index]
                            .edit_curve_points(|setting| setting.points = points);
                        cx.notify();
                    });
                },
                window,
                cx,
            )
            .w(px(300.0))
            .mt(px(8.0));
            dialog
                .centered()
                .w(px(342.0))
                .child(
                    compact::form(true)
                        .child(target_row)
                        .child(interpolation)
                        .child(number_row(
                            &tr().msg_shortcut_duration(),
                            compact::number(
                                &duration,
                                tr().msg_shortcut_duration().into(),
                                window,
                                cx,
                            ),
                            true,
                        ))
                        .child(graph),
                )
                .on_ok(|_, _, _| false)
        });
    }

    pub(super) fn configure_limit_points(
        &self,
        selected: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let axes = self.axis_targets(cx);
        let shortcuts = self.shortcuts.clone();
        window.open_modal(cx, move |dialog, window, cx| {
            let action = &shortcuts.read(cx).settings.buttons[selected].actions[index];
            let setting = action.axis_limit_points().cloned().unwrap_or_default();
            let target_owner = shortcuts.clone();
            let point_owner = shortcuts.clone();
            let target_row = target_axis_row(
                setting.axis.map(|axis| axis.to_string()),
                axes.clone(),
                Some(tr().msg_shortcut_target_axis()),
                None,
                false,
                move |axis, cx| {
                    target_owner.update(cx, |state, cx| {
                        let action = &mut state.settings.buttons[selected].actions[index];
                        let mut setting = action.axis_limit_points().cloned().unwrap_or_default();
                        setting.axis = axis.and_then(|axis| axis.parse().ok());
                        action.value = Some(ActionValue::AxisLimitPoints(setting));
                        cx.notify();
                    });
                },
            );
            let graph = crate::app::motion::shortcut_limit_graph(
                setting.points,
                window,
                cx,
                move |points, cx| {
                    point_owner.update(cx, |state, cx| {
                        let action = &mut state.settings.buttons[selected].actions[index];
                        let axis = action.axis_limit_points().and_then(|setting| setting.axis);
                        action.value = Some(ActionValue::AxisLimitPoints(AxisLimitPoints {
                            axis,
                            points,
                        }));
                        cx.notify();
                    });
                },
            );
            dialog
                .centered()
                .w(px(220.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(target_row)
                        .child(div().mx_auto().child(graph)),
                )
                .on_ok(|_, _, _| false)
        });
    }
}
