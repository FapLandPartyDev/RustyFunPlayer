//! Configured Funscript immutable-model deserialization. This follows the
//! original JSON.NET creator/list control flow instead of building a generic
//! JSON tree and attempting conversions after recovery has already moved on.

use std::collections::HashMap;

use super::{
    json_buffer::ReadChars,
    json_reader::{DateParser, ReadError, Reader, Value as TokenValue},
    json_state::{StateError, Token},
    json_trace::TraceError,
};
use crate::text::ClrString;

mod model;
mod resource;
use model::Type;
pub use model::{Model, Object, ObjectId, Record, Value};
pub use resource::build_resources;

/// Value.ToString for metadata observes ambient CLR culture, independently of
/// the invariant number grammar. The runtime must supply that live boundary.
pub trait MetadataFormatter<D> {
    type Error: std::error::Error + Send + Sync + 'static;
    fn format(&mut self, value: &TokenValue<D>) -> Result<Option<ClrString>, Self::Error>;
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub handle_json_errors: bool,
    /// Select semantic trace effects, including reference-info logging. Trace
    /// text rendering/log delivery remain a separate implementation boundary.
    pub trace: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            handle_json_errors: true,
            trace: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error(transparent)]
    Reader(#[from] ReadError),
    #[error("metadata conversion failed: {0}")]
    Formatting(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("{0}")]
    Serialization(&'static str),
    #[error("Object reference not set to an instance of an object.")]
    NullReference,
    #[error("value cannot be added to this typed collection")]
    Argument,
    #[error("creator argument has an incompatible runtime type")]
    InvalidCast,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfiguredError {
    #[error(transparent)]
    Deserialize(#[from] ModelError),
    #[error(transparent)]
    Resource(#[from] super::ReadError),
}

impl ModelError {
    fn is_json(&self) -> bool {
        match self {
            Self::Serialization(_) => true,
            Self::Reader(error) => !matches!(
                error.kind(),
                ReadError::Input(_)
                    | ReadError::Date(_)
                    | ReadError::State(StateError::PropertyName)
                    | ReadError::Trace(
                        TraceError::Name(_) | TraceError::Path(StateError::PropertyName)
                    )
            ),
            _ => false,
        }
    }
}

#[derive(Debug)]
pub struct Diagnostic {
    pub error: String,
    pub path: ClrString,
    pub index: Option<i32>,
    pub handled: bool,
}

#[derive(Debug)]
pub struct Deserializer<R, D: DateParser, F> {
    reader: Reader<R, D>,
    formatter: F,
    options: Options,
    model: Model,
    references: HashMap<ClrString, ObjectId>,
    reverse: HashMap<ObjectId, ClrString>,
    diagnostics: Vec<Diagnostic>,
}

impl<R: ReadChars, D: DateParser, F: MetadataFormatter<D::Date>> Deserializer<R, D, F> {
    pub fn new(reader: Reader<R, D>, formatter: F, options: Options) -> Self {
        Self {
            reader: if options.trace {
                reader.with_trace_state()
            } else {
                reader
            },
            formatter,
            options,
            model: Model::default(),
            references: HashMap::new(),
            reverse: HashMap::new(),
            diagnostics: Vec::new(),
        }
    }

    pub fn reader(&self) -> &Reader<R, D> {
        &self.reader
    }
    pub fn model(&self) -> &Model {
        &self.model
    }
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
    pub fn into_parts(self) -> (Reader<R, D>, Model) {
        (self.reader, self.model)
    }

    /// Keep acquisition, configured recovery and resource construction in one
    /// read. Diagnostics and the final cursor remain available on this reader,
    /// including after either deserialization or resource construction fails.
    pub fn deserialize_resources(
        &mut self,
        axes: &[crate::axis::AxisId],
        origin: super::Origin,
    ) -> Result<super::Script, ConfiguredError> {
        let root = self.deserialize()?;
        Ok(build_resources(&self.model, root, axes, origin)?)
    }

    /// The application handles only JSON exceptions. Native conversion and IO
    /// errors still escape to FunscriptReader's outer failure boundary.
    pub fn deserialize(&mut self) -> Result<Option<ObjectId>, ModelError> {
        self.references.clear();
        self.reverse.clear();
        self.diagnostics.clear();
        match self.root() {
            Ok(value) => Ok(value),
            Err(error) => {
                if self.handled(&error, None)? {
                    Ok(None)
                } else {
                    Err(error)
                }
            }
        }
    }

    fn root(&mut self) -> Result<Option<ObjectId>, ModelError> {
        if self.reader.state().token() == Token::None
            && !self.read_for(Type::Record(Record::Script))?
        {
            return Ok(None);
        }
        match self.value(Type::Record(Record::Script))? {
            Value::Null => Ok(None),
            Value::Object(id) => Ok(Some(id)),
            _ => Err(ModelError::InvalidCast),
        }
        // CheckAdditionalContent=false: do not read beyond a completed root.
    }

    fn read_for(&mut self, kind: Type) -> Result<bool, ModelError> {
        match kind {
            Type::Double => {
                self.reader.read_as_double()?;
                Ok(self.reader.state().token() != Token::None)
            }
            Type::String => {
                self.reader.read_as_string()?;
                Ok(self.reader.state().token() != Token::None)
            }
            _ => Ok(self.reader.read_content()?),
        }
    }

    fn asserted(&mut self) -> Result<(), ModelError> {
        if self.reader.read()? {
            Ok(())
        } else {
            Err(ModelError::Serialization(
                "Unexpected end while deserializing object.",
            ))
        }
    }

    fn formatted(&mut self) -> Result<Option<ClrString>, ModelError> {
        self.formatter
            .format(self.reader.value())
            .map_err(|error| ModelError::Formatting(Box::new(error)))
    }

    fn value(&mut self, kind: Type) -> Result<Value, ModelError> {
        loop {
            match self.reader.state().token() {
                Token::StartObject => return self.object(kind),
                Token::StartArray => return self.list(kind, None),
                Token::Null | Token::Undefined => return self.ensure(kind, Value::Null),
                Token::String | Token::StartConstructor => {
                    let text = match self.reader.value() {
                        TokenValue::Text(text) => text.clone(),
                        _ => return Err(ModelError::NullReference),
                    };
                    if self.reader.state().token() == Token::String
                        && text.utf16_len() == 0
                        && matches!(kind, Type::Record(_) | Type::List(_))
                    {
                        return Ok(Value::Null);
                    }
                    return self.ensure(kind, Value::Text(text));
                }
                Token::Float => {
                    let value = match self.reader.value() {
                        TokenValue::Float(value) => *value,
                        _ => return Err(ModelError::InvalidCast),
                    };
                    return self.ensure(kind, Value::Double(value));
                }
                Token::Integer | Token::Boolean | Token::Date => {
                    return Err(ModelError::Serialization(
                        "Error converting value to the requested type.",
                    ));
                }
                Token::Comment => {
                    if !self.reader.read()? {
                        return Err(ModelError::Serialization(
                            "Unexpected end when deserializing object.",
                        ));
                    }
                }
                _ => {
                    return Err(ModelError::Serialization(
                        "Unexpected token while deserializing object.",
                    ));
                }
            }
        }
    }

    fn ensure(&self, kind: Type, value: Value) -> Result<Value, ModelError> {
        match (kind, value) {
            (Type::Record(_) | Type::List(_) | Type::String, Value::Null) => Ok(Value::Null),
            (Type::String, Value::Text(text)) => Ok(Value::Text(text)),
            (Type::Double, Value::Double(value)) => Ok(Value::Double(value)),
            (Type::Span, Value::Text(text)) => text
                .as_str()
                .and_then(super::timespan::parse)
                .map(Value::Span)
                .ok_or(ModelError::Serialization(
                    "Error converting value to TimeSpan.",
                )),
            _ => Err(ModelError::Serialization(
                "Error converting value to the requested type.",
            )),
        }
    }

    fn object(&mut self, kind: Type) -> Result<Value, ModelError> {
        self.asserted()?;
        let mut id = None;
        while let (Token::PropertyName, TokenValue::Text(name)) =
            (self.reader.state().token(), self.reader.value())
        {
            let property = name.clone();
            match property.as_str() {
                Some("$ref") => {
                    self.asserted()?;
                    if !matches!(self.reader.state().token(), Token::String | Token::Null) {
                        return Err(ModelError::Serialization(
                            "JSON reference must have a string or null value.",
                        ));
                    }
                    let reference = self.formatted()?;
                    self.asserted()?;
                    if let Some(reference) = reference {
                        if self.reader.state().token() == Token::PropertyName {
                            return Err(ModelError::Serialization(
                                "Additional content in JSON reference object.",
                            ));
                        }
                        let value = self.references.get(&reference).copied();
                        if value.is_none() && self.options.trace {
                            return Err(ModelError::NullReference);
                        }
                        return Ok(value.map_or(Value::Null, Value::Object));
                    }
                }
                Some("$type") => {
                    self.asserted()?;
                    self.formatted()?.ok_or(ModelError::NullReference)?;
                    // TypeNameHandling.None still consumes and converts the name.
                    self.asserted()?;
                }
                Some("$id") => {
                    self.asserted()?;
                    id = self.formatted()?;
                    self.asserted()?;
                }
                Some("$values") => {
                    self.asserted()?;
                    let result = self.list(kind, id)?;
                    self.asserted()?;
                    return Ok(result);
                }
                _ => break,
            }
        }
        match kind {
            Type::Record(record) => self.record(record, id),
            Type::Double | Type::String | Type::Span => {
                let is_value = self.reader.state().token() == Token::PropertyName
                    && matches!(self.reader.value(),TokenValue::Text(name) if name.as_str() == Some("$value"));
                if !is_value {
                    return Err(ModelError::Serialization(
                        "Cannot deserialize JSON object into the requested primitive.",
                    ));
                }
                self.asserted()?;
                if self.reader.state().token() == Token::StartObject {
                    return Err(ModelError::Serialization(
                        "Unexpected object when deserializing primitive value.",
                    ));
                }
                let value = self.value(kind)?;
                self.asserted()?;
                Ok(value)
            }
            _ => Err(ModelError::Serialization(
                "Cannot deserialize JSON object into the requested collection.",
            )),
        }
    }

    fn record(&mut self, record: Record, id: Option<ClrString>) -> Result<Value, ModelError> {
        let mut fields = record.defaults();
        let mut finished = false;
        loop {
            match self.reader.state().token() {
                Token::PropertyName => {
                    let field = match self.reader.value() {
                        TokenValue::Text(name) => record.field(name),
                        _ => return Err(ModelError::NullReference),
                    };
                    if let Some((index, kind)) = field {
                        if !self.read_for(kind)? {
                            return Err(ModelError::Serialization(
                                "Unexpected end when setting a member's value.",
                            ));
                        }
                        fields[index] = self.value(kind)?;
                    } else {
                        self.asserted()?;
                        self.reader.skip()?;
                    }
                }
                Token::Comment => {}
                Token::EndObject => {
                    finished = true;
                    break;
                }
                _ => {
                    return Err(ModelError::Serialization(
                        "Unexpected token when deserializing object.",
                    ));
                }
            }
            if !self.reader.read()? {
                break;
            }
        }
        if !finished {
            self.unexpected_end("Unexpected end when deserializing object.")?;
        }
        for (value, (_, kind)) in fields.iter_mut().zip(record.fields()) {
            if matches!(value, Value::Null) {
                *value = match kind {
                    Type::Double => Value::Double(0.0),
                    Type::Span => Value::Span(crate::time::TimeSpan::from_ticks(0)),
                    _ => Value::Null,
                };
            }
            if !self.valid_slot(value, *kind) {
                return Err(ModelError::InvalidCast);
            }
        }
        let object = self.model.add(Object::Record {
            kind: record,
            fields,
        });
        if let Some(id) = id {
            self.register(id, object)?;
        }
        Ok(Value::Object(object))
    }

    fn valid_slot(&self, value: &Value, kind: Type) -> bool {
        match value {
            Value::Null => matches!(kind, Type::Record(_) | Type::List(_) | Type::String),
            Value::Double(_) => kind == Type::Double,
            Value::Span(_) => kind == Type::Span,
            Value::Text(_) => kind == Type::String,
            Value::Object(id) => self.model.has_type(*id, kind),
        }
    }

    fn list(&mut self, kind: Type, id: Option<ClrString>) -> Result<Value, ModelError> {
        // CreateList also runs directly from $values. The original does not
        // require StartArray there; malformed values enter list recovery.
        let Type::List(item) = kind else {
            return Err(ModelError::Serialization(
                "Cannot deserialize JSON array into the requested type.",
            ));
        };
        let object = self.model.add(Object::List {
            item,
            values: Vec::new(),
        });
        if let Some(id) = id {
            self.register(id, object)?;
        }
        let depth = self.reader.state().depth();
        let mut previous_error = None;
        let mut finished = false;
        loop {
            let step = (|| {
                if !self.read_for(Type::Record(item))? {
                    return Ok(false);
                }
                if self.reader.state().token() == Token::EndArray {
                    finished = true;
                    return Ok(false);
                }
                if self.reader.state().token() == Token::Comment {
                    return Ok(true);
                }
                let value = self.value(Type::Record(item))?;
                if !self.valid_slot(&value, Type::Record(item)) {
                    return Err(ModelError::Argument);
                }
                if let Some(Object::List { values, .. }) = self.model.objects.get_mut(object.0) {
                    values.push(value);
                }
                Ok(true)
            })();
            match step {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => {
                    // GetPosition is nonvirtual on JsonReader. TraceJsonReader
                    // forwards the public reader view, but its inherited
                    // private position remains the default index zero.
                    let index = if self.reader.trace_state().is_some() {
                        0
                    } else {
                        self.reader.state().index_at_depth(depth)
                    };
                    if !self.handled(&error, Some(index))? {
                        return Err(error);
                    }
                    self.reader.skip()?;
                    while self.reader.state().depth() > depth + 1 {
                        if !self.reader.read()? {
                            break;
                        }
                    }
                    if previous_error == Some(index) {
                        return Err(ModelError::Serialization(
                            "Infinite loop detected from error handling.",
                        ));
                    }
                    previous_error = Some(index);
                }
            }
        }
        if !finished {
            self.unexpected_end("Unexpected end when deserializing array.")?;
        }
        Ok(Value::Object(object))
    }

    fn unexpected_end(&mut self, message: &'static str) -> Result<(), ModelError> {
        let error = ModelError::Serialization(message);
        if self.handled(&error, None)? {
            Ok(())
        } else {
            Err(error)
        }
    }

    fn handled(&mut self, error: &ModelError, index: Option<i32>) -> Result<bool, ModelError> {
        let path = self.reader.state().path().map_err(ReadError::State)?;
        let handled = self.options.handle_json_errors && error.is_json();
        self.diagnostics.push(Diagnostic {
            error: error.to_string(),
            path,
            index,
            handled,
        });
        Ok(handled)
    }

    fn register(&mut self, id: ClrString, object: ObjectId) -> Result<(), ModelError> {
        if self.references.contains_key(&id) {
            return Err(ModelError::Serialization(
                "Error reading object reference ID: duplicate ID.",
            ));
        }
        // JSON.NET explicitly uses ReferenceEqualsEqualityComparer here,
        // including for distinct records whose field values compare equal.
        if self
            .reverse
            .get(&object)
            .is_some_and(|previous| *previous != id)
        {
            return Err(ModelError::Serialization(
                "Error reading object reference ID: duplicate object.",
            ));
        }
        self.reverse.insert(object, id.clone());
        self.references.insert(id, object);
        Ok(())
    }
}
