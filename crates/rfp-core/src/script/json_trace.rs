//! JsonTextWriter's token/scope transitions used by TraceJsonReader. Tracing
//! participates in deserialization: a successful or false read can still fail
//! while mirroring its token. Text rendering and log delivery are separate.
//! Source: Newtonsoft.Json13.0.3 JsonWriter (MIT, James Newton-King).

use super::json_state::{Container, Position, StateError, Token, build_path};
use crate::text::ClrString;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum State {
    #[default]
    Start,
    Property,
    ObjectStart,
    Object,
    ArrayStart,
    Array,
    ConstructorStart,
    Constructor,
    Closed,
    Error,
}

#[derive(Debug, thiserror::Error)]
pub enum TraceError {
    #[error("Token {token:?} in state {state:?} would result in an invalid JSON object.")]
    Invalid {
        token: Token,
        state: State,
        path: ClrString,
    },
    #[error("No token to close.")]
    NoClose { path: ClrString },
    #[error(transparent)]
    Path(#[from] StateError),
    #[error("a name is required for {0:?}")]
    Name(Token),
}

#[derive(Debug, Default)]
pub struct TraceState {
    state: State,
    current: Position,
    stack: Vec<Position>,
}

impl TraceState {
    pub fn state(&self) -> State {
        self.state
    }
    pub fn top(&self) -> usize {
        self.stack.len() + usize::from(self.current.container.is_some())
    }
    pub fn index(&self) -> i32 {
        self.current.index
    }

    pub fn path(&self) -> Result<ClrString, StateError> {
        self.path_with_negative_sign(|| ClrString::from("-"))
    }

    pub fn path_with_negative_sign(
        &self,
        negative_sign: impl FnMut() -> ClrString,
    ) -> Result<ClrString, StateError> {
        if self.current.container.is_none() {
            return Ok(ClrString::empty());
        }
        let inside = !matches!(
            self.state,
            State::ArrayStart | State::ConstructorStart | State::ObjectStart
        );
        build_path(&self.stack, inside.then_some(&self.current), negative_sign)
    }

    pub fn container_path(&self) -> Result<ClrString, StateError> {
        if self.current.container.is_none() || self.stack.is_empty() {
            return Ok(ClrString::empty());
        }
        build_path(&self.stack, None, || ClrString::from("-"))
    }

    /// Mirror one acquired reader token. None is a no-op, including after EOF;
    /// failed acquisitions must not call this method.
    pub fn write(&mut self, token: Token, name: Option<&ClrString>) -> Result<(), TraceError> {
        match token {
            Token::None => Ok(()),
            Token::StartObject | Token::StartArray | Token::StartConstructor => {
                if token == Token::StartConstructor && name.is_none() {
                    return Err(TraceError::Name(token));
                }
                self.current.increment();
                self.complete(token)?;
                let container = match token {
                    Token::StartObject => Container::Object,
                    Token::StartArray => Container::Array,
                    _ => Container::Constructor,
                };
                let parent = std::mem::replace(&mut self.current, Position::new(container));
                if parent.container.is_some() {
                    self.stack.push(parent);
                }
                Ok(())
            }
            Token::PropertyName => {
                let name = name.ok_or(TraceError::Name(token))?;
                self.current.property = Some(name.clone());
                self.complete(token)
            }
            Token::Comment => self.complete(token),
            Token::EndObject => self.close(Container::Object),
            Token::EndArray => self.close(Container::Array),
            Token::EndConstructor => self.close(Container::Constructor),
            _ => {
                self.current.increment();
                // WriteToken(Raw) uses WriteRawValue, whose transition is
                // Undefined; it does not use the unvalidated WriteRaw method.
                self.complete(if token == Token::Raw {
                    Token::Undefined
                } else {
                    token
                })
            }
        }
    }

    fn complete(&mut self, token: Token) -> Result<(), TraceError> {
        use State::*;
        let next = match token {
            Token::StartObject | Token::StartArray | Token::StartConstructor => {
                if matches!(
                    self.state,
                    Start | Property | ArrayStart | Array | ConstructorStart | Constructor
                ) {
                    match token {
                        Token::StartObject => ObjectStart,
                        Token::StartArray => ArrayStart,
                        _ => ConstructorStart,
                    }
                } else {
                    Error
                }
            }
            Token::PropertyName => {
                if matches!(self.state, Start | ObjectStart | Object) {
                    Property
                } else {
                    Error
                }
            }
            Token::Comment => match self.state {
                ConstructorStart => Constructor,
                Closed | Error => Error,
                state => state,
            },
            _ => match self.state {
                Start => Start,
                Property => Object,
                ArrayStart | Array => Array,
                ConstructorStart | Constructor => Constructor,
                _ => Error,
            },
        };
        if next == Error {
            return Err(TraceError::Invalid {
                token,
                state: self.state,
                path: self.container_path()?,
            });
        }
        self.state = next;
        Ok(())
    }

    fn close(&mut self, container: Container) -> Result<(), TraceError> {
        let levels = if self.current.container == Some(container) {
            1
        } else {
            // The original search runs from the oldest stack entry. Preserve
            // which repeated outer container it selects on malformed input.
            match self
                .stack
                .iter()
                .position(|position| position.container == Some(container))
            {
                Some(index) => self.stack.len() - index + 1,
                None => {
                    return Err(TraceError::NoClose {
                        path: self.container_path()?,
                    });
                }
            }
        };
        for _ in 0..levels {
            self.current = self.stack.pop().unwrap_or_default();
            if self.state == State::Property {
                // Pop precedes the implicit null. That null can advance the
                // parent's array index before the closing scope is committed.
                self.write(Token::Null, None)?;
            }
            self.state = match self.current.container {
                Some(Container::Object) => State::Object,
                Some(Container::Array | Container::Constructor) => State::Array,
                None => State::Start,
            };
        }
        Ok(())
    }
}
