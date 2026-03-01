//! Steam's KeyValues files: the text form of library and app manifests and
//! the binary form of `shortcuts.vdf`.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    Text(String),
    Integer(i64),
    Map(Map),
}

/// Keys compare without case, as Steam writes both `AppName` and `appname`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Map(BTreeMap<String, Value>);

impl Map {
    fn insert(&mut self, key: &str, value: Value) {
        self.0.insert(key.to_ascii_lowercase(), value);
    }

    pub(super) fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(&key.to_ascii_lowercase())
    }

    pub(super) fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn integer(&self, key: &str) -> Option<i64> {
        match self.get(key)? {
            Value::Integer(value) => Some(*value),
            Value::Text(text) => text.trim().parse().ok(),
            Value::Map(_) => None,
        }
    }

    pub(super) fn map(&self, key: &str) -> Option<&Self> {
        match self.get(key)? {
            Value::Map(map) => Some(map),
            _ => None,
        }
    }

    pub(super) fn maps(&self) -> impl Iterator<Item = (&str, &Self)> {
        self.0.iter().filter_map(|(key, value)| match value {
            Value::Map(map) => Some((key.as_str(), map)),
            _ => None,
        })
    }
}

/// Parses text KeyValues. Malformed input yields what was read before it.
pub(super) fn parse_text(input: &str) -> Map {
    let mut tokens = Tokens {
        chars: input.chars().peekable(),
    };
    let mut root = Map::default();
    read_text_map(&mut tokens, &mut root, 0);
    root
}

fn read_text_map(tokens: &mut Tokens<'_>, map: &mut Map, depth: usize) {
    while let Some(token) = tokens.next() {
        let key = match token {
            Token::Close => return,
            Token::Open => continue,
            Token::Text(key) => key,
        };
        match tokens.next() {
            Some(Token::Text(value)) => map.insert(&key, Value::Text(value)),
            Some(Token::Open) if depth < 32 => {
                let mut child = Map::default();
                read_text_map(tokens, &mut child, depth + 1);
                map.insert(&key, Value::Map(child));
            }
            _ => return,
        }
    }
}

enum Token {
    Open,
    Close,
    Text(String),
}

struct Tokens<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Iterator for Tokens<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        loop {
            let character = self.chars.next()?;
            match character {
                '{' => return Some(Token::Open),
                '}' => return Some(Token::Close),
                '"' => {
                    let mut text = String::new();
                    while let Some(character) = self.chars.next() {
                        match character {
                            '"' => break,
                            '\\' => match self.chars.next() {
                                Some('n') => text.push('\n'),
                                Some('t') => text.push('\t'),
                                Some(other) => text.push(other),
                                None => break,
                            },
                            other => text.push(other),
                        }
                    }
                    return Some(Token::Text(text));
                }
                '/' if self.chars.peek() == Some(&'/') => {
                    for character in self.chars.by_ref() {
                        if character == '\n' {
                            break;
                        }
                    }
                }
                character if character.is_whitespace() => {}
                character => {
                    let mut text = String::from(character);
                    while let Some(&next) = self.chars.peek() {
                        if next.is_whitespace() || matches!(next, '{' | '}' | '"') {
                            break;
                        }
                        text.push(next);
                        self.chars.next();
                    }
                    return Some(Token::Text(text));
                }
            }
        }
    }
}

/// Parses binary KeyValues as Steam writes `shortcuts.vdf`.
pub(super) fn parse_binary(input: &[u8]) -> Option<Map> {
    let mut reader = Binary { input, offset: 0 };
    let mut root = Map::default();
    reader.read_map(&mut root, 0)?;
    Some(root)
}

struct Binary<'a> {
    input: &'a [u8],
    offset: usize,
}

impl Binary<'_> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.input.get(self.offset)?;
        self.offset += 1;
        Some(byte)
    }

    fn string(&mut self) -> Option<String> {
        let rest = self.input.get(self.offset..)?;
        let end = rest.iter().position(|&byte| byte == 0)?;
        self.offset += end + 1;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    }

    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let bytes = self
            .input
            .get(self.offset..self.offset + N)?
            .try_into()
            .ok()?;
        self.offset += N;
        Some(bytes)
    }

    fn read_map(&mut self, map: &mut Map, depth: usize) -> Option<()> {
        loop {
            let kind = match self.byte() {
                // The outermost map may end without its terminator.
                None if depth == 0 => return Some(()),
                None => return None,
                Some(kind) => kind,
            };
            if kind == 0x08 {
                return Some(());
            }
            let key = self.string()?;
            let value = match kind {
                0x00 if depth < 32 => {
                    let mut child = Map::default();
                    self.read_map(&mut child, depth + 1)?;
                    Value::Map(child)
                }
                0x01 => Value::Text(self.string()?),
                0x02 => Value::Integer(i32::from_le_bytes(self.bytes()?).into()),
                0x03 => Value::Integer(f32::from_le_bytes(self.bytes()?) as i64),
                0x07 => Value::Integer(u64::from_le_bytes(self.bytes()?) as i64),
                0x0a => Value::Integer(i64::from_le_bytes(self.bytes()?)),
                _ => return None,
            };
            map.insert(&key, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_manifests_keep_nested_maps_and_escapes() {
        let map = parse_text(
            "\"AppState\"\n{\n\t\"appid\"\t\t\"1449850\"\n\t// comment\n\t\"name\"\t\"Quote \\\" here\"\n\t\"UserConfig\"\n\t{\n\t\t\"language\"\t\"english\"\n\t}\n}\n",
        );
        let state = map.map("appstate");
        assert_eq!(
            state.and_then(|state| state.integer("AppID")),
            Some(1449850)
        );
        assert_eq!(
            state.and_then(|state| state.text("name")),
            Some("Quote \" here")
        );
        assert_eq!(
            state
                .and_then(|state| state.map("userconfig"))
                .and_then(|config| config.text("language")),
            Some("english")
        );
    }

    #[test]
    fn binary_shortcuts_decode_strings_and_signed_ids() {
        let mut input = vec![0x00];
        input.extend(b"shortcuts\0");
        input.push(0x00);
        input.extend(b"0\0");
        input.push(0x02);
        input.extend(b"appid\0");
        input.extend((-123_456_789_i32).to_le_bytes());
        input.push(0x01);
        input.extend(b"AppName\0Game\0");
        input.push(0x01);
        input.extend(b"Exe\0\"/games/Game.exe\"\0");
        input.extend([0x08, 0x08, 0x08, 0x08]);
        let map = parse_binary(&input);
        let shortcut = map
            .as_ref()
            .and_then(|map| map.map("shortcuts"))
            .and_then(|shortcuts| shortcuts.map("0"));
        assert_eq!(
            shortcut.and_then(|entry| entry.integer("appid")),
            Some(-123_456_789)
        );
        assert_eq!(
            shortcut.and_then(|entry| entry.text("appname")),
            Some("Game")
        );
        assert_eq!(
            shortcut.and_then(|entry| entry.text("exe")),
            Some("\"/games/Game.exe\"")
        );
    }
}
