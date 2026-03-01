//! Exact LINQ OrderBy permutations, failures and comparer call sequence.

use rfp_core::script::ordering::order_by;
use serde::Deserialize;
use serde_json::json;
use std::{
    cell::RefCell,
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    ids: Vec<usize>,
    matrix: Vec<Vec<i32>>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        if case.ids.iter().any(|&id| id >= case.matrix.len())
            || case.matrix.iter().any(|row| row.len() != case.matrix.len())
        {
            return Err("matrix dimensions do not cover every ID".into());
        }
        let mut values: Vec<_> = case.ids.iter().copied().enumerate().collect();
        let calls = RefCell::new(Vec::new());
        let result = order_by(&mut values, |(_, a), (_, b)| {
            calls.borrow_mut().push([*a, *b]);
            case.matrix[*a][*b].cmp(&0)
        });
        let result = match result {
            Ok(()) => {
                json!({"Order":values.iter().map(|(index, _)| index).collect::<Vec<_>>(), "Error":null, "Calls":calls.into_inner()})
            }
            Err(_) => {
                json!({"Order":null, "Error":"ArgumentException", "Calls":calls.into_inner()})
            }
        };
        serde_json::to_writer(&mut output, &result)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
