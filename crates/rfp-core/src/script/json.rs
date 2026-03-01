//! Streaming JSON.NET token grammar used by the original funscript reader.
//!
//! JSON5 accepts a different language. This deserializer preserves comments, single quotes,
//! unquoted keys, undefined values, skipped constructors, numeric lexemes and the 64-level limit.
//! The inherited 13.0.3 grammar includes the shipped 13.0.4 empty-constructor rejection.
//! Newtonsoft.Json is MIT licensed, copyright James Newton-King.

use std::{borrow::Cow, fmt};

use serde::{
    Deserialize, Deserializer,
    de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor},
};

use super::number::{self, Style};
use unicode_general_category::{GeneralCategory, get_general_category};

fn letter_or_digit(c: char) -> bool {
    c <= '\u{ffff}'
        && matches!(
            get_general_category(c),
            GeneralCategory::UppercaseLetter
                | GeneralCategory::LowercaseLetter
                | GeneralCategory::TitlecaseLetter
                | GeneralCategory::ModifierLetter
                | GeneralCategory::OtherLetter
                | GeneralCategory::DecimalNumber
        )
}

fn non_decimal(raw: &str) -> bool {
    raw.starts_with('0') && raw.len() > 1 && !matches!(raw.as_bytes()[1], b'.' | b'e' | b'E')
}

#[derive(Debug, thiserror::Error)]
#[error("{message} at byte {offset}")]
pub(super) struct Error {
    offset: usize,
    message: String,
}

impl de::Error for Error {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self {
            offset: 0,
            message: message.to_string(),
        }
    }
}

pub(super) fn from_str<'de, T: Deserialize<'de>>(text: &'de str) -> Result<T, Error> {
    T::deserialize(&mut Json {
        text,
        offset: 0,
        depth: 0,
    })
}

struct Json<'de> {
    text: &'de str,
    offset: usize,
    depth: u8,
}

