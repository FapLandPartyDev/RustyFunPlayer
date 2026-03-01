use super::*;

impl<R: ReadChars, D: DateParser> Reader<R, D> {
    /// Original ReadAsDouble: numeric literals publish Float, while quoted
    /// values use invariant Float|AllowThousands after string/date acquisition.
    pub fn read_as_double(&mut self) -> Result<Option<f64>, ReadError> {
        let result = self
            .read_typed(ReadMode::Double)
            .map_err(|error| self.capture(error))?;
        self.mirror()?;
        if !result {
            return Ok(None);
        }
        match self.value {
            Value::Float(value) => Ok(Some(value)),
            _ => Ok(None),
        }
    }

    /// Original ReadAsString retains numeric spelling and raw UTF-16 strings.
    /// It does not pass quoted strings through the date conversion boundary.
    pub fn read_as_string(&mut self) -> Result<Option<ClrString>, ReadError> {
        let result = self
            .read_typed(ReadMode::String)
            .map_err(|error| self.capture(error))?;
        self.mirror()?;
        if !result {
            return Ok(None);
        }
        match &self.value {
            Value::Text(value) => Ok(Some(value.clone())),
            _ => Ok(None),
        }
    }

    fn read_typed(&mut self, mode: ReadMode) -> Result<bool, ReadError> {
        match self.state.state() {
            State::PostValue => {
                if self.read_post_value(true)? {
                    return Ok(false);
                }
            }
            State::Start
            | State::Property
            | State::Array
            | State::ArrayStart
            | State::Constructor
            | State::ConstructorStart => {}
            State::Finished => {
                self.typed_finished()?;
                return Ok(false);
            }
            state => return Err(ReadError::ReaderState(state)),
        }
        loop {
            match self.current() {
                0 if self.buffer.position() == self.buffer.chars().len() => {
                    if self.buffer.read_data(false, 0)? == 0 {
                        self.publish(Token::None, Value::None, false)?;
                        return Ok(false);
                    }
                }
                0 => self.buffer.advance(1),
                quote @ (34 | 39) => {
                    let text = self.quoted(quote, mode)?;
                    if mode == ReadMode::String {
                        return Ok(true);
                    }
                    if text.utf16_len() == 0 {
                        self.publish(Token::Null, Value::None, false)?;
                        return Ok(false);
                    }
                    if let Some(value) = text.as_str().and_then(crate::number::parse_float) {
                        self.publish(Token::Float, Value::Float(value), false)?;
                        return Ok(true);
                    }
                    self.publish(Token::String, Value::Text(text), false)?;
                    return Err(ReadError::Number);
                }
                110 => {
                    if !self.buffer.ensure(1, true)? {
                        self.buffer
                            .advance(self.buffer.chars().len() - self.buffer.position());
                        return Err(ReadError::End("null"));
                    }
                    let next = self.buffer.chars()[self.buffer.position() + 1];
                    if next != 117 {
                        self.buffer.advance(2);
                        return Err(ReadError::Character {
                            unit: next,
                            context: "value",
                        });
                    }
                    self.literal(b"null", Token::Null, Value::None)?;
                    return Ok(false);
                }
                78 => return self.typed_special(mode, b"NaN", crate::number::NAN),
                73 => return self.typed_special(mode, b"Infinity", f64::INFINITY),
                45 if self.buffer.ensure(1, true)?
                    && self.buffer.chars()[self.buffer.position() + 1] == 73 =>
                {
                    return self.typed_special(mode, b"-Infinity", f64::NEG_INFINITY);
                }
                45 | 46 | 48..=57 => return self.number(mode),
                unit @ (116 | 102) if mode == ReadMode::String => {
                    let spelling: &[u8] = if unit == 116 { b"true" } else { b"false" };
                    let text = keyword(if unit == 116 {
                        Keyword::True
                    } else {
                        Keyword::False
                    });
                    return self.literal(spelling, Token::String, Value::Text(text));
                }
                47 => {
                    json_lex::comment(&mut self.buffer)?;
                }
                44 => {
                    self.buffer.advance(1);
                    if self.state.state() != State::PostValue {
                        self.publish(Token::Undefined, Value::None, true)?;
                        // Creating this error observes the advanced position,
                        // then recovery sees the comma again at its old cursor.
                        let error = self.capture(ReadError::Character {
                            unit: 44,
                            context: "value",
                        });
                        self.buffer.rewind_one();
                        return Err(error);
                    }
                    self.state.based_on_container();
                }
                93 => {
                    self.buffer.advance(1);
                    if matches!(
                        self.state.state(),
                        State::Array | State::ArrayStart | State::PostValue
                    ) {
                        self.publish(Token::EndArray, Value::None, true)?;
                        return Ok(false);
                    }
                    return Err(ReadError::Character {
                        unit: 93,
                        context: "value",
                    });
                }
                13 => self.newline(true, false)?,
                10 => self.newline(false, false)?,
                unit => {
                    self.buffer.advance(1);
                    if !white_space(unit) {
                        return Err(ReadError::Character {
                            unit,
                            context: "value",
                        });
                    }
                }
            }
        }
    }

    fn typed_special(
        &mut self,
        mode: ReadMode,
        spelling: &[u8],
        value: f64,
    ) -> Result<bool, ReadError> {
        let (token, value) = if mode == ReadMode::String {
            let text = match spelling {
                b"NaN" => Keyword::Nan,
                b"Infinity" => Keyword::Infinity,
                _ => Keyword::NegativeInfinity,
            };
            (Token::String, Value::Text(keyword(text)))
        } else {
            (Token::Float, Value::Float(value))
        };
        self.literal(spelling, token, value)
    }

    fn typed_finished(&mut self) -> Result<(), ReadError> {
        if self.buffer.ensure(0, false)? {
            self.whitespace()?;
            // Unlike generic Read, this branch returns without clearing the
            // previous token when whitespace itself reaches end of input.
            if self.buffer.is_end_of_file() {
                return Ok(());
            }
            if self.current() != 47 {
                return Err(self.character("finished content"));
            }
            json_lex::comment(&mut self.buffer)?;
        }
        self.publish(Token::None, Value::None, true)
    }
}

enum Keyword {
    True,
    False,
    Nan,
    Infinity,
    NegativeInfinity,
}

// JsonConvert's ReadAsString keywords are static CLR string constants. A
// quoted equal spelling still comes from the input buffer and stays distinct.
fn keyword(value: Keyword) -> ClrString {
    use std::sync::OnceLock;
    static TRUE: OnceLock<ClrString> = OnceLock::new();
    static FALSE: OnceLock<ClrString> = OnceLock::new();
    static NAN: OnceLock<ClrString> = OnceLock::new();
    static INFINITY: OnceLock<ClrString> = OnceLock::new();
    static NEGATIVE_INFINITY: OnceLock<ClrString> = OnceLock::new();
    let (storage, text) = match value {
        Keyword::True => (&TRUE, "true"),
        Keyword::False => (&FALSE, "false"),
        Keyword::Nan => (&NAN, "NaN"),
        Keyword::Infinity => (&INFINITY, "Infinity"),
        Keyword::NegativeInfinity => (&NEGATIVE_INFINITY, "-Infinity"),
    };
    storage.get_or_init(|| ClrString::from(text)).clone()
}
