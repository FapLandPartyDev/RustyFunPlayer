//! Which scripts a page offers together, and the names RustyFunPlayer gives
//! them. A video's axes are separate files named like `Video.twist.funscript`
//! beside `Video.funscript`, or one file whose `axes` hold the other axes.

use rfp_core::device;
use serde_json::{Map, Value};

const EXTENSION: &str = ".funscript";

/// A script a page links: its address and the name shown for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Candidate {
    pub url: String,
    pub label: String,
}

impl Candidate {
    /// A candidate named after the last segment of its address.
    pub fn from_url(url: &str) -> Self {
        let label = url::Url::parse(url)
            .ok()
            .and_then(|url| {
                let segment = url.path_segments()?.next_back()?.to_owned();
                Some(
                    percent_encoding::percent_decode_str(&segment)
                        .decode_utf8_lossy()
                        .into_owned(),
                )
            })
            .unwrap_or_default();
        Self {
            url: url.to_owned(),
            label: strip_extension(&label).to_owned(),
        }
    }
}

/// `name` without a trailing `.funscript`, in any case.
pub(super) fn strip_extension(name: &str) -> &str {
    let name = name.trim();
    let cut = name.len().saturating_sub(EXTENSION.len());
    match name.get(cut..) {
        Some(tail) if tail.eq_ignore_ascii_case(EXTENSION) => name[..cut].trim_end(),
        _ => name,
    }
}

/// The axis names of every device preset, such as `twist` and `R0`, in
/// lowercase. The stroke axis also matches unnamed scripts, which `*` marks.
pub(super) fn axis_suffixes() -> Vec<String> {
    let mut suffixes: Vec<String> = device::presets()
        .into_iter()
        .flat_map(|device| device.axes.into_iter().flatten().flatten())
        .flat_map(|axis| axis.funscript_names.into_iter().flatten().flatten())
        .filter(|name| !name.is_empty() && name != "*")
        .map(|name| name.to_ascii_lowercase())
        .collect();
    suffixes.sort();
    suffixes.dedup();
    suffixes
}

/// Splits `Video.twist` into `Video` and `twist` when the part after the last
/// dot names an axis.
pub(super) fn split_label<'a>(label: &'a str, suffixes: &[String]) -> (&'a str, Option<&'a str>) {
    let label = strip_extension(label);
    match label.rsplit_once('.') {
        Some((base, suffix))
            if !base.trim().is_empty() && suffixes.contains(&suffix.to_ascii_lowercase()) =>
        {
            (base.trim_end(), Some(suffix))
        }
        _ => (label, None),
    }
}

/// The candidates that share `chosen`'s video: its main script and its axes,
/// each once, in the order the page lists them.
pub(super) fn siblings(
    chosen: &Candidate,
    candidates: &[Candidate],
    suffixes: &[String],
) -> (String, Vec<(Option<String>, Candidate)>) {
    let (base, _) = split_label(&chosen.label, suffixes);
    let mut group: Vec<(Option<String>, Candidate)> = Vec::new();
    for candidate in std::iter::once(chosen).chain(candidates) {
        let (other, suffix) = split_label(&candidate.label, suffixes);
        if !other.eq_ignore_ascii_case(base) {
            continue;
        }
        let suffix = suffix.map(str::to_ascii_lowercase);
        if group.iter().any(|(taken, _)| *taken == suffix) {
            continue;
        }
        group.push((suffix, candidate.clone()));
    }
    (base.to_owned(), group)
}

/// The name RustyFunPlayer matches to an axis: `Video.funscript` for the
/// main script, `Video.twist.funscript` for an axis.
pub(super) fn script_name(base: &str, suffix: Option<&str>) -> String {
    match suffix {
        Some(suffix) => format!("{base}.{suffix}{EXTENSION}"),
        None => format!("{base}{EXTENSION}"),
    }
}

/// The scripts in one funscript: the file itself, and each entry of its
/// `axes` under that axis's ID.
pub(super) fn split_axes(
    base: &str,
    suffix: Option<&str>,
    mut script: Map<String, Value>,
) -> Vec<(String, Map<String, Value>)> {
    let axes = match script.remove("axes") {
        Some(Value::Array(axes)) => axes,
        Some(other) => {
            script.insert("axes".into(), other);
            Vec::new()
        }
        None => Vec::new(),
    };
    let mut scripts = Vec::new();
    let has_actions = script
        .get("actions")
        .and_then(Value::as_array)
        .is_some_and(|actions| !actions.is_empty());
    if has_actions {
        scripts.push((script_name(base, suffix), script));
    }
    for axis in axes {
        let Value::Object(mut axis) = axis else {
            continue;
        };
        let Some(Value::String(id)) = axis.remove("id") else {
            continue;
        };
        let id = id.trim();
        if id.is_empty() || id.contains(['/', '\\']) || !axis.contains_key("actions") {
            continue;
        }
        scripts.push((script_name(base, Some(id)), axis));
    }
    scripts
}

/// The links in `html` that name a funscript by their text or address,
/// resolved against `page`.
pub(super) fn anchors(html: &str, page: Option<&url::Url>) -> Vec<Candidate> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(start) = find_ignore_case(rest, "<a") {
        rest = &rest[start + 2..];
        if !rest.starts_with(|character: char| character.is_whitespace() || character == '>') {
            continue;
        }
        let Some(head_end) = rest.find('>') else {
            break;
        };
        let head = &rest[..head_end];
        rest = &rest[head_end + 1..];
        let Some(close) = find_ignore_case(rest, "</a>") else {
            break;
        };
        let text = decode_entities(&strip_tags(&rest[..close]));
        rest = &rest[close + 4..];
        let Some(href) = attribute(head, "href") else {
            continue;
        };
        let href = decode_entities(href);
        let url = match page {
            Some(page) => page.join(&href).map(String::from).ok(),
            None => url::Url::parse(&href).ok().map(String::from),
        };
        let Some(url) = url else {
            continue;
        };
        let text = text.trim();
        let named = strip_extension(text).len() < text.len();
        let linked = url::Url::parse(&url)
            .is_ok_and(|url| strip_extension(url.path()).len() < url.path().len());
        if !named && !linked {
            continue;
        }
        let candidate = if named {
            Candidate {
                url,
                label: strip_extension(text).to_owned(),
            }
        } else {
            Candidate::from_url(&url)
        };
        if !found
            .iter()
            .any(|known: &Candidate| known.url == candidate.url)
        {
            found.push(candidate);
        }
    }
    found
}

fn find_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    haystack
        .as_bytes()
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

/// The value of `name` in a tag's attributes, quoted or not.
fn attribute<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = head;
    while let Some(at) = find_ignore_case(rest, name) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        if before.is_some_and(|character| !character.is_whitespace()) {
            continue;
        }
        let Some(value) = after.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        return Some(match value.chars().next()? {
            quote @ ('"' | '\'') => {
                let value = &value[1..];
                &value[..value.find(quote)?]
            }
            _ => {
                &value[..value
                    .find(|character: char| character.is_whitespace())
                    .unwrap_or(value.len())]
            }
        });
    }
    None
}

fn strip_tags(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut inside = false;
    for character in html.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => text.push(character),
            _ => {}
        }
    }
    text
}

fn decode_entities(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}
