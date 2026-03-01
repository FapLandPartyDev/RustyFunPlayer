//! Compare original token/container transitions, including error-side mutations.

use rfp_core::{
    script::json_state::{ReaderState, StateError, Token},
    text::ClrString,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Operation {
    op: String,
    token: Option<String>,
    name: Option<Vec<u16>>,
    update_index: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    max_depth: Option<usize>,
    multiple: bool,
    operations: Vec<Operation>,
    negative_sign: Option<Vec<u16>>,
}

fn token(name: &str) -> Result<Token, &'static str> {
    Ok(match name {
        "None" => Token::None,
        "StartObject" => Token::StartObject,
        "StartArray" => Token::StartArray,
        "StartConstructor" => Token::StartConstructor,
        "PropertyName" => Token::PropertyName,
        "Comment" => Token::Comment,
        "Integer" => Token::Integer,
        "Float" => Token::Float,
        "String" => Token::String,
        "Boolean" => Token::Boolean,
        "Null" => Token::Null,
        "Undefined" => Token::Undefined,
        "Date" => Token::Date,
        "Raw" => Token::Raw,
        "Bytes" => Token::Bytes,
        "EndObject" => Token::EndObject,
        "EndArray" => Token::EndArray,
        "EndConstructor" => Token::EndConstructor,
        _ => return Err("unknown token"),
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    let mut output = BufWriter::new(File::create(&args[2])?);
    for line in BufReader::new(File::open(&args[1])?).lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let mut reader = ReaderState::new(case.max_depth, case.multiple);
        let negative_sign = case
            .negative_sign
            .map(ClrString::from_utf16)
            .unwrap_or_else(|| ClrString::from("-"));
        let mut states = Vec::new();
        for op in case.operations {
            let result = match op.op.as_str() {
                "Set" => reader.set(
                    token(op.token.as_deref().ok_or("missing token")?)?,
                    op.name.map(ClrString::from_utf16),
                    op.update_index,
                ),
                "Post" => {
                    reader.post_value(op.update_index);
                    Ok(())
                }
                "Base" => {
                    reader.based_on_container();
                    Ok(())
                }
                "Close" => {
                    reader.close();
                    Ok(())
                }
                _ => return Err("unknown state operation".into()),
            };
            let (path, path_error) = match reader.path_with_negative_sign(|| negative_sign.clone())
            {
                Ok(path) => (Some(path.utf16_units().collect::<Vec<_>>()), None),
                Err(_) => (None, Some("NullReferenceException")),
            };
            states.push(
                json!({"Error": result.err().map(|error| if matches!(error, StateError::PropertyName) { "NullReferenceException" } else { "JsonReaderException" }), "Path": path,
                "PathError": path_error, "Depth": reader.depth(), "Index": reader.index(),
                "Exceeded": reader.exceeded_depth(), "State": format!("{:?}", reader.state()),
                "Token": format!("{:?}", reader.token())}),
            );
        }
        serde_json::to_writer(&mut output, &states)?;
        writeln!(output)?;
    }
    output.flush()?;
    Ok(())
}
