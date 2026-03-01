//! Exercise the actual JSON.NET buffer against raw UTF-16 source reads.

use rfp_core::script::json_buffer::{Buffer, ReadChars};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    error::Error,
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Operation {
    op: String,
    value: usize,
    append: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    chars: Vec<u16>,
    max_chunk: usize,
    error_calls: Vec<usize>,
    zero_calls: Vec<usize>,
    operations: Vec<Operation>,
}
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct ReadEvent {
    requested: usize,
    returned: Option<usize>,
    position: usize,
    error: Option<&'static str>,
}
struct Source {
    case: Case,
    position: usize,
    reads: Vec<ReadEvent>,
}
impl ReadChars for Source {
    fn read_chars(&mut self, output: &mut [u16]) -> io::Result<usize> {
        let call = self.reads.len();
        if self.case.error_calls.contains(&call) {
            self.reads.push(ReadEvent {
                requested: output.len(),
                returned: None,
                position: self.position,
                error: Some("IOException"),
            });
            return Err(io::Error::other("injected character read failure"));
        }
        let mut count = if self.case.zero_calls.contains(&call) {
            0
        } else {
            output.len().min(self.case.chars.len() - self.position)
        };
        if self.case.max_chunk > 0 {
            count = count.min(self.case.max_chunk);
        }
        output[..count].copy_from_slice(&self.case.chars[self.position..self.position + count]);
        self.position += count;
        self.reads.push(ReadEvent {
            requested: output.len(),
            returned: Some(count),
            position: self.position,
            error: None,
        });
        Ok(count)
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    let mut output = BufWriter::new(File::create(&args[2])?);
    for line in BufReader::new(File::open(&args[1])?).lines() {
        let mut case: Case = serde_json::from_str(&line?)?;
        let operations = std::mem::take(&mut case.operations);
        let mut buffer = Buffer::new(Source {
            case,
            position: 0,
            reads: Vec::new(),
        });
        let mut states = Vec::new();
        for op in operations {
            let result: io::Result<Value> = match op.op.as_str() {
                "Read" => buffer.read_data(op.append, op.value).map(|n| json!(n)),
                "Ensure" => buffer.ensure(op.value, op.append).map(|v| json!(v)),
                "Comment" | "Keyword" | "KeywordCtor" | "MatchValue" => {
                    use rfp_core::script::json_lex::{self, LexError};
                    let words: [&[u8]; 8] = [
                        b"true",
                        b"false",
                        b"null",
                        b"undefined",
                        b"NaN",
                        b"Infinity",
                        b"-Infinity",
                        b"new",
                    ];
                    let result = if op.op == "Comment" {
                        json_lex::comment(&mut buffer).map(|range| json!(&buffer.chars()[range]))
                    } else if op.op == "MatchValue" {
                        json_lex::match_value(&mut buffer, words[op.value]).map(|v| json!(v))
                    } else {
                        json_lex::literal(&mut buffer, words[op.value], op.op == "KeywordCtor")
                            .map(|v| json!(v))
                    };
                    result.map_err(|error| {
                        let kind = if matches!(error, LexError::Input(_)) {
                            io::ErrorKind::Other
                        } else {
                            io::ErrorKind::InvalidData
                        };
                        io::Error::new(kind, error)
                    })
                }
                "Number" => match rfp_core::script::json_number::scan(&mut buffer) {
                    Ok(range) => Ok(json!(&buffer.chars()[range])),
                    Err(error) => {
                        let kind = if matches!(
                            error,
                            rfp_core::script::json_number::ScanError::Input(_)
                        ) {
                            io::ErrorKind::Other
                        } else {
                            io::ErrorKind::InvalidData
                        };
                        Err(io::Error::new(kind, error))
                    }
                },
                "String" => {
                    let result =
                        rfp_core::script::json_string::read_string(&mut buffer, op.value as u16);
                    match result {
                        Ok(value) => Ok(json!(value)),
                        Err(error) => {
                            let kind = if matches!(
                                error,
                                rfp_core::script::json_string::StringError::Input(_)
                            ) {
                                io::ErrorKind::Other
                            } else {
                                io::ErrorKind::InvalidData
                            };
                            Err(io::Error::new(kind, error))
                        }
                    }
                }
                "Shift" => {
                    buffer.shift_if_needed();
                    Ok(Value::Null)
                }
                "Advance" => {
                    buffer.advance(op.value.min(buffer.chars().len() - buffer.position()));
                    Ok(Value::Null)
                }
                _ => return Err("unknown buffer operation".into()),
            };
            let (value, error) = match result {
                Ok(value) => (value, None),
                Err(error) => (
                    Value::Null,
                    Some(if error.kind() == io::ErrorKind::InvalidData {
                        "JsonReaderException"
                    } else {
                        "IOException"
                    }),
                ),
            };
            states.push(
                json!({"Result": value, "Error": error, "Position": buffer.position(),
                "LineStart": buffer.line_start(), "LineNumber": buffer.line_number(), "Capacity": buffer.capacity(),
                "Eof": buffer.is_end_of_file(), "Chars": buffer.chars()}),
            );
        }
        let source = buffer.into_inner();
        serde_json::to_writer(
            &mut output,
            &json!({"States": states, "Reads": source.reads, "Position": source.position}),
        )?;
        writeln!(output)?;
    }
    output.flush()?;
    Ok(())
}
