//! Original seek/gap/loop commands with controlled raw script state.

use rfp_core::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    playback::{Engine, MediaSeekError},
    script::{Chapter, Chapters, Resource},
    time::TimeSpanError,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
    sync::Arc,
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    scripts: Vec<Option<Script>>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Script {
    frames: Option<Vec<[String; 2]>>,
    chapters: Option<Vec<[String; 2]>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Step {
    command: String,
    duration: String,
    position: String,
    argument: String,
    other: String,
    indices: Vec<i32>,
    axes: Option<Vec<usize>>,
    only_before: bool,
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
        let mut engine = Engine::new(axes.map(|id| (id, 0.5)))?;
        for (axis, script) in axes.into_iter().zip(case.scripts) {
            if let Some(script) = script {
                let keyframes = script
                    .frames
                    .map(|frames| {
                        frames
                            .into_iter()
                            .map(|frame| Ok(Keyframe::new(number(&frame[0])?, number(&frame[1])?)))
                            .collect::<Result<Vec<_>, std::num::ParseIntError>>()
                    })
                    .transpose()?;
                let chapters = script
                    .chapters
                    .map(|chapters| {
                        chapters
                            .into_iter()
                            .map(|chapter| {
                                Ok(Chapter {
                                    name: None,
                                    start: number(&chapter[0])?,
                                    end: number(&chapter[1])?,
                                })
                            })
                            .collect::<Result<Vec<_>, std::num::ParseIntError>>()
                    })
                    .transpose()?;
                engine.axis_mut(axis).ok_or("missing axis")?.script = Some(Arc::new(Resource {
                    keyframes: keyframes.map(|frames| Arc::new(Keyframes::from_frames(frames))),
                    chapters: chapters.map(|chapters| Arc::new(Chapters::from_chapters(chapters))),
                    ..Resource::default()
                }));
            }
        }
        let mut snapshots = Vec::new();
        for step in case.steps {
            engine.media_duration = number(&step.duration)?;
            engine.reset_media_clock(number(&step.position)?);
            for (axis, index) in axes.into_iter().zip(step.indices) {
                let mut state = *engine.axis(axis).ok_or("missing axis")?.state();
                state.index = index;
                engine.initialize_axis_state(axis, state)?;
            }
            let argument = number(&step.argument)?;
            let other = number(&step.other)?;
            let selected = step
                .axes
                .map(|selected| {
                    selected
                        .into_iter()
                        .map(|index| axes.get(index).copied().ok_or("invalid selected axis"))
                        .collect::<Result<Vec<_>, _>>()
                })
                .transpose()?;
            let result = match step.command.as_str() {
                "time" => engine.seek_media_to_time(argument),
                "percent" => engine.seek_media_to_percent(argument),
                "script-start" => engine.seek_media_to_script_start(argument, step.only_before),
                "gap" => engine.skip_gap(selected.as_deref(), argument),
                "start" => engine.set_media_loop_start(argument),
                "end" => engine.set_media_loop_end(argument),
                "loop" => engine.set_media_loop(argument, other),
                "chapter" => engine.set_media_loop_from_current_chapter(),
                "clear" => {
                    engine.media_loop.clear();
                    Ok(None)
                }
                _ => return Err("unknown control command".into()),
            };
            let (seeks, error) = match result {
                Ok(time) => (
                    time.into_iter()
                        .map(|time| time.ticks())
                        .collect::<Vec<_>>(),
                    None,
                ),
                Err(error) => (
                    Vec::new(),
                    Some(match error {
                        MediaSeekError::ReversedBounds
                        | MediaSeekError::Time(TimeSpanError::NotANumber) => "ArgumentException",
                        MediaSeekError::Time(TimeSpanError::Overflow) => "OverflowException",
                    }),
                ),
            };
            snapshots.push(json!({"Error":error,"Seeks":seeks,
                "Start":engine.media_loop.start().map(|time| format!("{:016x}",time.to_bits())),
                "End":engine.media_loop.end().map(|time| format!("{:016x}",time.to_bits()))}));
        }
        serde_json::to_writer(&mut output, &snapshots)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
