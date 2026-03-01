//! Case-insensitive JSON.NET field matching without allocating a lowercase key per action.

use std::fmt;

use serde::{
    Deserialize, Deserializer,
    de::{self, IgnoredAny, MapAccess, Visitor},
};

use super::{number::Number, timespan::TimeSpan};

/// JSON.NET's ReadAsString accepts null and primitive lexemes, but rejects undefined.
#[derive(Debug, Default)]
pub(super) struct Text(pub Option<String>);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TextVisitor;
        impl Visitor<'_> for TextVisitor {
            type Value = Text;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a nullable string")
            }
            fn visit_unit<E: de::Error>(self) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Text, E> {
                Ok(Text(Some(text.to_owned())))
            }
            fn visit_string<E: de::Error>(self, text: String) -> Result<Text, E> {
                Ok(Text(Some(text)))
            }
        }
        deserializer.deserialize_string(TextVisitor)
    }
}

macro_rules! record {
    ($name:ident { $($field:ident: $kind:ty => $variant:ident($wire:literal)),* $(,)? }) => {
        #[derive(Debug, Default)]
        pub(super) struct $name { $(pub $field: $kind),* }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                enum Field { $($variant,)* Unknown }
                impl<'de> Deserialize<'de> for Field {
                    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                        struct KeyVisitor;
                        impl Visitor<'_> for KeyVisitor {
                            type Value = Field;
                            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("a property name") }
                            fn visit_str<E: de::Error>(self, key: &str) -> Result<Field, E> {
                                $(if key.eq_ignore_ascii_case($wire) { return Ok(Field::$variant); })*
                                Ok(Field::Unknown)
                            }
                        }
                        deserializer.deserialize_identifier(KeyVisitor)
                    }
                }
                struct RecordVisitor;
                impl<'de> Visitor<'de> for RecordVisitor {
                    type Value = $name;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("an object") }
                    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<$name, M::Error> {
                        let mut result = $name::default();
                        while let Some(field) = map.next_key()? {
                            match field {
                                $(Field::$variant => result.$field = map.next_value()?,)*
                                Field::Unknown => { let _ = map.next_value::<IgnoredAny>()?; }
                            }
                        }
                        Ok(result)
                    }
                }
                deserializer.deserialize_map(RecordVisitor)
            }
        }
    }
}

record!(RawScript {
    actions: Option<Vec<Option<RawAction>>> => Actions("actions"),
    axes: Option<Vec<Option<RawAxis>>> => Axes("axes"),
    channels: Option<RawChannels> => Channels("channels"),
    channel: Text => Channel("channel"),
    metadata: Option<RawMetadata> => Metadata("metadata"),
});
record!(RawAction { at: Number => At("at"), pos: Number => Pos("pos") });
record!(RawAxis { id: Text => Id("id"), actions: Option<Vec<Option<RawAction>>> => Actions("actions") });
record!(RawChannel { actions: Option<Vec<Option<RawAction>>> => Actions("actions") });
record!(RawMetadata {
    chapters: Option<Vec<Option<RawChapter>>> => Chapters("chapters"),
    bookmarks: Option<Vec<Option<RawBookmark>>> => Bookmarks("bookmarks"),
});
record!(RawChapter {
    name: Text => Name("name"), start: TimeSpan => Start("startTime"), end: TimeSpan => End("endTime"),
});
record!(RawBookmark { name: Text => Name("name"), time: TimeSpan => Time("time") });

/// Funscript 2.0 channels in document order; JSON.NET-style duplicates stay for last-wins.
#[derive(Debug, Default)]
pub(super) struct RawChannels(pub Vec<(String, Option<RawChannel>)>);

impl<'de> Deserialize<'de> for RawChannels {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ChannelsVisitor;
        impl<'de> Visitor<'de> for ChannelsVisitor {
            type Value = RawChannels;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of channels")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<RawChannels, M::Error> {
                let mut channels = Vec::new();
                while let Some(name) = map.next_key::<String>()? {
                    channels.push((name, map.next_value()?));
                }
                Ok(RawChannels(channels))
            }
        }
        deserializer.deserialize_map(ChannelsVisitor)
    }
}
