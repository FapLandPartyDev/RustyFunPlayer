//! The chime that announces a Funlink offer: a short rising "bloop" into a
//! bright bell chord, in the spirit of a console's achievement sound. It is
//! synthesized, so no sound file ships, and played through the command of
//! whichever sound server the desktop runs.

use std::{
    f32::consts::TAU,
    process::{Command, Stdio},
};
#[cfg(not(target_os = "macos"))]
use std::{io::Write, sync::OnceLock};

const RATE: u32 = 48_000;
const LENGTH: f32 = 1.2;
/// The loudest sample, as a share of full scale.
const PEAK: f32 = 0.45;
/// The tail fades out over this long, so the end does not click.
const FADE: f32 = 0.05;

/// The bloop glides up an octave from here over `GLIDE` seconds.
const BLOOP: f32 = 392.0;
const GLIDE: f32 = 0.07;
/// The bell notes: when each is struck, its frequency, gain and decay time.
const BELLS: [(f32, f32, f32, f32); 4] = [
    (0.075, 987.77, 0.55, 0.42),
    (0.075, 1318.51, 0.45, 0.38),
    (0.150, 1975.53, 0.22, 0.30),
    (0.150, 2637.02, 0.10, 0.22),
];

#[cfg(not(target_os = "macos"))]
const SAMPLE_FORMAT: &str = if cfg!(target_endian = "little") {
    "S16_LE"
} else {
    "S16_BE"
};

/// Commands that play raw mono 16-bit samples from standard input, in order
/// of preference: PipeWire, PulseAudio, then plain ALSA.
#[cfg(not(target_os = "macos"))]
const PLAYERS: [(&str, &[&str]); 3] = [
    (
        "pw-play",
        &[
            "--raw",
            "--rate",
            "48000",
            "--channels",
            "1",
            "--format",
            "s16",
            "--media-role",
            "Notification",
            "-",
        ],
    ),
    (
        "paplay",
        &[
            "--raw",
            "--rate=48000",
            "--channels=1",
            "--format=s16ne",
            "--property=media.role=event",
            "--client-name=RustyFunPlayer",
        ],
    ),
    (
        "aplay",
        &[
            "-q",
            "-t",
            "raw",
            "-f",
            SAMPLE_FORMAT,
            "-r",
            "48000",
            "-c",
            "1",
            "-",
        ],
    ),
];

/// Plays the chime without waiting for it. macOS's `afplay` reads a sound
/// file, so the chime is written once as WAV to the temporary folder.
#[cfg(target_os = "macos")]
pub(super) fn play() {
    let spawned = std::thread::Builder::new()
        .name("funlink-chime".into())
        .spawn(|| {
            let path = std::env::temp_dir().join("rustyfunplayer-funlink-chime.wav");
            if let Err(error) = std::fs::write(&path, wav()) {
                log::warn!("Cannot write the Funlink chime: {error}");
                return;
            }
            match Command::new("/usr/bin/afplay")
                .arg(&path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
            {
                Ok(status) if status.success() => {}
                Ok(status) => log::warn!("afplay did not play the Funlink chime: {status}"),
                Err(error) => log::warn!("Cannot play the Funlink chime: {error}"),
            }
        });
    if let Err(error) = spawned {
        log::warn!("Cannot play the Funlink chime: {error}");
    }
}

/// The chime as a 16-bit mono WAV file.
#[cfg(any(target_os = "macos", test))]
fn wav() -> Vec<u8> {
    let data: Vec<u8> = samples().into_iter().flat_map(i16::to_le_bytes).collect();
    let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let mut file = Vec::with_capacity(44 + data.len());
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + length).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16_u32.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    file.extend_from_slice(&1_u16.to_le_bytes()); // mono
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&(RATE * 2).to_le_bytes());
    file.extend_from_slice(&2_u16.to_le_bytes());
    file.extend_from_slice(&16_u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&length.to_le_bytes());
    file.extend_from_slice(&data);
    file
}

