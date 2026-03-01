//! Compare UTF-16 reads and atomic I/O failures against actual .NET StreamReader.

use rfp_core::script::text_reader::TextReader;
use serde::{Deserialize, Serialize};
use std::{
    error::Error,
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    bytes: Vec<u8>,
    max_chunk: usize,
    requests: Vec<usize>,
    error_calls: Vec<usize>,
    zero_calls: Vec<usize>,
    error_at: Option<usize>,
    fail_crossing: bool,
    #[serde(default)]
    operations: Vec<String>,
    #[serde(default)]
    csv: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct ByteRead {
    requested: usize,
    returned: Option<usize>,
    position: usize,
    error: Option<&'static str>,
}
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct CharRead {
    returned: Option<usize>,
    chars: Vec<u16>,
    error: Option<&'static str>,
    tail_untouched: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct ResultTrace {
    reads: Vec<CharRead>,
    byte_reads: Vec<ByteRead>,
    consumed: usize,
}

struct Source {
    case: Case,
    position: usize,
    reads: Vec<ByteRead>,
}
impl Read for Source {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let call = self.reads.len();
        let fail = self.case.error_calls.contains(&call)
            || self.case.error_at.is_some_and(|at| {
                self.position >= at
                    || self.case.fail_crossing && self.position.saturating_add(buffer.len()) > at
            });
        if fail {
            self.reads.push(ByteRead {
                requested: buffer.len(),
                returned: None,
                position: self.position,
                error: Some("IOException"),
            });
            return Err(io::Error::other("injected read failure"));
        }
        let mut read = if self.case.zero_calls.contains(&call) {
            0
        } else {
            buffer.len().min(self.case.bytes.len() - self.position)
        };
        if self.case.max_chunk > 0 {
            read = read.min(self.case.max_chunk);
        }
        buffer[..read].copy_from_slice(&self.case.bytes[self.position..self.position + read]);
        self.position += read;
        self.reads.push(ByteRead {
            requested: buffer.len(),
            returned: Some(read),
            position: self.position,
            error: None,
        });
        Ok(read)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let mut case: Case = serde_json::from_str(&line?)?;
        let requests = std::mem::take(&mut case.requests);
        let operations = std::mem::take(&mut case.operations);
        if case.csv {
            let mut source = Source {
                case,
                position: 0,
                reads: Vec::new(),
            };
            let result = rfp_core::script::read_csv_stream(&mut source);
            let frames = result
                .as_ref()
                .ok()
                .and_then(|script| match script {
                    rfp_core::script::Script::Single(resource) => resource.keyframes.as_ref(),
                    _ => None,
                })
                .map(|frames| {
                    frames
                        .iter()
                        .map(|frame| {
                            serde_json::json!({
                                "Position": format!("{:016x}", frame.position.to_bits()),
                                "Value": format!("{:016x}", frame.value.to_bits()),
                            })
                        })
                        .collect::<Vec<_>>()
                });
            serde_json::to_writer(
                &mut output,
                &serde_json::json!({"Success": result.is_ok(),
                "Frames": frames, "ByteReads": source.reads, "Consumed": source.position}),
            )?;
            output.write_all(b"\n")?;
            continue;
        }
        let mut reader = TextReader::new(Source {
            case,
            position: 0,
            reads: Vec::new(),
        });
        let mut reads = Vec::new();
        for (index, count) in requests.into_iter().enumerate() {
            if operations.get(index).is_some_and(|op| op == "Line") {
                let (returned, chars, error) = match reader.read_line() {
                    Ok(Some(line)) => (Some(line.len()), line, None),
                    Ok(None) => (None, Vec::new(), None),
                    Err(_) => (None, Vec::new(), Some("IOException")),
                };
                reads.push(CharRead {
                    returned,
                    chars,
                    error,
                    tail_untouched: true,
                });
                continue;
            }
            let mut buffer = vec![0xcccc; count];
            reads.push(match reader.read(&mut buffer) {
                Ok(count) => CharRead {
                    returned: Some(count),
                    chars: buffer[..count].to_vec(),
                    error: None,
                    tail_untouched: buffer[count..].iter().all(|&unit| unit == 0xcccc),
                },
                Err(_) => CharRead {
                    returned: None,
                    chars: buffer,
                    error: Some("IOException"),
                    tail_untouched: true,
                },
            });
        }
        let source = reader.into_inner();
        serde_json::to_writer(
            &mut output,
            &ResultTrace {
                reads,
                byte_reads: source.reads,
                consumed: source.position,
            },
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
