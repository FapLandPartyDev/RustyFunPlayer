//! TCode device commands and their text replies.
//!
//! `D0` names the device, `D1` reports the TCode version, `D2` lists each
//! axis with its saved range preference and `$TX-YYYY-ZZZZ` saves one. The
//! replies share the device's input stream with button and axis gestures, so
//! this parser only recognizes whole lines and ignores everything else.

use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

use rfp_core::axis::AxisId;

use crate::outputs::tcode_worker::FixedOutputState;

/// How long a peer may take to answer the version request before it is
/// treated as an older device.
const VERSION_TIMEOUT: Duration = Duration::from_millis(400);
const LINE_LIMIT: usize = 64;

/// One `D2` line: an axis with the user's preferred range in 0–9999 units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedRange {
    pub axis: AxisId,
    pub minimum: u16,
    pub maximum: u16,
    pub name: Arc<str>,
}

/// What the connected device reported about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: Option<Arc<str>>,
    pub version: Option<Arc<str>>,
    pub ranges: Vec<SavedRange>,
}

impl DeviceInfo {
    /// Supports the TCode v0.4 smooth motion and range commands.
    pub fn is_v04(&self) -> bool {
        self.version
            .as_deref()
            .and_then(|version| version.strip_prefix("TCode v"))
            .and_then(parse_version)
            == Some((0, 4))
    }
}

/// A command the user asked a connected output to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceRequest {
    /// Ask for the name, version and saved ranges.
    Identify,
    /// Save each range preference, then list them again.
    SaveRanges(Vec<SavedRange>),
}

impl DeviceRequest {
    pub(crate) fn lines(&self) -> Vec<String> {
        match self {
            Self::Identify => vec!["D1".into(), "D0".into(), "D2".into()],
            Self::SaveRanges(ranges) => ranges
                .iter()
                .map(|range| {
                    format!(
                        "${}-{:04}-{:04}",
                        range.axis,
                        range.minimum.min(9999),
                        range.maximum.min(9999)
                    )
                })
                .chain(["D2".into()])
                .collect(),
        }
    }
}

#[derive(Debug)]
struct VersionProbe {
    deadline: Instant,
    result: Option<bool>,
}

#[derive(Debug, Default)]
pub(crate) struct DeviceReplies {
    line: String,
    overlong: bool,
    probe: Option<VersionProbe>,
    awaiting_name: bool,
    listing: bool,
    info: DeviceInfo,
    changed: bool,
    /// The device answered `DSTOP` since it was last sent.
    stop_acknowledged: bool,
}

impl DeviceReplies {
    /// Record a command line the caller wrote, so its reply can be matched.
    pub(crate) fn sent(&mut self, command: &str) {
        match command {
            "D0" => self.awaiting_name = true,
            "D1" if self.probe.is_none() => {
                self.probe = Some(VersionProbe {
                    deadline: Instant::now() + VERSION_TIMEOUT,
                    result: None,
                });
            }
            "D2" => self.listing = false,
            "DSTOP" => self.stop_acknowledged = false,
            _ => {}
        }
    }

    /// Whether a requested version reply reported TCode v0.4. `None` while
    /// the request is pending; a silent peer or no request counts as older.
    pub(crate) fn v04(&mut self) -> Option<bool> {
        let Some(probe) = &mut self.probe else {
            return Some(false);
        };
        if probe.result.is_none() && Instant::now() >= probe.deadline {
            probe.result = Some(false);
        }
        probe.result
    }

    pub(crate) fn version_requested(&self) -> bool {
        self.probe.is_some()
    }

    /// The device information if a reply changed it since the last call.
    pub(crate) fn take_changed(&mut self) -> Option<&DeviceInfo> {
        std::mem::take(&mut self.changed).then_some(&self.info)
    }

    /// The awaited `D0` reply did not arrive.
    pub(crate) fn expire(&mut self) {
        self.awaiting_name = false;
    }

