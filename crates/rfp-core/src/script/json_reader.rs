//! Stateful JSON.NET13.0.4 streaming token reader (MIT, James Newton-King).
//! Input, token publication and recovery share the validated UTF-16 buffer.
//! Date conversion is an explicit boundary: it observes runtime culture and
//! timezone, while typed string reads deliberately bypass it.

use std::io;

use crate::text::ClrString;

use super::{
    json_buffer::{Buffer, ReadChars},
    json_lex::{self, LexError},
    json_number::{self, ScanError, white_space},
    json_state::{ReaderState, State, StateError, Token},
    json_string::{self, StringError},
    json_trace::{TraceError, TraceState},
};

pub mod dates;
mod typed;
mod values;

#[derive(Clone, Copy, Eq, PartialEq)]
enum ReadMode {
    Generic,
    Double,
    String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value<D> {
    None,
    Text(ClrString),
    Integer(i64),
    /// Canonical decimal digits retain arbitrary precision without converting
    /// through double. JSON.NET limits the original spelling to 380 units.
    BigInteger(ClrString),
    Float(f64),
    Boolean(bool),
    Date(D),
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("{error}")]
    Located {
        #[source]
        error: Box<ReadError>,
        location: Location,
    },
    #[error(transparent)]
    Input(#[from] io::Error),
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    String(StringError),
    #[error(transparent)]
    Lex(LexError),
    #[error(transparent)]
    NumberScan(ScanError),
    #[error("date conversion failed: {0}")]
    Date(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error(transparent)]
    Trace(#[from] TraceError),
    #[error("unexpected character {unit:04x} while reading {context}")]
    Character { unit: u16, context: &'static str },
    #[error("unexpected end while reading {0}")]
    End(&'static str),
    #[error("unexpected JSON reader state {0:?}")]
    ReaderState(State),
    #[error("invalid JSON number")]
    Number,
    #[error("JSON integer is too large to parse")]
    IntegerLength,
    #[error("unexpected content while reading {0}")]
    Content(&'static str),
    #[error("Empty constructor name.")]
    EmptyConstructor,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Location {
    pub path: ClrString,
    pub line: i32,
    pub column: i32,
}

impl ReadError {
    pub fn kind(&self) -> &Self {
        match self {
            Self::Located { error, .. } => error.kind(),
            error => error,
        }
    }

    pub fn location(&self) -> Option<&Location> {
        match self {
            Self::Located { location, .. } => Some(location),
            _ => None,
        }
    }
}

impl From<StringError> for ReadError {
    fn from(error: StringError) -> Self {
        match error {
            StringError::Input(error) => Self::Input(error),
            error => Self::String(error),
        }
    }
}

impl From<LexError> for ReadError {
    fn from(error: LexError) -> Self {
        match error {
            LexError::Input(error) => Self::Input(error),
            error => Self::Lex(error),
        }
    }
}

impl From<ScanError> for ReadError {
    fn from(error: ScanError) -> Self {
        match error {
            ScanError::Input(error) => Self::Input(error),
            error => Self::NumberScan(error),
        }
    }
}

/// The caller supplies the original DateParseHandling policy. Returning None
/// retains String; a converted date publishes Date without changing QuoteChar.
pub trait DateParser {
    type Date: std::fmt::Debug;
    type Error: std::error::Error + Send + Sync + 'static;
    fn parse(&mut self, text: &ClrString, start: usize) -> Result<Option<Self::Date>, Self::Error>;
}

#[derive(Debug)]
pub struct Reader<R, D: DateParser> {
    buffer: Buffer<R>,
    state: ReaderState,
    value: Value<D::Date>,
    quote: u16,
    dates: D,
    trace: Option<TraceState>,
}

impl<R: ReadChars, D: DateParser> Reader<R, D> {
    pub fn new(source: R, state: ReaderState, dates: D) -> Self {
        Self {
            buffer: Buffer::new(source),
            state,
            value: Value::None,
            quote: 0,
            dates,
            trace: None,
        }
    }

    /// Enable TraceJsonReader's token-state effects. This does not produce the
    /// rendered trace message or deliver log entries.
    pub fn with_trace_state(mut self) -> Self {
        self.trace = Some(TraceState::default());
        self
    }

    pub fn trace_state(&self) -> Option<&TraceState> {
        self.trace.as_ref()
    }

    pub fn state(&self) -> &ReaderState {
        &self.state
    }
    pub fn value(&self) -> &Value<D::Date> {
        &self.value
    }
    pub fn quote(&self) -> u16 {
        self.quote
    }
    pub fn buffer(&self) -> &Buffer<R> {
        &self.buffer
    }
    pub fn into_inner(self) -> R {
        self.buffer.into_inner()
    }

    pub fn read(&mut self) -> Result<bool, ReadError> {
        let result = self.read_next().map_err(|error| self.capture(error))?;
        self.mirror()?;
        Ok(result)
    }

    /// ReadAndMoveToContent: a false Read does not inspect its stale token.
    pub fn read_content(&mut self) -> Result<bool, ReadError> {
        if !self.read()? {
            return Ok(false);
        }
        while matches!(self.state.token(), Token::None | Token::Comment) {
            if !self.read()? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// JsonReader.Skip uses ordinary reads, including during typed recovery.
    pub fn skip(&mut self) -> Result<(), ReadError> {
        if self.state.token() == Token::PropertyName {
            self.read()?;
        }
        if matches!(
            self.state.token(),
            Token::StartObject | Token::StartArray | Token::StartConstructor
        ) {
            let depth = self.state.depth();
            while self.read()? && depth < self.state.depth() {}
        }
        Ok(())
    }

    fn read_next(&mut self) -> Result<bool, ReadError> {
        loop {
            match self.state.state() {
                State::Start
                | State::Property
                | State::Array
                | State::ArrayStart
                | State::Constructor
                | State::ConstructorStart => return self.read_value(),
                State::Object | State::ObjectStart => return self.read_object(),
                State::PostValue => {
                    if self.read_post_value(false)? {
                        return Ok(true);
                    }
                }
                State::Finished => {
                    if self.buffer.ensure(0, false)? {
                        self.whitespace()?;
                        if !self.buffer.is_end_of_file() {
                            if self.current() == 47 {
                                return self.comment();
                            }
                            return Err(self.character("finished content"));
                        }
                    }
                    self.publish(Token::None, Value::None, true)?;
                    return Ok(false);
                }
                state => return Err(ReadError::ReaderState(state)),
            }
        }
    }

    fn current(&self) -> u16 {
        self.buffer
            .chars()
            .get(self.buffer.position())
            .copied()
            .unwrap_or(0)
    }

    fn mirror(&mut self) -> Result<(), ReadError> {
        if let Some(trace) = &mut self.trace {
            let name = match &self.value {
                Value::Text(text) => Some(text),
                _ => None,
            };
            trace.write(self.state.token(), name)?;
        }
        Ok(())
    }

    fn capture(&self, error: ReadError) -> ReadError {
        if matches!(
            error,
            ReadError::Located { .. }
                | ReadError::Input(_)
                | ReadError::Date(_)
                | ReadError::State(StateError::PropertyName)
        ) {
            return error;
        }
        let path = match self.state.path() {
            Ok(path) => path,
            Err(error) => return ReadError::State(error),
        };
        let column = self.buffer.column();
        let line = if self.state.state() == State::Start
            && column == 0
            && self.state.token() != Token::Comment
        {
            0
        } else {
            self.buffer.line_number()
        };
        ReadError::Located {
            error: Box::new(error),
            location: Location { path, line, column },
        }
    }

    fn character(&self, context: &'static str) -> ReadError {
        ReadError::Character {
            unit: self.current(),
            context,
        }
    }

    fn publish(
        &mut self,
        token: Token,
        value: Value<D::Date>,
        update: bool,
    ) -> Result<(), ReadError> {
        self.value = value;
        let property = if token == Token::PropertyName {
            match &self.value {
                Value::Text(text) => Some(text.clone()),
                _ => None,
            }
        } else {
            None
        };
        self.state.set(token, property, update)?;
        Ok(())
    }

    fn newline(&mut self, carriage: bool, append: bool) -> Result<(), ReadError> {
        self.buffer.advance(1);
        if carriage && self.buffer.ensure(1, append)? && self.current() == 10 {
            self.buffer.advance(1);
        }
        self.buffer.start_line();
        Ok(())
    }

    fn whitespace(&mut self) -> Result<(), ReadError> {
        loop {
            match self.current() {
                0 if self.buffer.position() == self.buffer.chars().len() => {
                    if self.buffer.read_data(false, 0)? == 0 {
                        return Ok(());
                    }
                }
                0 => self.buffer.advance(1),
                13 => self.newline(true, false)?,
                10 => self.newline(false, false)?,
                unit if white_space(unit) => self.buffer.advance(1),
                _ => return Ok(()),
            }
        }
    }

    fn comment(&mut self) -> Result<bool, ReadError> {
        let range = json_lex::comment(&mut self.buffer)?;
        let text = ClrString::from_utf16(self.buffer.chars()[range].to_vec());
        self.publish(Token::Comment, Value::Text(text), true)?;
        Ok(true)
    }

    fn read_post_value(&mut self, ignore_comments: bool) -> Result<bool, ReadError> {
        loop {
            match self.current() {
                0 if self.buffer.position() == self.buffer.chars().len() => {
                    if self.buffer.read_data(false, 0)? == 0 {
                        self.state.finish();
                        return Ok(false);
                    }
                }
                0 => self.buffer.advance(1),
                unit @ (125 | 93 | 41) => {
                    self.buffer.advance(1);
                    let token = match unit {
                        125 => Token::EndObject,
                        93 => Token::EndArray,
                        _ => Token::EndConstructor,
                    };
                    self.publish(token, Value::None, true)?;
                    return Ok(true);
                }
                47 if ignore_comments => {
                    json_lex::comment(&mut self.buffer)?;
                }
                47 => return self.comment(),
                44 => {
                    self.buffer.advance(1);
                    self.state.based_on_container();
                    return Ok(false);
                }
                13 => self.newline(true, false)?,
                10 => self.newline(false, false)?,
                unit if white_space(unit) => self.buffer.advance(1),
                _ if self.state.multiple_content() && self.state.depth() == 0 => {
                    self.state.based_on_container();
                    return Ok(false);
                }
                _ => return Err(self.character("post-value")),
            }
        }
    }

    fn read_object(&mut self) -> Result<bool, ReadError> {
        loop {
            match self.current() {
                0 if self.buffer.position() == self.buffer.chars().len() => {
                    if self.buffer.read_data(false, 0)? == 0 {
                        return Ok(false);
                    }
                }
                0 => self.buffer.advance(1),
                125 => {
                    // ParseObject publishes before consuming the closing brace.
                    self.publish(Token::EndObject, Value::None, true)?;
                    self.buffer.advance(1);
                    return Ok(true);
                }
                47 => return self.comment(),
                13 => self.newline(true, false)?,
                10 => self.newline(false, false)?,
                unit if white_space(unit) => self.buffer.advance(1),
                _ => return self.property(),
            }
        }
    }

    fn property(&mut self) -> Result<bool, ReadError> {
        let first = self.current();
        let (quote, name) = if matches!(first, 34 | 39) {
            (first, json_string::read_string(&mut self.buffer, first)?)
        } else if identifier(first) {
            self.buffer.shift_if_needed();
            let initial = self.buffer.position();
            loop {
                match self.current() {
                    0 if self.buffer.position() == self.buffer.chars().len() => {
                        if self.buffer.read_data(true, 0)? == 0 {
                            return Err(ReadError::End("unquoted property"));
                        }
                    }
                    0 | 58 => break,
                    unit if identifier(unit) => self.buffer.advance(1),
                    unit if white_space(unit) => break,
                    _ => return Err(self.character("unquoted property")),
                }
            }
            (
                0,
                self.buffer.chars()[initial..self.buffer.position()].to_vec(),
            )
        } else {
            return Err(self.character("property identifier"));
        };
        let name = ClrString::from_utf16(name);
        self.whitespace()?;
        if self.current() != 58 {
            return Err(self.character("property colon"));
        }
        self.buffer.advance(1);
        self.publish(Token::PropertyName, Value::Text(name), true)?;
        self.quote = quote;
        Ok(true)
    }
}

fn letter_or_digit(unit: u16) -> bool {
    use unicode_general_category::{GeneralCategory, get_general_category};
    char::from_u32(u32::from(unit)).is_some_and(|character| {
        matches!(
            get_general_category(character),
            GeneralCategory::UppercaseLetter
                | GeneralCategory::LowercaseLetter
                | GeneralCategory::TitlecaseLetter
                | GeneralCategory::ModifierLetter
                | GeneralCategory::OtherLetter
                | GeneralCategory::DecimalNumber
        )
    })
}

fn identifier(unit: u16) -> bool {
    matches!(unit, 95 | 36) || letter_or_digit(unit)
}
