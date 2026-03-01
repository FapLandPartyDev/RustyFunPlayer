use std::error::Error;

use rfp_core::{
    axis::AxisId,
    device::{self, AxisDefinition, CloneError, DeviceDefinition, SelectionError},
    playback::AxisSettings,
    tcode::TCode,
};
use serde::Deserialize;
use serde_json::{Value, json};

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Definition {
    name: Option<String>,
    is_default: bool,
    output_precision: i32,
    axes: Option<Vec<Option<Axis>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Axis {
    name: Option<String>,
    friendly_name: Option<String>,
    funscript_names: Option<Vec<Option<String>>>,
    default_value: String,
    enabled: bool,
}

fn definition(value: &Value) -> Result<DeviceDefinition> {
    let input: Definition = serde_json::from_value(value.clone())?;
    let axes = input
        .axes
        .map(|axes| {
            axes.into_iter()
                .map(|axis| {
                    axis.map(|axis| {
                        Ok(AxisDefinition {
                            name: axis.name,
                            friendly_name: axis.friendly_name,
                            funscript_names: axis.funscript_names,
                            default_value: f64::from_bits(u64::from_str_radix(
                                &axis.default_value,
                                16,
                            )?),
                            enabled: axis.enabled,
                        })
                    })
                    .transpose()
                })
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    Ok(DeviceDefinition {
        name: input.name,
        is_default: input.is_default,
        output_precision: input.output_precision,
        axes,
    })
}

fn snapshot(device: &DeviceDefinition) -> Value {
    let axes = device.axes.as_ref().map(|axes| {
        axes.iter()
            .map(|axis| {
                axis.as_ref().map(|axis| json!({
        "Name":axis.name, "FriendlyName":axis.friendly_name, "FunscriptNames":axis.funscript_names,
        "DefaultValue":format!("{:016x}",axis.default_value.to_bits()), "Enabled":axis.enabled,
    }))
            })
            .collect::<Vec<_>>()
    });
    json!({"Name":device.name,"IsDefault":device.is_default,"OutputPrecision":device.output_precision,"Axes":axes})
}

fn fixture() -> Result<Value> {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-devices.json"
    ))?;
    assert_eq!(
        fixture["Upstream"],
        "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94"
    );
    assert_eq!(fixture["Runtime"], "9.0.0");
    Ok(fixture["Devices"].clone())
}

#[test]
fn device_definitions_and_custom_clones_match_original_models() -> Result {
    let fixture = fixture()?;
    assert_eq!(snapshot(&DeviceDefinition::default()), fixture["Defaults"]);
    assert_eq!(
        snapshot(&DeviceDefinition {
            axes: Some(vec![Some(AxisDefinition::default())]),
            ..DeviceDefinition::default()
        }),
        fixture["AxisDefaults"]
    );
    let presets = device::presets();
    assert_eq!(
        presets.each_ref().map(snapshot).as_slice(),
        fixture["Presets"].as_array().ok_or("missing presets")?
    );
    for (index, original) in presets.iter().enumerate() {
        let expected = &fixture["Clones"][index];
        let mut cloned = original.clone_as(Some("native custom".to_owned()))?;
        assert_eq!(snapshot(&cloned), expected["Before"]);
        let source_axes = original.axes.as_ref().ok_or("missing original axes")?;
        let axes = cloned.axes.as_mut().ok_or("missing clone axes")?;
        assert_ne!(axes.as_ptr(), source_axes.as_ptr());
        let axis = axes[0].as_mut().ok_or("missing first clone axis")?;
        let aliases = axis.funscript_names.as_mut().ok_or("missing aliases")?;
        assert_ne!(
            aliases.as_ptr(),
            source_axes[0]
                .as_ref()
                .ok_or("missing source axis")?
                .funscript_names
                .as_ref()
                .ok_or("missing source aliases")?
                .as_ptr()
        );
        aliases.push(Some("custom-alias".to_owned()));
        axis.friendly_name = Some("Changed".to_owned());
        axis.default_value = -0.25;
        axis.enabled = false;
        axes.pop();
        assert_eq!(snapshot(&cloned), expected["After"]);
        assert_eq!(snapshot(original), expected["Original"]);
    }
    for case in fixture["CloneErrors"]
        .as_array()
        .ok_or("missing clone error cases")?
    {
        let original = definition(&case["Input"])?;
        match original.clone_as(None) {
            Ok(result) => {
                assert!(case["Error"].is_null());
                assert_eq!(snapshot(&result), case["Result"]);
            }
            Err(error) => assert_eq!(
                case["Error"],
                match error {
                    CloneError::NullAxis => "NullReferenceException",
                    CloneError::NullAxes | CloneError::NullAliases => "ArgumentNullException",
                }
            ),
        }
    }
    Ok(())
}

#[test]
fn original_axis_name_grammar_includes_one_terminal_lf() -> Result {
    let fixture = fixture()?;
    let cases = fixture["Names"].as_array().ok_or("missing name cases")?;
    assert_eq!(cases.len(), 1838);
    let encoder = TCode::new(4)?;
    for case in cases {
        let Some(name) = case["Input"]["Axes"][0]["Name"].as_str() else {
            assert_eq!(case["Error"], "ArgumentNullException");
            continue;
        };
        assert!(case["Error"].is_null());
        let axes = case["Axes"].as_array().ok_or("missing activated axes")?;
        match name.parse::<AxisId>() {
            Ok(axis) => {
                assert_eq!(axes.len(), 1, "{name:?}");
                assert_eq!(axis.to_string(), axes[0]["Name"]);
                assert_eq!(axis.as_bytes(), name.as_bytes());
                let json = serde_json::to_string(&axis)?;
                assert_eq!(serde_json::from_str::<AxisId>(&json)?, axis);
                let mut wire = String::new();
                encoder.write_axis(&mut wire, axis, 0.5, None)?;
                assert_eq!(wire, axes[0]["Wire"]);
            }
            Err(_) => assert!(axes.is_empty(), "{name:?}"),
        }
    }
    Ok(())
}

#[test]
fn selected_definitions_match_original_order_filtering_and_null_failures() -> Result {
    let fixture = fixture()?;
    let names = fixture["Names"].as_array().ok_or("missing name cases")?;
    let configurations = fixture["Configurations"]
        .as_array()
        .ok_or("missing configuration cases")?;
    let mut tested = 0;
    for case in names.iter().chain(configurations) {
        let input = definition(&case["Input"])?;
        if input.output_precision < 0 {
            // Original output-format construction fails before axis selection.
            continue;
        }
        match input.active_axes() {
            Err(error) => assert_eq!(
                case["Error"],
                match error {
                    SelectionError::NullAxes | SelectionError::NullName => "ArgumentNullException",
                    SelectionError::NullAxis => "NullReferenceException",
                },
                "input: {:?}",
                input
            ),
            Ok(axes) => {
                assert!(case["Error"].is_null(), "input: {input:?}");
                let expected = case["Axes"].as_array().ok_or("missing selected axes")?;
                assert_eq!(axes.len(), expected.len());
                for ((id, definition), expected) in axes.into_iter().zip(expected) {
                    assert_eq!(id.to_string(), expected["Name"]);
                    assert_eq!(
                        definition.friendly_name,
                        expected["FriendlyName"].as_str().map(str::to_owned)
                    );
                    assert_eq!(
                        format!("{:016x}", definition.default_value.to_bits()),
                        expected["DefaultValue"]
                    );
                    assert_eq!(
                        serde_json::to_value(&definition.funscript_names)?,
                        expected["FunscriptNames"]
                    );
                    // The selection API must return the actual definition,
                    // preserving its collection identity for its caller.
                    assert!(
                        input
                            .axes
                            .as_ref()
                            .ok_or("missing axes")?
                            .iter()
                            .flatten()
                            .any(|axis| std::ptr::eq(axis, definition))
                    );
                }
            }
        }
        tested += 1;
    }
    assert_eq!(tested, names.len() + configurations.len() - 1);
    Ok(())
}

#[test]
fn admitted_names_keep_original_axis_settings_defaults() -> Result {
    let fixture = fixture()?;
    let bits = |value: f64| format!("{:016x}", value.to_bits());
    let mut tested = 0;
    for row in fixture["Names"]
        .as_array()
        .ok_or("missing names")?
        .iter()
        .chain(
            fixture["Configurations"]
                .as_array()
                .ok_or("missing configurations")?,
        )
    {
        let Some(axes) = row["Axes"].as_array() else {
            continue;
        };
        let has_stroke = axes.iter().any(|axis| axis["Name"] == "L0");
        for axis in axes {
            let name = axis["Name"].as_str().ok_or("missing axis name")?;
            let default = f64::from_bits(u64::from_str_radix(
                axis["DefaultValue"].as_str().ok_or("missing default")?,
                16,
            )?);
            let settings = AxisSettings::new(name.parse()?, default, has_stroke);
            let snapshot = json!({
                "SmartLimitTarget":bits(settings.smart_limit_target),
                "AutoHomeTarget":bits(settings.auto_home_target),
                "AutoHomeDelay":bits(settings.auto_home_delay),
                "AutoHomeDuration":bits(settings.auto_home_duration),
                "UpdateWithoutScript":settings.update_motion_provider_without_script,
                "UpdateWithAxis":settings.update_motion_provider_with_axis.map(|axis| axis.to_string()),
                "SelectedProvider":settings.selected_motion_provider,
            });
            assert_eq!(
                snapshot, axis["Settings"],
                "{name:?}, has plain L0: {has_stroke}"
            );
            tested += 1;
        }
    }
    assert_eq!(tested, 546);
    Ok(())
}