    /// Returns whether a complete reply line arrived. Button and axis
    /// gestures and the `STOP` acknowledgment are not replies.
    pub(crate) fn receive(&mut self, text: &str) -> bool {
        let mut any = false;
        for character in text.chars() {
            if matches!(character, '\r' | '\n') {
                if !self.overlong {
                    let line = std::mem::take(&mut self.line);
                    let reply = line.trim();
                    if reply == "STOP" {
                        self.stop_acknowledged = true;
                    } else if !reply.is_empty() && !reply.starts_with(['#', '@', '$']) {
                        any = true;
                        self.line_received(reply);
                    }
                    self.line = line;
                }
                self.line.clear();
                self.overlong = false;
            } else if self.line.len() < LINE_LIMIT {
                self.line.push(character);
            } else {
                self.overlong = true;
            }
        }
        any
    }

    fn line_received(&mut self, line: &str) {
        if let Some(version) = line.strip_prefix("TCode v")
            && let Some((major, minor)) = parse_version(version)
        {
            if let Some(probe) = &mut self.probe
                && probe.result.is_none()
            {
                probe.result = Some((major, minor) == (0, 4));
            }
            self.update(|info| info.version = Some(line.into()));
        } else if let Some(range) = parse_range(line) {
            let restart = !std::mem::replace(&mut self.listing, true);
            self.update(|info| {
                if restart {
                    info.ranges.clear();
                }
                match info
                    .ranges
                    .iter_mut()
                    .find(|saved| saved.axis == range.axis)
                {
                    Some(saved) => *saved = range,
                    None => info.ranges.push(range),
                }
            });
        } else if std::mem::take(&mut self.awaiting_name) {
            self.update(|info| info.name = Some(line.into()));
        }
    }

    fn update(&mut self, change: impl FnOnce(&mut DeviceInfo)) {
        let before = self.info.clone();
        change(&mut self.info);
        self.changed |= self.info != before;
    }
}

/// Wait this long for a command's reply before sending the next one.
const REPLY_TIMEOUT: Duration = Duration::from_millis(500);
/// A listing arrives one line per firmware loop. A quiet gap ends it.
const REPLY_QUIET: Duration = Duration::from_millis(100);

/// Device commands a session writes between motion frames.
///
/// Tempest firmware keeps one reply buffer and each command replaces it, so
/// a line is sent only after the previous reply has arrived or timed out.
/// `DSTOP` is never queued: a pause stops the device at once.
#[derive(Debug, Default)]
pub(crate) struct DeviceControl {
    replies: DeviceReplies,
    queue: VecDeque<String>,
    negotiate: bool,
    sent_at: Option<Instant>,
    received_at: Option<Instant>,
    awaiting: bool,
    playing: Option<bool>,
    stop_on_pause: Option<bool>,
    /// A stop in progress, from its first `DSTOP` attempt until the device
    /// answers, every attempt after one that left was made, or playback
    /// resumes.
    stop: Option<PendingStop>,
    /// Whether a command line was written yet.
    started: bool,
}

#[derive(Debug)]
struct PendingStop {
    /// When the last attempt was made, sent or not.
    attempted: Option<Instant>,
    /// Attempts whose `DSTOP` could not be sent.
    unsent: u32,
    /// `DSTOP`s of this stop that left.
    sent: u32,
}

/// Resend an unsent or unanswered `DSTOP` after this long, as a datagram
/// can be lost after it was sent. Firmware that never answers gets every
/// attempt. Tests wait longer, so a stalled runner between two updates does
/// not look like a due resend.
pub(crate) const STOP_RETRY: Duration = Duration::from_millis(if cfg!(test) { 400 } else { 100 });
pub(crate) const STOP_ATTEMPTS: u32 = 3;

impl DeviceControl {
    /// Ask for the version first; smooth motion waits for its reply.
    pub(crate) fn negotiate(&mut self) {
        self.negotiate = true;
        self.queue.push_front("D1".into());
    }

    /// The negotiated TCode v0.4 capability, or `None` while it is pending.
    pub(crate) fn v04(&mut self) -> Option<bool> {
        if !self.negotiate {
            return Some(false);
        }
        if !self.replies.version_requested() {
            return None;
        }
        self.replies.v04()
    }

