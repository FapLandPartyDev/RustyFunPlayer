use super::*;

impl<R: ReadChars, D: DateParser> Reader<R, D> {
    pub(super) fn read_value(&mut self) -> Result<bool, ReadError> {
        loop {
            match self.current() {
                0 if self.buffer.position() == self.buffer.chars().len() => {
                    if self.buffer.read_data(false, 0)? == 0 {
                        return Ok(false);
                    }
                }
                0 => self.buffer.advance(1),
                quote @ (34 | 39) => {
                    self.quoted(quote, ReadMode::Generic)?;
                    return Ok(true);
                }
                116 => return self.literal(b"true", Token::Boolean, Value::Boolean(true)),
                102 => return self.literal(b"false", Token::Boolean, Value::Boolean(false)),
                110 => {
                    if !self.buffer.ensure(1, true)? {
                        self.buffer.advance(1);
                        return Err(ReadError::End("value"));
                    }
                    match self.buffer.chars()[self.buffer.position() + 1] {
                        117 => return self.literal(b"null", Token::Null, Value::None),
                        101 => return self.constructor(),
                        _ => return Err(self.character("value")),
                    }
                }
                117 => return self.literal(b"undefined", Token::Undefined, Value::None),
                78 => return self.literal(b"NaN", Token::Float, Value::Float(crate::number::NAN)),
                73 => return self.literal(b"Infinity", Token::Float, Value::Float(f64::INFINITY)),
                45 if self.buffer.ensure(1, true)?
                    && self.buffer.chars()[self.buffer.position() + 1] == 73 =>
                {
                    return self.literal(
                        b"-Infinity",
                        Token::Float,
                        Value::Float(f64::NEG_INFINITY),
                    );
                }
                47 => return self.comment(),
                unit @ (123 | 91 | 93 | 41) => {
                    self.buffer.advance(1);
                    let token = match unit {
                        123 => Token::StartObject,
                        91 => Token::StartArray,
                        93 => Token::EndArray,
                        _ => Token::EndConstructor,
                    };
                    self.publish(token, Value::None, true)?;
                    return Ok(true);
                }
                44 => {
                    // Empty array values publish Undefined without consuming
                    // the comma. The next PostValue read consumes it.
                    self.publish(Token::Undefined, Value::None, true)?;
                    return Ok(true);
                }
                13 => self.newline(true, false)?,
                10 => self.newline(false, false)?,
                unit if white_space(unit) => self.buffer.advance(1),
                unit if matches!(unit, 45 | 46) || numeric(unit) => {
                    return self.number(ReadMode::Generic);
                }
                _ => return Err(self.character("value")),
            }
        }
    }

    pub(super) fn literal(
        &mut self,
        spelling: &[u8],
        token: Token,
        value: Value<D::Date>,
    ) -> Result<bool, ReadError> {
        let constructor = matches!(
            self.state.state(),
            State::Constructor | State::ConstructorStart
        );
        if !json_lex::literal(&mut self.buffer, spelling, constructor)? {
            return Err(ReadError::Content("literal"));
        }
        self.publish(token, value, true)?;
        Ok(true)
    }

    fn constructor(&mut self) -> Result<bool, ReadError> {
        let constructor = matches!(
            self.state.state(),
            State::Constructor | State::ConstructorStart
        );
        if !json_lex::literal(&mut self.buffer, b"new", constructor)? {
            return Err(ReadError::Content("constructor"));
        }
        self.whitespace()?;
        let initial = self.buffer.position();
        let end = loop {
            match self.current() {
                0 if self.buffer.position() == self.buffer.chars().len() => {
                    if self.buffer.read_data(true, 0)? == 0 {
                        return Err(ReadError::End("constructor"));
                    }
                }
                0 => {
                    let end = self.buffer.position();
                    self.buffer.advance(1);
                    break end;
                }
                unit if letter_or_digit(unit) => self.buffer.advance(1),
                13 => {
                    let end = self.buffer.position();
                    self.newline(true, true)?;
                    break end;
                }
                10 => {
                    let end = self.buffer.position();
                    self.newline(false, false)?;
                    break end;
                }
                unit if white_space(unit) => {
                    let end = self.buffer.position();
                    self.buffer.advance(1);
                    break end;
                }
                40 => break self.buffer.position(),
                _ => return Err(self.character("constructor")),
            }
        };
        if initial == end {
            return Err(ReadError::EmptyConstructor);
        }
        let name = ClrString::from_utf16(self.buffer.chars()[initial..end].to_vec());
        self.whitespace()?;
        if self.current() != 40 {
            return Err(self.character("constructor"));
        }
        self.buffer.advance(1);
        self.publish(Token::StartConstructor, Value::Text(name), true)?;
        Ok(true)
    }

