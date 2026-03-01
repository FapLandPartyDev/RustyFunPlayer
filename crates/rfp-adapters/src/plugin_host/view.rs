use std::collections::BTreeMap;

use serde::Deserialize;

pub type ViewBindings = BTreeMap<String, Option<ViewBinding>>;

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum ViewBinding {
    Text(String),
    Range(ViewRange),
    Selection(ViewSelection),
}

impl ViewBinding {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewRange {
    pub minimum: f32,
    pub maximum: f32,
    pub value: f32,
    pub step: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewSelection {
    pub index: i32,
    pub items: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginViewMarkup {
    pub status: Option<String>,
    pub default_foreground: Option<String>,
    pub status_foregrounds: BTreeMap<String, String>,
    pub toolbar: Vec<ViewElement>,
    pub content: Vec<ViewElement>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewKind {
    Stack,
    Text,
    Button,
    Checkbox,
    Icon,
    Slider,
    Select,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewElement {
    pub kind: ViewKind,
    pub children: Vec<Self>,
    pub orientation: Option<String>,
    pub alignment: Option<String>,
    pub text: Option<String>,
    pub binding: Option<String>,
    pub visibility_binding: Option<String>,
    pub font_size: Option<f64>,
    pub bold: bool,
    #[serde(default)]
    pub three_state: bool,
    pub action: Option<String>,
    pub tool_tip: Option<String>,
    pub padding: Option<f64>,
    pub icon: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub margin: Option<[f64; 4]>,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(untagged)]
pub enum ViewValue {
    Index(usize),
    Position(f32),
}
