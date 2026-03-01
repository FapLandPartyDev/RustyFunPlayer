use super::*;

#[test]
fn handy_legacy_range_is_retained_until_an_axis_is_selected() -> Result<(), serde_json::Error> {
    assert!(serde_json::from_str::<HandySettings>(r#"{"range":null}"#).is_err());

    let mut settings: HandySettings =
        serde_json::from_str(r#"{"range":{"enabled":false,"minimum":0.25,"maximum":0.75}}"#)?;
    let [selected, _, _, sibling, _, _] = AxisId::SR6;

    assert!(settings.apply_legacy_range().is_none());
    assert!(settings.legacy_range.is_some());
    settings.axis = Some(selected);
    assert!(settings.apply_legacy_range().is_some());

    assert_eq!(range_values(settings.range(selected)), (25.0, 75.0));
    assert!(!settings.range(selected).enabled);
    assert_eq!(range_values(settings.range(sibling)), (0.0, 100.0));
    assert!(settings.range(sibling).enabled);
    assert!(settings.apply_legacy_range().is_none());
    let saved = serde_json::to_value(&settings)?;
    assert!(saved.get("range").is_none());
    assert_eq!(saved["axes"]["L0"]["minimum"], 0.25);
    Ok(())
}

#[test]
fn handy_toggle_before_source_selection_retains_legacy_bounds_after_restart()
-> Result<(), serde_json::Error> {
    let mut settings: HandySettings =
        serde_json::from_str(r#"{"range":{"minimum":0.25,"maximum":0.75}}"#)?;
    let [selected, _, _, sibling, _, _] = AxisId::SR6;
    settings.toggle_axis(selected);
    settings.toggle_axis(sibling);

    let saved = serde_json::to_value(settings)?;
    assert_eq!(saved["axes"]["L0"], serde_json::json!({"enabled": false}));
    assert_eq!(saved["range"]["minimum"], 0.25);

    let mut restored: HandySettings = serde_json::from_value(saved)?;
    restored.axis = Some(selected);
    assert!(restored.apply_legacy_range().is_some());
    let migrated = restored.range(selected);
    assert_eq!((migrated.minimum, migrated.maximum), (0.25, 0.75));
    assert!(!migrated.enabled);
    let sibling = restored.range(sibling);
    assert_eq!((sibling.minimum, sibling.maximum), (0.0, 1.0));
    assert!(!sibling.enabled);
    Ok(())
}

#[test]
fn handy_explicit_bounds_before_selection_override_legacy_bounds_after_restart()
-> Result<(), serde_json::Error> {
    let mut settings: HandySettings =
        serde_json::from_str(r#"{"range":{"minimum":0.25,"maximum":0.75}}"#)?;
    let selected = AxisId::STROKE;
    assert!(settings.change_bounds(
        selected,
        OutputAxis {
            minimum: 0.125,
            maximum: 0.875,
            ..OutputAxis::default()
        }
    ));
    assert!(settings.change_bounds(selected, OutputAxis::default()));
    settings.toggle_axis(selected);

    let saved = serde_json::to_value(settings)?;
    assert_eq!(
        saved["axes"]["L0"],
        serde_json::json!({"enabled": false, "minimum": 0.0, "maximum": 1.0})
    );

    let mut restored: HandySettings = serde_json::from_value(saved)?;
    restored.axis = Some(selected);
    assert!(restored.apply_legacy_range().is_some());
    let migrated = restored.range(selected);
    assert_eq!((migrated.minimum, migrated.maximum), (0.0, 1.0));
    assert!(!migrated.enabled);
    Ok(())
}

#[test]
fn handy_no_op_edit_before_source_selection_retains_legacy_bounds() -> Result<(), serde_json::Error>
{
    let mut settings: HandySettings =
        serde_json::from_str(r#"{"range":{"minimum":0.25,"maximum":0.75}}"#)?;
    let selected = AxisId::STROKE;
    assert!(!settings.change_bounds(selected, OutputAxis::default()));
    settings.axis = Some(selected);
    assert!(settings.apply_legacy_range().is_some());
    let migrated = settings.range(selected);
    assert_eq!((migrated.minimum, migrated.maximum), (0.25, 0.75));
    Ok(())
}
