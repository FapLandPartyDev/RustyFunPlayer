//! Deterministic update cadence with deferred UI callbacks and failing observers.

use rfp_core::{
    axis::AxisId,
    playback::{CadenceError, CadenceEvent, Engine, UpdateCadence},
    time::TimeSpanError,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Step {
    elapsed: String,
    position: String,
    duration: String,
    start: Option<String>,
    end: Option<String>,
    playing: bool,
    dirty: bool,
    visible: bool,
    flush: bool,
    throw_ui: bool,
    throw_seek: bool,
}

fn number(bits: &str) -> Result<f64, std::num::ParseIntError> {
    u64::from_str_radix(bits, 16).map(f64::from_bits)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    let axes = [AxisId::STROKE, "R0".parse()?];
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let mut engine = Engine::new(axes.map(|id| (id, 0.0)))?;
        let mut cadence = UpdateCadence::default();
        let mut queued = 0;
        let mut snapshots = Vec::new();
        for step in case.steps {
            engine.media_position = number(&step.position)?;
            engine.media_duration = number(&step.duration)?;
            engine.playing = step.playing;
            engine.media_loop.clear();
            engine
                .media_loop
                .set_start(step.start.as_deref().map(number).transpose()?);
            engine
                .media_loop
                .set_end(step.end.as_deref().map(number).transpose()?);
            let mut events = Vec::<Value>::new();
            let result = cadence.after_tick(
                number(&step.elapsed)?,
                &mut engine,
                step.dirty,
                |_, event| {
                    let throws = match event {
                        CadenceEvent::RefreshUi => {
                            events.push(json!({"Kind":"Ui"}));
                            if !step.throw_ui {
                                queued += 1;
                            }
                            step.throw_ui
                        }
                        CadenceEvent::Seek(time) => {
                            events.push(json!({"Kind":"Seek", "Ticks":time.ticks()}));
                            step.throw_seek
                        }
                    };
                    if throws {
                        Err("InvalidOperationException")
                    } else {
                        Ok(())
                    }
                },
            );
            let (sleep, error) = match result {
                Ok(sleep) => (Some(sleep), None),
                Err(error) => (
                    None,
                    Some(match error {
                        CadenceError::Observer(name) => name,
                        CadenceError::ReversedSeekBounds
                        | CadenceError::MediaTime(TimeSpanError::NotANumber) => "ArgumentException",
                        CadenceError::MediaTime(TimeSpanError::Overflow) => "OverflowException",
                    }),
                ),
            };
            let mut notifications = Vec::<String>::new();
            if step.flush {
                for _ in 0..queued {
                    if step.visible {
                        for axis in axes {
                            notifications
                                .extend([format!("{axis}.InsideScript"), format!("{axis}.Value")]);
                        }
                    }
                    notifications.extend([
                        "IsSyncing".into(),
                        "SyncProgress".into(),
                        "MediaPosition".into(),
                    ]);
                }
                queued = 0;
            }
            snapshots.push(json!({"Sleep":sleep,"Error":error,"Events":events,"Queued":queued,"Notifications":notifications}));
        }
        serde_json::to_writer(&mut output, &snapshots)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