impl<'de> Json<'de> {
    fn error(&self, message: &str) -> Error {
        Error {
            offset: self.offset,
            message: message.to_owned(),
        }
    }
    fn rest(&self) -> &'de str {
        &self.text[self.offset..]
    }
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.offset).copied()
    }

    fn space(&mut self, comments: bool) -> Result<(), Error> {
        loop {
            let Some(c) = self.rest().chars().next() else {
                return Ok(());
            };
            if c.is_whitespace() || c == '\0' {
                self.offset += c.len_utf8();
                continue;
            }
            if comments && self.rest().starts_with("//") {
                self.offset += self.rest().find(['\r', '\n']).unwrap_or(self.rest().len());
            } else if comments && self.rest().starts_with("/*") {
                let end = self.rest()[2..]
                    .find("*/")
                    .ok_or_else(|| self.error("unterminated comment"))?;
                self.offset += end + 4;
            } else {
                return Ok(());
            }
        }
    }

    fn enter(&mut self, opening: u8) -> Result<(), Error> {
        self.space(true)?;
        if self.peek() != Some(opening) {
            return Err(self.error("unexpected value type"));
        }
        if self.depth == 64 {
            return Err(self.error("maximum JSON depth exceeded"));
        }
        self.offset += 1;
        self.depth += 1;
        Ok(())
    }

    fn literal(&mut self, word: &str) -> Result<(), Error> {
        if !self.rest().starts_with(word) {
            return Err(self.error("invalid JSON literal"));
        }
        self.offset += word.len();
        if let Some(c) = self.rest().chars().next()
            && !c.is_whitespace()
            && !matches!(c, '\0' | ',' | '}' | ']' | ')' | '/')
        {
            return Err(self.error("invalid character after JSON literal"));
        }
        Ok(())
    }

    fn string(&mut self) -> Result<Cow<'de, str>, Error> {
        let quote = self.peek().ok_or_else(|| self.error("expected string"))?;
        if !matches!(quote, b'"' | b'\'') {
            return Err(self.error("expected string"));
        }
        self.offset += 1;
        let mut start = self.offset;
        let mut decoded: Option<String> = None;
        loop {
            match self
                .peek()
                .ok_or_else(|| self.error("unterminated string"))?
            {
                byte if byte == quote => {
                    let tail = &self.text[start..self.offset];
                    self.offset += 1;
                    return Ok(match decoded {
                        Some(mut result) => {
                            result.push_str(tail);
                            Cow::Owned(result)
                        }
                        None => Cow::Borrowed(tail),
                    });
                }
                b'\\' => {
                    let output = decoded.get_or_insert_with(String::new);
                    output.push_str(&self.text[start..self.offset]);
                    self.offset += 1;
                    let escape = self
                        .peek()
                        .ok_or_else(|| self.error("unterminated escape"))?;
                    self.offset += 1;
                    match escape {
                        b'u' => self.unicode(output)?,
                        b'b' => output.push('\u{0008}'),
                        b'f' => output.push('\u{000c}'),
                        b'n' => output.push('\n'),
                        b'r' => output.push('\r'),
                        b't' => output.push('\t'),
                        b'\\' | b'/' | b'\'' | b'"' => output.push(char::from(escape)),
                        _ => return Err(self.error("invalid JSON escape")),
                    }
                    start = self.offset;
                }
                _ => {
                    self.offset += self
                        .rest()
                        .chars()
                        .next()
                        .ok_or_else(|| self.error("unterminated string"))?
                        .len_utf8();
                }
            }
        }
    }

    fn hex_quad(&mut self) -> Result<u16, Error> {
        let text = self
            .rest()
            .get(..4)
            .ok_or_else(|| self.error("incomplete Unicode escape"))?;
        if !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(self.error("invalid Unicode escape"));
        }
        let code =
            u16::from_str_radix(text, 16).map_err(|_| self.error("invalid Unicode escape"))?;
        self.offset += 4;
        Ok(code)
    }

    fn unicode(&mut self, output: &mut String) -> Result<(), Error> {
        let mut code = self.hex_quad()?;
        loop {
            if (0xd800..=0xdbff).contains(&code) {
                if self.rest().starts_with("\\u") {
                    self.offset += 2;
                    let next = self.hex_quad()?;
                    if (0xdc00..=0xdfff).contains(&next) {
                        let scalar =
                            0x10000 + ((u32::from(code) - 0xd800) << 10) + u32::from(next) - 0xdc00;
                        output.push(char::from_u32(scalar).unwrap_or(char::REPLACEMENT_CHARACTER));
                        return Ok(());
                    }
                    output.push(char::REPLACEMENT_CHARACTER);
                    code = next;
                    continue;
                }
                output.push(char::REPLACEMENT_CHARACTER);
            } else {
                output.push(char::from_u32(u32::from(code)).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            return Ok(());
        }
    }

    fn key(&mut self) -> Result<Cow<'de, str>, Error> {
        self.space(true)?;
        if matches!(self.peek(), Some(b'"' | b'\'')) {
            return self.string();
        }
        let start = self.offset;
        while let Some(c) = self.rest().chars().next() {
            if letter_or_digit(c) || matches!(c, '_' | '$') {
                self.offset += c.len_utf8();
            } else if c.is_whitespace() || matches!(c, '\0' | ':') {
                break;
            } else {
                return Err(self.error("invalid property identifier"));
            }
        }
        if start == self.offset {
            return Err(self.error("expected property name"));
        }
        Ok(Cow::Borrowed(&self.text[start..self.offset]))
    }

    fn number(&mut self) -> Result<(&'de str, f64), Error> {
        let start = self.offset;
        for literal in ["NaN", "Infinity", "-Infinity"] {
            if self.rest().starts_with(literal) {
                self.literal(literal)?;
                let value = match literal {
                    "NaN" => number::NAN,
                    "-Infinity" => f64::NEG_INFINITY,
                    _ => f64::INFINITY,
                };
                return Ok((&self.text[start..self.offset], value));
            }
        }
        if !matches!(self.peek(), Some(b'0'..=b'9' | b'-' | b'.')) {
            return Err(self.error("invalid number"));
        }
        while self
            .peek()
            .is_some_and(|b| b.is_ascii_hexdigit() || matches!(b, b'-' | b'+' | b'.' | b'x' | b'X'))
        {
            self.offset += 1;
        }
        if let Some(c) = self.rest().chars().next()
            && !c.is_whitespace()
            && !matches!(c, '\0' | ',' | '}' | ']' | ')' | '/')
        {
            return Err(self.error("invalid character in number"));
        }
        let raw = &self.text[start..self.offset];
        let value = if non_decimal(raw) {
            let (digits, radix) = if raw.starts_with("0x") || raw.starts_with("0X") {
                (&raw[2..], 16)
            } else {
                (raw, 8)
            };
            if digits.is_empty() || !digits.bytes().all(|byte| char::from(byte).is_digit(radix)) {
                return Err(self.error("invalid radix number"));
            }
            u64::from_str_radix(digits, radix)
                .map(|number| number as i64 as f64)
                .ok()
        } else {
            number::parse(raw, Style::JsonLiteral)
        };
        value
            .map(|value| (raw, value))
            .ok_or_else(|| self.error("invalid number"))
    }
}

fn visit_text<'de, V: Visitor<'de>>(visitor: V, value: Cow<'de, str>) -> Result<V::Value, Error> {
    match value {
        Cow::Borrowed(text) => visitor.visit_borrowed_str(text),
        Cow::Owned(text) => visitor.visit_string(text),
    }
}

