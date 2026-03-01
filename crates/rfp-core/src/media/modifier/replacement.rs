//! .NET replacement substitutions around the native regular expression engine.

use std::ops::Range;

use fancy_regex::{Captures, Regex, RegexBuilder};

/// A compiled find pattern and its parsed substitution, built once per
/// configured modifier. A missing program means the configuration can never
/// modify a path: the pattern or a substitution group number is invalid.
#[derive(Debug)]
pub(super) struct Compiled {
    find: String,
    replace: String,
    match_case: bool,
    program: Option<(Regex, Replacement)>,
}

impl Compiled {
    pub(super) fn new(find: &str, replace: &str, match_case: bool) -> Self {
        let program = RegexBuilder::new(find)
            .case_insensitive(!match_case)
            .build()
            .ok()
            .and_then(|regex| {
                let replacement = Replacement::new(&regex, replace)?;
                Some((regex, replacement))
            });
        Self {
            find: find.to_owned(),
            replace: replace.to_owned(),
            match_case,
            program,
        }
    }

    /// Whether this program was compiled from exactly this configuration.
    pub(super) fn is_for(&self, find: &str, replace: &str, match_case: bool) -> bool {
        self.match_case == match_case && self.find == find && self.replace == replace
    }

    /// `None` leaves the path unchanged: no match, an invalid configuration or
    /// a matcher failure such as an exceeded backtracking limit.
    pub(super) fn replace_all(&self, input: &str) -> Option<String> {
        let (regex, replacement) = self.program.as_ref()?;
        let mut matches = regex.captures_iter(input).peekable();
        matches.peek()?;
        let mut output = String::with_capacity(input.len());
        let mut offset = 0;
        for captures in matches {
            let captures = captures.ok()?;
            let whole = captures.get(0)?;
            output.push_str(&input[offset..whole.start()]);
            replacement.append(&self.replace, input, &captures, whole.range(), &mut output);
            offset = whole.end();
        }
        output.push_str(&input[offset..]);
        Some(output)
    }
}

#[derive(Debug)]
enum Part {
    /// Byte range of literal text within the configured substitution.
    Literal(Range<usize>),
    Dollar,
    Group(usize),
    Prefix,
    Suffix,
    WholeInput,
}

#[derive(Debug)]
struct Replacement(Vec<Part>);

impl Replacement {
    fn new(regex: &Regex, source: &str) -> Option<Self> {
        // .NET numbers the unnamed groups first and then the named groups.
        // The matcher exposes both in their lexical order.
        let names: Vec<_> = regex.capture_names().collect();
        let mut slots: Vec<_> = names
            .iter()
            .enumerate()
            .filter_map(|(index, name)| name.is_none().then_some(index))
            .collect();
        slots.extend(
            names
                .iter()
                .enumerate()
                .filter_map(|(index, name)| name.is_some().then_some(index)),
        );
        let named = |name: &str| names.iter().position(|&candidate| candidate == Some(name));
        // Every remaining pattern is a suffix of the source substitution.
        let start = |rest: &str| source.len() - rest.len();
        let mut pattern = source;
        let mut parts = Vec::new();
        while let Some((literal, after)) = pattern.split_once('$') {
            let literal_start = start(pattern);
            parts.push(Part::Literal(literal_start..literal_start + literal.len()));
            let (part, consumed) = match after.as_bytes() {
                [b'$', ..] => (Some(Part::Dollar), 1),
                [b'&', ..] => (Some(Part::Group(0)), 1),
                [b'+', ..] => (slots.last().copied().map(Part::Group), 1),
                [b'`', ..] => (Some(Part::Prefix), 1),
                [b'\'', ..] => (Some(Part::Suffix), 1),
                [b'_', ..] => (Some(Part::WholeInput), 1),
                [b'{', ..] => match after[1..].split_once('}') {
                    Some((number, _))
                        if number.as_bytes().first().is_some_and(u8::is_ascii_digit)
                            && number.bytes().all(|byte| byte.is_ascii_digit()) =>
                    {
                        let number_index = number.parse::<i32>().ok()? as usize;
                        (
                            slots.get(number_index).copied().map(Part::Group),
                            number.len() + 2,
                        )
                    }
                    Some((name, _)) => (named(name).map(Part::Group), name.len() + 2),
                    None => (None, 0),
                },
                [b'0'..=b'9', ..] => {
                    let length = after.bytes().take_while(u8::is_ascii_digit).count();
                    let index = after[..length].parse::<i32>().ok()? as usize;
                    (slots.get(index).copied().map(Part::Group), length)
                }
                _ => (None, 0),
            };
            if let Some(part) = part {
                parts.push(part);
                pattern = &after[consumed..];
            } else {
                parts.push(Part::Dollar);
                pattern = after;
            }
        }
        parts.push(Part::Literal(start(pattern)..source.len()));
        Some(Self(parts))
    }

    fn append(
        &self,
        source: &str,
        input: &str,
        captures: &Captures<'_, str>,
        whole: Range<usize>,
        output: &mut String,
    ) {
        for part in &self.0 {
            match *part {
                Part::Literal(ref range) => output.push_str(&source[range.clone()]),
                Part::Dollar => output.push('$'),
                Part::Group(index) => {
                    if let Some(group) = captures.get(index) {
                        output.push_str(group.as_str());
                    }
                }
                Part::Prefix => output.push_str(&input[..whole.start]),
                Part::Suffix => output.push_str(&input[whole.end..]),
                Part::WholeInput => output.push_str(input),
            }
        }
    }
}