    /// Write due commands. `write` returns whether the line left; a line that
    /// did not is tried again on the next call. Returns when the first
    /// `DSTOP` of a stop that left began to be written; the device froze
    /// after that.
    pub(crate) fn service<S: FixedOutputState, E>(
        &mut self,
        state: &S,
        mut write: impl FnMut(&str) -> Result<bool, E>,
    ) -> Result<Option<Instant>, E> {
        let playing = state.playing();
        let stop_on_pause = state.stop_on_pause();
        let paused = self.playing.replace(playing) == Some(true) && !playing;
        let enabled = self.stop_on_pause.replace(stop_on_pause) == Some(false) && stop_on_pause;
        if stop_on_pause && !playing && (paused || enabled) {
            self.stop = Some(PendingStop {
                attempted: None,
                unsent: 0,
                sent: 0,
            });
        }
        let stopped = self.service_stop(playing, stop_on_pause, &mut write)?;
        if let Some(request) = state.take_device_request() {
            self.queue.extend(request.lines());
        }
        let now = Instant::now();
        let timed_out = self
            .sent_at
            .is_some_and(|sent| now.duration_since(sent) >= REPLY_TIMEOUT);
        if timed_out {
            self.replies.expire();
        }
        let ready = self.sent_at.is_none_or(|_| {
            let quiet = self
                .received_at
                .is_none_or(|received| now.duration_since(received) >= REPLY_QUIET);
            (!self.awaiting && quiet) || timed_out
        });
        if ready && let Some(line) = self.queue.pop_front() {
            // Tempest's SR6 sketch leaves an unterminated `R2750` in its parser
            // at boot, which would swallow the first command. An empty line
            // ends it first.
            let sent = if self.started {
                write(&line)?
            } else {
                write(&format!("\n{line}"))?
            };
            if !sent {
                self.queue.push_front(line);
                return Ok(stopped);
            }
            self.started = true;
            self.replies.sent(&line);
            self.sent_at = Some(now);
            self.awaiting = true;
        }
        Ok(stopped)
    }

    /// Make a due `DSTOP` attempt. The stop ends one retry interval after the
    /// `STOP_ATTEMPTS`th `DSTOP` that left; attempts that could not be sent
    /// do not count, as the device may still be moving.
    fn service_stop<E>(
        &mut self,
        playing: bool,
        stop_on_pause: bool,
        write: &mut impl FnMut(&str) -> Result<bool, E>,
    ) -> Result<Option<Instant>, E> {
        let Some(stop) = &mut self.stop else {
            return Ok(None);
        };
        let answered = stop.sent > 0 && self.replies.stop_acknowledged;
        let due = stop
            .attempted
            .is_none_or(|attempted| attempted.elapsed() >= STOP_RETRY);
        if playing || !stop_on_pause || answered {
            self.stop = None;
            return Ok(None);
        }
        if !due {
            return Ok(None);
        }
        if stop.sent >= STOP_ATTEMPTS {
            log::debug!("The device did not answer DSTOP");
            self.stop = None;
            return Ok(None);
        }
        // Until a `DSTOP` leaves, the device may still be moving, so the stop
        // and its hold on motion last as long as the pause.
        if stop.unsent == STOP_ATTEMPTS && stop.sent == 0 {
            log::warn!("Could not send DSTOP to stop the device; trying until it leaves");
        }
        let started = Instant::now();
        stop.attempted = Some(started);
        if !write("DSTOP")? {
            stop.unsent += 1;
            return Ok(None);
        }
        stop.sent += 1;
        self.replies.sent("DSTOP");
        // The device froze at the first `DSTOP` that arrived, so a resend
        // leaves the frozen bounds as they are.
        Ok((stop.sent == 1).then_some(started))
    }

    /// Whether a stop is in progress. Motion waits meanwhile, at most
    /// `STOP_ATTEMPTS` retry intervals once a `DSTOP` left, so it never starts
    /// before the device stopped and a resend never cuts it short.
    pub(crate) fn stop_pending(&self) -> bool {
        self.stop.is_some()
    }

    /// Record a `DSTOP` written outside [`Self::service`], so its answer can
    /// be told apart from an earlier one.
    pub(crate) fn stop_sent(&mut self) {
        self.replies.sent("DSTOP");
    }

    /// Whether the device answered the last `DSTOP`.
    pub(crate) fn stop_acknowledged(&self) -> bool {
        self.replies.stop_acknowledged
    }

    /// Parse device text and publish what it changed.
    pub(crate) fn receive<S: FixedOutputState>(&mut self, text: &str, state: &S) {
        if self.replies.receive(text) {
            self.awaiting = false;
            self.received_at = Some(Instant::now());
        }
        if let Some(info) = self.replies.take_changed() {
            state.publish_device(info);
        }
    }
}

