//! .NET 9 FileSystemName Win32 patterns used by local script libraries (MIT).
//! This matches UTF-16 units, including the original escape and suffix shortcuts.

use crate::text::ordinal;

#[derive(Clone, Debug)]
pub struct FilePattern {
    expression: Vec<u16>,
}

impl FilePattern {
    pub fn win32(pattern: &[u16]) -> Self {
        if pattern.is_empty() || pattern == [42] || pattern == [42, 46, 42] {
            return Self {
                expression: vec![42],
            };
        }
        let mut expression = Vec::with_capacity(pattern.len());
        for (index, &unit) in pattern.iter().enumerate() {
            match unit {
                46 if index > 0 && index + 1 == pattern.len() && pattern[index - 1] == 42 => {
                    if let Some(last) = expression.last_mut() {
                        *last = 60;
                    }
                }
                46 if pattern.get(index + 1).is_some_and(|u| matches!(u, 42 | 63)) => {
                    expression.push(34)
                }
                63 => expression.push(62),
                _ => expression.push(unit),
            }
        }
        Self { expression }
    }

    pub fn expression(&self) -> &[u16] {
        &self.expression
    }

    pub fn matches(&self, name: &[u16], ignore_case: bool) -> bool {
        let expression = &self.expression;
        if expression.is_empty() || name.is_empty() {
            return false;
        }
        if expression[0] == 42 {
            if expression.len() == 1 {
                return true;
            }
            let tail = &expression[1..];
            if !tail.iter().any(|u| matches!(u, 34 | 60 | 62 | 42 | 63)) {
                let Some(start) = name.len().checked_sub(tail.len()) else {
                    return false;
                };
                return if ignore_case {
                    ordinal::equals_utf16(name[start..].iter().copied(), tail.iter().copied())
                } else {
                    name[start..] == *tail
                };
            }
        }
        let end = expression.len() * 2;
        let last_dot = name.iter().rposition(|&u| u == 46);
        let mut previous = vec![0];
        let mut current = Vec::new();
        for offset in 0..=name.len() {
            let unit = name.get(offset).copied();
            if unit.is_none() && previous.last() == Some(&end) {
                return true;
            }
            current.clear();
            let mut prior_index = 0;
            while let Some(&prior) = previous.get(prior_index) {
                prior_index += 1;
                let mut index = prior.div_ceil(2);
                while let Some(&pattern) = expression.get(index) {
                    let state = index * 2;
                    match pattern {
                        42 => {
                            current.extend([state, state + 1]);
                        }
                        60 => {
                            if unit != Some(46) || last_dot != Some(offset) {
                                current.push(state);
                            }
                            current.push(state + 1);
                        }
                        62 if unit.is_none() || unit == Some(46) => {}
                        62 => {
                            current.push(state + 2);
                            break;
                        }
                        34 if unit.is_none() => {}
                        34 => {
                            if unit == Some(46) {
                                current.push(state + 2);
                            }
                            break;
                        }
                        mut literal => {
                            if literal == 92 {
                                index += 1;
                                let Some(&escaped) = expression.get(index) else {
                                    current.push(end);
                                    break;
                                };
                                literal = escaped;
                            }
                            if let Some(unit) = unit
                                && (literal == 63
                                    || if ignore_case {
                                        upper(literal) == upper(unit)
                                    } else {
                                        literal == unit
                                    })
                            {
                                current.push(index * 2 + 2);
                            }
                            break;
                        }
                    }
                    index += 1;
                    if index == expression.len() {
                        current.push(end);
                    }
                }
                // States are emitted in nondecreasing order. Skip earlier
                // source states already covered by this epsilon walk, avoiding
                // redundant walks and a separate sort of the destination list.
                if let Some(&last) = current.last() {
                    while previous.get(prior_index).is_some_and(|&state| state < last) {
                        prior_index += 1;
                    }
                }
            }
            if current.is_empty() {
                return false;
            }
            std::mem::swap(&mut current, &mut previous);
        }
        previous.last() == Some(&end)
    }
}

fn upper(unit: u16) -> u16 {
    // Char.ToUpperInvariant maps long s to ASCII S. OrdinalIgnoreCase
    // deliberately excludes that mapping; the leading-star shortcut above
    // must continue to use ordinal string comparison instead.
    if unit == 0x017f {
        return 83;
    }
    ordinal::uppercase([unit].into_iter())
        .next()
        .unwrap_or(unit)
}
