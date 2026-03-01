//! URI UNC hostname validation from dotnet/runtime v9.0.0 (MIT).

use unicode_general_category::{GeneralCategory, get_general_category};

/// Authority parsing applies this limit after validation; the helper itself
/// deliberately accepts longer names.
pub const MAX_INTERNET_NAME_LENGTH: usize = 256;

pub fn valid_end(input: &[u16], not_implicit_file: bool) -> Option<usize> {
    if input.is_empty() {
        return None;
    }
    let mut valid_short_name = false;
    let mut index = 0;
    let mut end = input.len();
    while index < end {
        let unit = input[index];
        if delimiter(unit, not_implicit_file) {
            end = index;
            break;
        }
        if unit == 46 {
            index += 1;
            break;
        }
        if letter(unit) || matches!(unit, 45 | 95) {
            valid_short_name = true;
        } else if !matches!(unit, 48..=57) {
            return None;
        }
        index += 1;
    }
    if !valid_short_name {
        return None;
    }
    // Keep the original state across the first dot: the second segment can
    // begin with '-' or '_', while later segments cannot. Resetting here would
    // impose the comment's intended grammar instead of the actual behavior.
    while index < end {
        let unit = input[index];
        if delimiter(unit, not_implicit_file) {
            end = index;
            break;
        }
        match unit {
            46 => {
                if !valid_short_name || (index > 0 && input[index - 1] == 46) {
                    return None;
                }
                valid_short_name = false;
            }
            45 | 95 => {
                if !valid_short_name {
                    return None;
                }
            }
            unit if letter(unit) || matches!(unit, 48..=57) => valid_short_name = true,
            _ => return None,
        }
        index += 1;
    }
    if index > 0 && input[index - 1] == 46 {
        valid_short_name = true;
    }
    valid_short_name.then_some(end)
}

fn delimiter(unit: u16, not_implicit_file: bool) -> bool {
    matches!(unit, 47 | 92) || (not_implicit_file && matches!(unit, 58 | 63 | 35))
}

fn letter(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(|value| {
        matches!(
            get_general_category(value),
            GeneralCategory::UppercaseLetter
                | GeneralCategory::LowercaseLetter
                | GeneralCategory::TitlecaseLetter
                | GeneralCategory::ModifierLetter
                | GeneralCategory::OtherLetter
        )
    })
}