/// `0.4`, `0.4.5`: decimal major, minor and optional patch.
fn parse_version(text: &str) -> Option<(u32, u32)> {
    let (major, remainder) = text.split_once('.')?;
    let (minor, patch) = remainder.split_once('.').unwrap_or((remainder, "0"));
    let decimal = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    if ![major, minor, patch].into_iter().all(decimal) {
        return None;
    }
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// `L0 0 9999 Stroke`
fn parse_range(line: &str) -> Option<SavedRange> {
    let mut parts = line.splitn(4, ' ');
    let axis = parts.next()?;
    if axis.len() != 2 || !matches!(axis.as_bytes()[0], b'L' | b'R' | b'V' | b'A') {
        return None;
    }
    let axis = axis.parse::<AxisId>().ok()?;
    let mut number = || {
        let part = parts.next()?;
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse::<u16>().ok())
            .flatten()
            .filter(|value| *value <= 9999)
    };
    let (minimum, maximum) = (number()?, number()?);
    Some(SavedRange {
        axis,
        minimum,
        maximum,
        name: parts.next().unwrap_or_default().into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmented_version_rejects_malformed_tokens() {
        let mut replies = DeviceReplies::default();
        replies.sent("D1");
        replies.receive("TCode v0.4.preview\r\nHealth OK\r\nTCo");
        assert_eq!(replies.v04(), None);
        replies.receive("de v0.4.5\r\n");
        assert_eq!(replies.v04(), Some(true));
        assert_eq!(
            replies.take_changed().and_then(|info| info.version.clone()),
            Some("TCode v0.4.5".into())
        );
    }

    #[test]
    fn older_or_silent_devices_keep_linear_moves() {
        let mut replies = DeviceReplies::default();
        assert_eq!(replies.v04(), Some(false));
        replies.sent("D1");
        replies.receive("TCode v0.3\r\n");
        assert_eq!(replies.v04(), Some(false));
    }

    #[test]
    fn identify_collects_the_name_and_saved_ranges() {
        let mut replies = DeviceReplies::default();
        for line in DeviceRequest::Identify.lines() {
            replies.sent(&line);
        }
        replies.receive("SR6 Beta1\r\nTCode v0.4\r\nL0 0 9999 Stroke\r\nR2 1200 8800 Pitch\r\n");
        let info = replies.take_changed().cloned().unwrap_or_default();
        assert_eq!(info.name.as_deref(), Some("SR6 Beta1"));
        assert!(info.is_v04());
        assert_eq!(
            info.ranges
                .iter()
                .map(|range| (range.axis.to_string(), range.minimum, range.maximum))
                .collect::<Vec<_>>(),
            [("L0".into(), 0, 9999), ("R2".into(), 1200, 8800)]
        );
        // A later listing replaces the earlier one.
        replies.sent("D2");
        replies.receive("L0 1000 9000 Stroke\r\nSTOP\r\n");
        let info = replies.take_changed().cloned().unwrap_or_default();
        assert_eq!(info.ranges.len(), 1);
        assert_eq!(info.ranges[0].minimum, 1000);
        assert_eq!(info.name.as_deref(), Some("SR6 Beta1"));
        assert!(replies.take_changed().is_none());
    }

    #[test]
    fn gestures_and_stop_acknowledgments_are_not_replies() {
        let mut replies = DeviceReplies::default();
        replies.sent("D0");
        assert!(!replies.receive("#b1:1\r\n@a0:500\r\n$s0:-5\r\nSTOP\r\n"));
        assert!(replies.take_changed().is_none());
        // An unanswered name request does not claim a later line.
        replies.expire();
        assert!(replies.receive("Debug: servo ready\r\n"));
        assert!(replies.take_changed().is_none());
    }

    #[test]
    fn save_writes_four_digit_ranges_then_lists_them() -> Result<(), Box<dyn std::error::Error>> {
        let request = DeviceRequest::SaveRanges(vec![SavedRange {
            axis: "L0".parse()?,
            minimum: 50,
            maximum: 9999,
            name: "Stroke".into(),
        }]);
        assert_eq!(request.lines(), ["$L0-0050-9999", "D2"]);
        Ok(())
    }
}