    pub(super) fn quoted(&mut self, quote: u16, mode: ReadMode) -> Result<ClrString, ReadError> {
        let reference = json_string::read_reference(&mut self.buffer, quote)?;
        let text = ClrString::from_utf16(reference.units);
        self.state.post_value(true);
        if mode != ReadMode::String
            && let Some(date) = self
                .dates
                .parse(&text, reference.start)
                .map_err(|error| ReadError::Date(Box::new(error)))?
        {
            self.publish(Token::Date, Value::Date(date), false)?;
        } else {
            self.publish(Token::String, Value::Text(text.clone()), false)?;
            self.quote = quote;
        }
        Ok(text)
    }

    pub(super) fn number(&mut self, mode: ReadMode) -> Result<bool, ReadError> {
        let range = json_number::scan(&mut self.buffer)?;
        // Conversion errors advance the parent index and publish Undefined.
        // A scan error above does neither; recovery must distinguish the two.
        self.state.post_value(true);
        let raw = &self.buffer.chars()[range];
        let converted = convert_number(raw, mode);
        match converted {
            Ok(value) => {
                let (token, value) = match value {
                    Numeric::Integer(value) => (Token::Integer, Value::Integer(value)),
                    Numeric::BigInteger(value) => (Token::Integer, Value::BigInteger(value)),
                    Numeric::Float(value) => (Token::Float, Value::Float(value)),
                    Numeric::Text(value) => (Token::String, Value::Text(value)),
                };
                self.publish(token, value, false)?;
                Ok(true)
            }
            Err(error) => {
                self.publish(Token::Undefined, Value::None, false)?;
                Err(error)
            }
        }
    }
}

enum Numeric {
    Integer(i64),
    BigInteger(ClrString),
    Float(f64),
    Text(ClrString),
}

fn convert_number(units: &[u16], mode: ReadMode) -> Result<Numeric, ReadError> {
    let non_decimal =
        units.first() == Some(&48) && units.len() > 1 && !matches!(units[1], 46 | 101 | 69);
    if mode == ReadMode::Generic
        && !non_decimal
        && let Some(value) = small_integer(units)
    {
        return Ok(Numeric::Integer(value));
    }
    if mode == ReadMode::Double
        && let [digit @ 48..=57] = units
    {
        return Ok(Numeric::Float(f64::from(*digit - 48)));
    }
    // Original Int64 acquisition does not allocate a token string. Doubles,
    // radix conversions and ReadAsString do, so materialize only those paths.
    let raw = String::from_utf16(units).map_err(|_| ReadError::Number)?;
    let raw = raw.as_str();
    if raw.starts_with('0') && raw.len() > 1 && !matches!(raw.as_bytes()[1], b'.' | b'e' | b'E') {
        let (digits, radix) = if raw.starts_with("0x") || raw.starts_with("0X") {
            (&raw[2..], 16)
        } else {
            (raw, 8)
        };
        if digits.is_empty() || !digits.chars().all(|character| character.is_digit(radix)) {
            return Err(ReadError::Number);
        }
        return u64::from_str_radix(digits, radix)
            .map(|value| match mode {
                ReadMode::Generic => Numeric::Integer(value as i64),
                ReadMode::Double => Numeric::Float(value as i64 as f64),
                ReadMode::String => Numeric::Text(ClrString::from(raw)),
            })
            .map_err(|_| ReadError::Number);
    }
    if mode != ReadMode::Generic {
        return crate::number::parse(raw, crate::number::Style::JsonLiteral)
            .map(|value| {
                if mode == ReadMode::Double {
                    Numeric::Float(value)
                } else {
                    Numeric::Text(ClrString::from(raw))
                }
            })
            .ok_or(ReadError::Number);
    }
    let digits = raw.strip_prefix('-').unwrap_or(raw);
    if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        // ConvertUtils.Int64TryParse classifies more than 19 digits as
        // overflow even when leading zeros make the numeric value small.
        if raw.len() > 380 {
            return Err(ReadError::IntegerLength);
        }
        let digits = digits.trim_start_matches('0');
        let canonical = if digits.is_empty() {
            "0".to_owned()
        } else if raw.starts_with('-') {
            format!("-{digits}")
        } else {
            digits.to_owned()
        };
        return Ok(Numeric::BigInteger(ClrString::from(canonical)));
    }
    crate::number::parse(raw, crate::number::Style::JsonLiteral)
        .map(Numeric::Float)
        .ok_or(ReadError::Number)
}

pub(super) fn small_integer(units: &[u16]) -> Option<i64> {
    let negative = units.first() == Some(&45);
    let digits = if negative { &units[1..] } else { units };
    if digits.is_empty() || digits.len() > 19 {
        return None;
    }
    let mut value = 0_i64;
    for unit in digits {
        let digit = unit.checked_sub(48).filter(|digit| *digit <= 9)?;
        value = value.checked_mul(10)?.checked_sub(i64::from(digit))?;
    }
    if negative {
        Some(value)
    } else {
        value.checked_neg()
    }
}

fn numeric(unit: u16) -> bool {
    use unicode_general_category::{GeneralCategory, get_general_category};
    char::from_u32(u32::from(unit)).is_some_and(|character| {
        matches!(
            get_general_category(character),
            GeneralCategory::DecimalNumber
                | GeneralCategory::LetterNumber
                | GeneralCategory::OtherNumber
        )
    })
}