/// Plays the chime without waiting for it.
#[cfg(not(target_os = "macos"))]
pub(super) fn play() {
    let spawned = std::thread::Builder::new()
        .name("funlink-chime".into())
        .spawn(|| {
            static PCM: OnceLock<Vec<u8>> = OnceLock::new();
            let pcm =
                PCM.get_or_init(|| samples().into_iter().flat_map(i16::to_ne_bytes).collect());
            for (program, arguments) in PLAYERS {
                let child = Command::new(program)
                    .args(arguments)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                let mut child = match child {
                    Ok(child) => child,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => {
                        log::debug!("Cannot start {program} for the Funlink chime: {error}");
                        continue;
                    }
                };
                if let Some(mut input) = child.stdin.take() {
                    let _ = input.write_all(pcm);
                }
                // A player whose sound server does not run fails; the next
                // one may reach the server that does.
                match child.wait() {
                    Ok(status) if status.success() => return,
                    Ok(status) => log::debug!("{program} did not play the Funlink chime: {status}"),
                    Err(error) => log::debug!("{program} did not play the Funlink chime: {error}"),
                }
            }
            log::warn!("Cannot play the Funlink chime: pw-play, paplay and aplay all failed");
        });
    if let Err(error) = spawned {
        log::warn!("Cannot play the Funlink chime: {error}");
    }
}

/// The chime as mono samples at `RATE`.
fn samples() -> Vec<i16> {
    let count = (RATE as f32 * LENGTH) as usize;
    let mut phase = 0.0_f32;
    let mut wave: Vec<f32> = (0..count)
        .map(|index| {
            let time = index as f32 / RATE as f32;
            let glide = (time / GLIDE).min(1.0);
            phase += TAU * BLOOP * 2.0_f32.powf(glide) / RATE as f32;
            let bloop = 0.6 * strike(time, 0.0, 0.09) * phase.sin();
            let bells: f32 = BELLS
                .iter()
                .map(|&(start, frequency, gain, decay)| {
                    let envelope = strike(time, start, decay);
                    let at = time - start;
                    // A slightly detuned twin makes the bell shimmer, and a
                    // quickly fading overtone gives it its strike.
                    gain * envelope
                        * ((TAU * frequency * at).sin()
                            + 0.5 * (TAU * frequency * 1.004 * at).sin()
                            + 0.3 * (-at / 0.04).exp() * (TAU * frequency * 2.76 * at).sin())
                })
                .sum();
            bloop + bells
        })
        .collect();
    let loudest = wave
        .iter()
        .fold(0.0_f32, |loudest, sample| loudest.max(sample.abs()));
    let fade = (FADE * RATE as f32) as usize;
    for (index, sample) in wave.iter_mut().enumerate() {
        let left = count - index;
        let tail = (left as f32 / fade as f32).min(1.0);
        *sample *= PEAK / loudest * tail;
    }
    wave.into_iter()
        .map(|sample| (sample * f32::from(i16::MAX)) as i16)
        .collect()
}

/// A note struck at `start` that rises over a few milliseconds and then
/// decays with the time constant `decay`.
fn strike(time: f32, start: f32, decay: f32) -> f32 {
    let at = time - start;
    if at < 0.0 {
        return 0.0;
    }
    (at / 0.004).min(1.0) * (-at / decay).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chime_stays_below_full_scale_and_ends_in_silence() {
        let samples = samples();
        assert_eq!(samples.len(), (RATE as f32 * LENGTH) as usize);
        let loudest = samples.iter().map(|sample| sample.unsigned_abs()).max();
        assert!(loudest.is_some_and(|loudest| {
            let peak = PEAK * f32::from(i16::MAX);
            f32::from(loudest) <= peak && f32::from(loudest) > 0.9 * peak
        }));
        assert!(samples.last().is_some_and(|last| last.unsigned_abs() < 2));
    }

    #[test]
    fn the_wav_header_describes_its_samples() {
        let file = wav();
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(&file[8..16], b"WAVEfmt ");
        let data = u32::from_le_bytes([file[40], file[41], file[42], file[43]]) as usize;
        assert_eq!(file.len(), 44 + data);
        assert_eq!(data, samples().len() * 2);
    }
}
