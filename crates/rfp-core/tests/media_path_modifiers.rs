use rfp_core::{media::modifier::MediaPathModifier, text::ClrString};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    name: String,
    path: String,
    rules: Vec<MediaPathModifier>,
    expected: String,
}

#[test]
fn matches_dotnet_for_ordered_path_rules() -> Result<(), serde_json::Error> {
    let cases: Vec<Case> = serde_json::from_str(include_str!(
        "../../../parity/fixtures/media-path-modifiers.json"
    ))?;
    assert_eq!(cases.len(), 19);
    for case in cases {
        let result = case
            .rules
            .iter()
            .fold(ClrString::from(case.path), |path, rule| rule.apply(path));
        assert_eq!(result, ClrString::from(case.expected), "{}", case.name);
    }
    Ok(())
}
