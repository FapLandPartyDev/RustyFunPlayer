//! Private immutable Funscript record shapes and reference identities. Lists
//! publish their identity before population; record identities publish only
//! after the parameterized creator has validated all slots.

use crate::{
    text::{ClrString, ordinal},
    time::TimeSpan,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ObjectId(pub usize);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Record {
    Script,
    Action,
    Axis,
    Metadata,
    Chapter,
    Bookmark,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Type {
    Record(Record),
    List(Record),
    Double,
    String,
    Span,
}

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Double(f64),
    Text(ClrString),
    Span(TimeSpan),
    Object(ObjectId),
}

#[derive(Debug)]
pub enum Object {
    Record { kind: Record, fields: Vec<Value> },
    List { item: Record, values: Vec<Value> },
}

#[derive(Debug, Default)]
pub struct Model {
    pub(super) objects: Vec<Object>,
}

impl Model {
    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        self.objects.get(id.0)
    }

    pub(super) fn add(&mut self, object: Object) -> ObjectId {
        let id = ObjectId(self.objects.len());
        self.objects.push(object);
        id
    }

    pub(super) fn has_type(&self, id: ObjectId, expected: Type) -> bool {
        match (self.object(id), expected) {
            (Some(Object::Record { kind, .. }), Type::Record(expected)) => *kind == expected,
            (Some(Object::List { item, .. }), Type::List(expected)) => *item == expected,
            _ => false,
        }
    }
}

impl Record {
    pub(super) fn fields(self) -> &'static [(&'static str, Type)] {
        use Type::{Double, List, Record as Object, Span, String};
        match self {
            Self::Script => &[
                ("Actions", List(Self::Action)),
                ("Axes", List(Self::Axis)),
                ("Metadata", Object(Self::Metadata)),
            ],
            Self::Action => &[("At", Double), ("Pos", Double)],
            Self::Axis => &[("Id", String), ("Actions", List(Self::Action))],
            Self::Metadata => &[
                ("Chapters", List(Self::Chapter)),
                ("Bookmarks", List(Self::Bookmark)),
            ],
            Self::Chapter => &[("Name", String), ("StartTime", Span), ("EndTime", Span)],
            Self::Bookmark => &[("Name", String), ("Time", Span)],
        }
    }

    pub(super) fn field(self, name: &ClrString) -> Option<(usize, Type)> {
        let fields = self.fields();
        fields
            .iter()
            .position(|(wire, _)| name.utf16_units().eq(wire.encode_utf16()))
            .or_else(|| {
                fields.iter().position(|(wire, _)| {
                    ordinal::equals_utf16(name.utf16_units(), wire.encode_utf16())
                })
            })
            .map(|index| (index, fields[index].1))
    }

    pub(super) fn defaults(self) -> Vec<Value> {
        self.fields()
            .iter()
            .map(|(_, kind)| match kind {
                Type::Double => Value::Double(0.0),
                Type::Span => Value::Span(TimeSpan::from_ticks(0)),
                _ => Value::Null,
            })
            .collect()
    }
}