impl<'de> Deserializer<'de> for &mut Json<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.space(true)?;
        match self.peek() {
            Some(b'{') => self.deserialize_map(visitor),
            Some(b'[') => self.deserialize_seq(visitor),
            Some(b'"' | b'\'') => visit_text(visitor, self.string()?),
            Some(b't') => {
                self.literal("true")?;
                visitor.visit_bool(true)
            }
            Some(b'f') => {
                self.literal("false")?;
                visitor.visit_bool(false)
            }
            Some(b'n') if self.rest().starts_with("null") => {
                self.literal("null")?;
                visitor.visit_unit()
            }
            Some(b'u') => {
                self.literal("undefined")?;
                visitor.visit_unit()
            }
            Some(b',') => visitor.visit_unit(),
            _ => visitor.visit_f64(self.number()?.1),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.space(true)?;
        match self.peek() {
            Some(b'"' | b'\'') => {
                let start = self.offset;
                if self.string()?.is_empty() {
                    visitor.visit_none()
                } else {
                    self.offset = start;
                    visitor.visit_some(self)
                }
            }
            Some(b'n') if self.rest().starts_with("null") => {
                self.literal("null")?;
                visitor.visit_none()
            }
            Some(b'u') => {
                self.literal("undefined")?;
                visitor.visit_none()
            }
            Some(b',') => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.space(true)?;
        let value = match self.peek() {
            Some(b'"' | b'\'') => self.string()?,
            Some(b't') => {
                self.literal("true")?;
                Cow::Borrowed("true")
            }
            Some(b'f') => {
                self.literal("false")?;
                Cow::Borrowed("false")
            }
            Some(b'n') if self.rest().starts_with("null") => {
                self.literal("null")?;
                return visitor.visit_unit();
            }
            _ => Cow::Borrowed(self.number()?.0),
        };
        visit_text(visitor, value)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.enter(b'{')?;
        visitor.visit_map(Object {
            json: self,
            first: true,
        })
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.enter(b'[')?;
        visitor.visit_seq(Array {
            json: self,
            first: true,
            closing: b']',
        })
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.space(true)?;
        if matches!(self.peek(), Some(b'0'..=b'9' | b'-' | b'.')) {
            let (raw, _) = self.number()?;
            if !non_decimal(raw)
                && raw.len() > 380
                && raw.bytes().all(|c| c.is_ascii_digit() || c == b'-')
            {
                return Err(self.error("JSON integer is too large to parse"));
            }
            visitor.visit_unit()
        } else if self.rest().starts_with("new") {
            self.literal("new")?;
            self.space(false)?;
            let start = self.offset;
            while let Some(c) = self.rest().chars().next() {
                if !letter_or_digit(c) {
                    break;
                }
                self.offset += c.len_utf8();
            }
            if self.offset == start {
                return Err(self.error("Empty constructor name."));
            }
            self.space(false)?;
            if self.peek() != Some(b'(') {
                return Err(self.error("expected constructor arguments"));
            }
            self.enter(b'(')?;
            let _: IgnoredAny = IgnoredConstructor.visit_seq(Array {
                json: self,
                first: true,
                closing: b')',
            })?;
            visitor.visit_unit()
        } else {
            self.deserialize_any(visitor)
        }
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str bytes byte_buf unit unit_struct
        newtype_struct tuple tuple_struct struct enum identifier
    }
}

struct Object<'a, 'de> {
    json: &'a mut Json<'de>,
    first: bool,
}

impl<'de> MapAccess<'de> for Object<'_, 'de> {
    type Error = Error;
    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        if finish(self.json, &mut self.first, b'}')? {
            return Ok(None);
        }
        let key = self.json.key()?;
        self.json.space(false)?;
        if self.json.peek() != Some(b':') {
            return Err(self.json.error("expected ':'"));
        }
        self.json.offset += 1;
        match key {
            Cow::Borrowed(key) => seed.deserialize(de::value::BorrowedStrDeserializer::new(key)),
            Cow::Owned(key) => seed.deserialize(de::value::StringDeserializer::new(key)),
        }
        .map(Some)
    }
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        seed.deserialize(&mut *self.json)
    }
}

struct Array<'a, 'de> {
    json: &'a mut Json<'de>,
    first: bool,
    closing: u8,
}

impl<'de> SeqAccess<'de> for Array<'_, 'de> {
    type Error = Error;
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        if finish(self.json, &mut self.first, self.closing)? {
            return Ok(None);
        }
        seed.deserialize(&mut *self.json).map(Some)
    }
}

fn finish(json: &mut Json<'_>, first: &mut bool, closing: u8) -> Result<bool, Error> {
    json.space(true)?;
    if !*first && json.peek() != Some(closing) {
        if json.peek() != Some(b',') {
            return Err(json.error("expected ',' or container end"));
        }
        json.offset += 1;
        json.space(true)?;
    }
    *first = false;
    if json.peek() == Some(closing) {
        json.offset += 1;
        json.depth -= 1;
        Ok(true)
    } else {
        Ok(false)
    }
}

// Constructor tokens are legal only while skipping unknown values. They are not arrays in typed fields.
struct IgnoredConstructor;

impl<'de> Visitor<'de> for IgnoredConstructor {
    type Value = IgnoredAny;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a skipped constructor")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<IgnoredAny, A::Error> {
        while sequence.next_element::<IgnoredAny>()?.is_some() {}
        Ok(IgnoredAny)
    }
}
