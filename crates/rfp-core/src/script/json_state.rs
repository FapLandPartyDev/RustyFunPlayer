//! JSON.NET13.0.3 reader token/container transitions (MIT, James Newton-King).
//! Tokens change before validation; recovery must observe the mutated state
//! even when a close or maximum-depth check fails.

use crate::text::ClrString;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Token {
    None,
    StartObject,
    StartArray,
    StartConstructor,
    PropertyName,
    Comment,
    Integer,
    Float,
    String,
    Boolean,
    Null,
    Undefined,
    Date,
    Raw,
    Bytes,
    EndObject,
    EndArray,
    EndConstructor,
}

impl Token {
    fn starts_container(self) -> bool {
        matches!(
            self,
            Self::StartObject | Self::StartArray | Self::StartConstructor
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Start,
    Complete,
    Property,
    ObjectStart,
    Object,
    ArrayStart,
    Array,
    Closed,
    PostValue,
    ConstructorStart,
    Constructor,
    Error,
    Finished,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Container {
    Object,
    Array,
    Constructor,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Position {
    pub(super) container: Option<Container>,
    pub(super) index: i32,
    pub(super) property: Option<ClrString>,
}

impl Position {
    pub(super) fn new(container: Container) -> Self {
        Self {
            container: Some(container),
            index: -1,
            property: None,
        }
    }
    pub(super) fn increment(&mut self) {
        if matches!(
            self.container,
            Some(Container::Array | Container::Constructor)
        ) {
            self.index = self.index.wrapping_add(1);
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum StateError {
    #[error("maximum depth {0} exceeded")]
    Depth(usize),
    #[error("{token:?} cannot close {actual:?}")]
    Close {
        token: Token,
        actual: Option<Container>,
    },
    #[error("missing object property name")]
    PropertyName,
}

#[derive(Debug)]
pub struct ReaderState {
    state: State,
    token: Token,
    current: Position,
    stack: Vec<Position>,
    max_depth: Option<usize>,
    exceeded_depth: bool,
    multiple: bool,
}

impl Default for ReaderState {
    fn default() -> Self {
        Self::new(Some(64), false)
    }
}

impl ReaderState {
    pub fn new(max_depth: Option<usize>, multiple: bool) -> Self {
        assert!(max_depth.is_none_or(|depth| depth > 0));
        Self {
            state: State::Start,
            token: Token::None,
            current: Position::default(),
            stack: Vec::new(),
            max_depth,
            exceeded_depth: false,
            multiple,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }
    pub fn token(&self) -> Token {
        self.token
    }
    pub fn container(&self) -> Option<Container> {
        self.current.container
    }
    pub fn multiple_content(&self) -> bool {
        self.multiple
    }

    /// PostValue EOF changes only the state; callers still observe the last
    /// token until the following Finished read explicitly publishes None.
    pub fn finish(&mut self) {
        self.state = State::Finished;
    }
    pub fn index(&self) -> i32 {
        self.current.index
    }

    pub fn index_at_depth(&self, depth: usize) -> i32 {
        self.stack.get(depth).unwrap_or(&self.current).index
    }
    pub fn exceeded_depth(&self) -> bool {
        self.exceeded_depth
    }

    pub fn depth(&self) -> usize {
        self.stack.len()
            + usize::from(!self.token.starts_container() && self.current.container.is_some())
    }

    pub fn set(
        &mut self,
        token: Token,
        property: Option<ClrString>,
        update_index: bool,
    ) -> Result<(), StateError> {
        self.token = token;
        let start = match token {
            Token::StartObject => Some((Container::Object, State::ObjectStart)),
            Token::StartArray => Some((Container::Array, State::ArrayStart)),
            Token::StartConstructor => Some((Container::Constructor, State::ConstructorStart)),
            _ => None,
        };
        if let Some((container, state)) = start {
            self.state = state;
            self.current.increment();
            let previous = std::mem::replace(&mut self.current, Position::new(container));
            if previous.container.is_some() {
                self.stack.push(previous);
                if let Some(max) = self
                    .max_depth
                    .filter(|&max| self.depth() + 1 > max && !self.exceeded_depth)
                {
                    self.exceeded_depth = true;
                    return Err(self.reader_error(StateError::Depth(max)));
                }
            }
            return Ok(());
        }
        match token {
            Token::EndObject | Token::EndArray | Token::EndConstructor => {
                let actual = self.current.container;
                self.current = self.stack.pop().unwrap_or_default();
                if self.max_depth.is_some_and(|max| self.depth() <= max) {
                    self.exceeded_depth = false;
                }
                let expected = match token {
                    Token::EndObject => Container::Object,
                    Token::EndArray => Container::Array,
                    _ => Container::Constructor,
                };
                if Some(expected) != actual {
                    return Err(self.reader_error(StateError::Close { token, actual }));
                }
                self.post_value(false);
            }
            Token::PropertyName => {
                self.state = State::Property;
                self.current.property = property;
            }
            Token::None | Token::Comment => {}
            _ => self.post_value(update_index),
        }
        Ok(())
    }

    pub fn post_value(&mut self, update_index: bool) {
        self.state = if self.current.container.is_some() || self.multiple {
            State::PostValue
        } else {
            State::Finished
        };
        if update_index {
            self.current.increment();
        }
    }

    pub fn based_on_container(&mut self) {
        self.state = match self.current.container {
            Some(Container::Object) => State::Object,
            Some(Container::Array) => State::Array,
            Some(Container::Constructor) => State::Constructor,
            None if self.multiple => State::Start,
            None => State::Finished,
        };
    }

    pub fn close(&mut self) {
        self.state = State::Closed;
        self.token = Token::None;
    }

    pub fn path(&self) -> Result<ClrString, StateError> {
        self.path_with_negative_sign(|| ClrString::from("-"))
    }

    /// StringBuilder.Append(int) observes the ambient culture for each negative
    /// index. Keep that live formatting boundary separate from reader.Culture.
    pub fn path_with_negative_sign(
        &self,
        negative_sign: impl FnMut() -> ClrString,
    ) -> Result<ClrString, StateError> {
        if self.current.container.is_none() {
            return Ok(ClrString::empty());
        }
        let include_current = !matches!(
            self.state,
            State::ArrayStart | State::ObjectStart | State::ConstructorStart
        );
        build_path(
            &self.stack,
            include_current.then_some(&self.current),
            negative_sign,
        )
    }

    fn reader_error(&self, error: StateError) -> StateError {
        // JsonReaderException.Create obtains Path before constructing its
        // exception; a malformed null property can fail during that step.
        self.path().err().unwrap_or(error)
    }
}

pub(super) fn build_path(
    stack: &[Position],
    current: Option<&Position>,
    mut negative_sign: impl FnMut() -> ClrString,
) -> Result<ClrString, StateError> {
    // Reader and writer share JsonPosition.BuildPath. Validate all property
    // lengths before appending any index or consulting ambient formatting.
    if stack.iter().chain(current).any(|position| {
        position.container == Some(Container::Object) && position.property.is_none()
    }) {
        return Err(StateError::PropertyName);
    }
    let mut output = Vec::new();
    for position in stack.iter().chain(current) {
        append_path(&mut output, position, &mut negative_sign)?;
    }
    Ok(ClrString::from_utf16(output))
}

fn append_path(
    output: &mut Vec<u16>,
    position: &Position,
    negative_sign: &mut impl FnMut() -> ClrString,
) -> Result<(), StateError> {
    match position.container {
        Some(Container::Object) => {
            let property = position.property.as_ref().ok_or(StateError::PropertyName)?;
            let special = property.utf16_units().any(|c| {
                matches!(
                    c,
                    46 | 32
                        | 39
                        | 47
                        | 34
                        | 91
                        | 93
                        | 40
                        | 41
                        | 9
                        | 10
                        | 13
                        | 12
                        | 8
                        | 92
                        | 0x85
                        | 0x2028
                        | 0x2029
                )
            });
            if special {
                output.extend([91, 39]);
                for unit in property.utf16_units() {
                    match unit {
                        8 => output.extend([92, 98]),
                        9 => output.extend([92, 116]),
                        10 => output.extend([92, 110]),
                        12 => output.extend([92, 102]),
                        13 => output.extend([92, 114]),
                        39 | 92 => output.extend([92, unit]),
                        0..=31 | 0x85 | 0x2028 | 0x2029 => {
                            output.extend([92, 117]);
                            for shift in [12, 8, 4, 0] {
                                let nibble = (unit >> shift) & 15;
                                output.push(if nibble < 10 {
                                    48 + nibble
                                } else {
                                    97 + nibble - 10
                                });
                            }
                        }
                        _ => output.push(unit),
                    }
                }
                output.extend([39, 93]);
            } else {
                if !output.is_empty() {
                    output.push(46);
                }
                output.extend(property.utf16_units());
            }
        }
        Some(Container::Array | Container::Constructor) => {
            output.push(91);
            if position.index < 0 {
                output.extend(negative_sign().utf16_units());
            }
            output.extend(position.index.unsigned_abs().to_string().encode_utf16());
            output.push(93);
        }
        None => {}
    }
    Ok(())
}
