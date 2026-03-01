//! EDI's playback rules, without devices or I/O: galleries play, reactions
//! interrupt and return to the gallery, fillers run when nothing else does,
//! and pauses keep the scene's clock running.

use std::sync::Arc;

use tokio::time::{Duration, Instant};

use super::gallery::{DefinitionKind, Gallery};

/// What the device plays: a scene from `seek` milliseconds, as of `since`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Output {
    Stopped,
    Playing {
        definition: usize,
        seek: i64,
        since: Instant,
    },
}

/// One scene started at `seek` at `sent`.
#[derive(Clone, Copy, Debug)]
struct Sync {
    definition: usize,
    seek: i64,
    sent: Instant,
}

impl Sync {
    fn elapsed(&self, now: Instant) -> i64 {
        now.saturating_duration_since(self.sent).as_millis() as i64
    }
}

#[derive(Debug)]
pub(super) struct Player {
    gallery: Arc<Gallery>,
    gallery_sync: Option<Sync>,
    reaction_mode: bool,
    filler: Option<usize>,
    gallery_stop: Option<Instant>,
    reaction_stop: Option<Instant>,
    device: Option<Sync>,
    pause: bool,
    hard_pause: bool,
    pub(super) intensity: u8,
    pub(super) output: Output,
}

impl Player {
    pub(super) fn new(gallery: Arc<Gallery>) -> Self {
        Self {
            gallery,
            gallery_sync: None,
            reaction_mode: false,
            filler: None,
            gallery_stop: None,
            reaction_stop: None,
            device: None,
            pause: false,
            hard_pause: false,
            intensity: 100,
            output: Output::Stopped,
        }
    }

    pub(super) fn gallery(&self) -> &Arc<Gallery> {
        &self.gallery
    }

    /// Replaces the gallery. Playback stops, as when EDI selects a game.
    pub(super) fn set_gallery(&mut self, gallery: Arc<Gallery>) {
        *self = Self {
            intensity: self.intensity,
            ..Self::new(gallery)
        };
    }

    pub(super) fn paused(&self) -> bool {
        self.pause
    }

    fn duration(&self, definition: usize) -> i64 {
        self.gallery.definitions[definition].duration()
    }

    fn looped(&self, definition: usize) -> bool {
        self.gallery.definitions[definition].looped
    }

    /// The scene time of `sync` at `now`.
    fn current(&self, sync: &Sync, now: Instant) -> i64 {
        let time = sync.seek + sync.elapsed(now);
        let duration = self.duration(sync.definition);
        if self.looped(sync.definition) {
            // C# remainder: a negative seek stays negative, as in EDI.
            time % duration.max(1)
        } else {
            time.min(duration)
        }
    }

    fn normalized_seek(&self, sync: &Sync) -> i64 {
        if self.looped(sync.definition) {
            sync.seek % self.duration(sync.definition).max(1)
        } else {
            sync.seek
        }
    }

    fn resume_time(&self, sync: &Sync, at_current: bool, now: Instant) -> i64 {
        if at_current {
            self.current(sync, now)
        } else {
            self.normalized_seek(sync)
        }
    }

    fn finished(&self, sync: &Sync, at_current: bool, now: Instant) -> bool {
        !self.looped(sync.definition)
            && self.resume_time(sync, at_current, now) >= self.duration(sync.definition)
    }

    /// The earliest scheduled end of a scene that does not loop.
    pub(super) fn deadline(&self) -> Option<Instant> {
        match (self.gallery_stop, self.reaction_stop) {
            (Some(gallery), Some(reaction)) => Some(gallery.min(reaction)),
            (gallery, reaction) => gallery.or(reaction),
        }
    }

    /// Runs the scheduled scene ends due at `now`.
    pub(super) fn tick(&mut self, now: Instant) {
        loop {
            let gallery = self.gallery_stop.filter(|deadline| *deadline <= now);
            let reaction = self.reaction_stop.filter(|deadline| *deadline <= now);
            match (gallery, reaction) {
                (Some(gallery), Some(reaction)) if reaction < gallery => {
                    self.reaction_stop = None;
                    self.stop_reaction(reaction);
                }
                (Some(gallery), _) => {
                    self.gallery_stop = None;
                    self.stop_gallery(gallery);
                }
                (None, Some(reaction)) => {
                    self.reaction_stop = None;
                    self.stop_reaction(reaction);
                }
                (None, None) => return,
            }
        }
    }

    /// Plays a scene by name. Returns false for an unknown name, which EDI
    /// ignores.
    pub(super) fn play(&mut self, name: &str, seek: i64, now: Instant) -> bool {
        self.tick(now);
        let Some((definition, scene)) = self.gallery.definition(name) else {
            return false;
        };
        let kind = scene.kind;
        if !self.gallery.types.enabled(kind) {
            if kind == DefinitionKind::Filler {
                self.stop_gallery(now);
            }
            return true;
        }
        match kind {
            DefinitionKind::Filler => self.send_filler(Some(definition), now),
            DefinitionKind::Gallery => self.play_gallery(definition, seek, now),
            DefinitionKind::Reaction => self.play_reaction(definition, now),
        }
        true
    }

    pub(super) fn stop(&mut self, now: Instant) {
        self.tick(now);
        if self.reaction_mode {
            self.stop_reaction(now);
        } else if self.gallery_sync.is_some() {
            self.stop_gallery(now);
        } else {
            self.device_stop();
        }
    }

    pub(super) fn pause(&mut self, until_resume: bool, now: Instant) {
        self.tick(now);
        self.hard_pause = until_resume;
        self.pause = true;
        if let Some(sync) = self.device {
            self.device = Some(Sync {
                seek: self.current(&sync, now),
                sent: now,
                ..sync
            });
        }
        self.output = Output::Stopped;
    }

    pub(super) fn resume(&mut self, at_current: bool, now: Instant) {
        self.tick(now);
        self.hard_pause = false;
        self.pause = false;
        match self.device {
            Some(sync) if !self.finished(&sync, at_current, now) => {
                let seek = self.resume_time(&sync, at_current, now);
                self.device = Some(Sync {
                    seek,
                    sent: now,
                    ..sync
                });
                self.output = Output::Playing {
                    definition: sync.definition,
                    seek,
                    since: now,
                };
            }
            _ => self.device_stop(),
        }
    }

    pub(super) fn set_intensity(&mut self, intensity: u8) {
        self.intensity = intensity.min(100);
    }

    fn device_play(&mut self, definition: usize, seek: i64, now: Instant) {
        self.device = Some(Sync {
            definition,
            seek,
            sent: now,
        });
        if self.hard_pause {
            return;
        }
        self.pause = false;
        self.output = Output::Playing {
            definition,
            seek,
            since: now,
        };
    }

    fn device_stop(&mut self) {
        self.device = None;
        self.output = Output::Stopped;
    }

    fn play_gallery(&mut self, definition: usize, seek: i64, now: Instant) {
        let duration = self.duration(definition);
        if duration <= 0 {
            return;
        }
        self.reaction_mode = false;
        self.gallery_stop = None;
        self.reaction_stop = None;
        let sync = Sync {
            definition,
            seek,
            sent: now,
        };
        if self.finished(&sync, true, now) {
            self.gallery_sync = None;
            self.stop_gallery(now);
            return;
        }
        let seek = self.normalized_seek(&sync);
        self.gallery_sync = Some(sync);
        if !self.looped(definition) {
            // EDI waits the whole scene even after a seek into it.
            self.gallery_stop = Some(now + millis(duration));
        }
        self.device_play(definition, seek, now);
    }

    fn play_reaction(&mut self, definition: usize, now: Instant) {
        // An empty scene has nothing to play or loop, as for galleries.
        if self.duration(definition) <= 0 {
            return;
        }
        self.reaction_mode = true;
        self.gallery_stop = None;
        self.reaction_stop = None;
        if !self.looped(definition) {
            self.reaction_stop = Some(now + millis(self.duration(definition)));
        }
        self.device_play(definition, 0, now);
    }

    fn stop_reaction(&mut self, now: Instant) {
        self.reaction_stop = None;
        self.reaction_mode = false;
        match self.gallery_sync {
            Some(sync) if !self.finished(&sync, true, now) => {
                let time = self.current(&sync, now);
                self.play_gallery(sync.definition, time, now);
            }
            _ => self.stop_gallery(now),
        }
    }

    fn stop_gallery(&mut self, now: Instant) {
        self.gallery_stop = None;
        self.gallery_sync = None;
        self.send_filler(self.filler, now);
    }

    fn send_filler(&mut self, filler: Option<usize>, now: Instant) {
        self.filler = filler;
        match filler {
            Some(filler) if self.gallery.types.filler => self.play_gallery(filler, 0, now),
            _ => self.device_stop(),
        }
    }
}

fn millis(milliseconds: i64) -> Duration {
    Duration::from_millis(milliseconds.max(0) as u64)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::sources::edi::gallery::Definition;

    pub(in crate::sources::edi) fn gallery(
        scenes: &[(&str, DefinitionKind, i64, bool)],
    ) -> Arc<Gallery> {
        Arc::new(Gallery::with_definitions(
            scenes
                .iter()
                .map(|&(name, kind, duration, looped)| Definition {
                    name: name.into(),
                    kind,
                    file_name: name.into(),
                    start: 1000,
                    end: 1000 + duration,
                    looped,
                    description: None,
                })
                .collect(),
        ))
    }

    fn playing(player: &Player) -> Option<(usize, i64)> {
        match player.output {
            Output::Playing {
                definition, seek, ..
            } => Some((definition, seek)),
            Output::Stopped => None,
        }
    }

    #[test]
    fn reactions_return_to_the_gallery_at_its_current_time() {
        let now = Instant::now();
        let mut player = Player::new(gallery(&[
            ("walk", DefinitionKind::Gallery, 4000, true),
            ("hit", DefinitionKind::Reaction, 500, false),
        ]));
        assert!(player.play("WALK", 5000, now));
        assert_eq!(playing(&player), Some((0, 1000)));
        let later = now + Duration::from_millis(1200);
        player.play("hit", 300, later);
        assert_eq!(playing(&player), Some((1, 0)));
        assert_eq!(player.deadline(), Some(later + Duration::from_millis(500)));
        player.tick(later + Duration::from_millis(500));
        // 1000 + 1700 ms since the gallery started.
        assert_eq!(playing(&player), Some((0, 2700)));
        assert!(!player.play("missing", 0, later));
    }

    #[test]
    fn empty_reactions_do_not_interrupt_or_loop() {
        let now = Instant::now();
        let mut player = Player::new(gallery(&[
            ("walk", DefinitionKind::Gallery, 4000, true),
            ("blink", DefinitionKind::Reaction, 0, true),
            ("flash", DefinitionKind::Reaction, -100, false),
        ]));
        player.play("walk", 0, now);
        for name in ["blink", "flash"] {
            assert!(player.play(name, 0, now + Duration::from_millis(100)));
            assert_eq!(playing(&player), Some((0, 0)));
            assert_eq!(player.deadline(), None);
        }
    }

    #[test]
    fn galleries_that_end_fall_back_to_the_filler() {
        let now = Instant::now();
        let mut player = Player::new(gallery(&[
            ("idle", DefinitionKind::Filler, 2000, true),
            ("finish", DefinitionKind::Gallery, 1000, false),
        ]));
        player.play("idle", 0, now);
        assert_eq!(playing(&player), Some((0, 0)));
        player.play("finish", 400, now);
        assert_eq!(playing(&player), Some((1, 400)));
        // The scheduled end waits the whole scene despite the seek.
        assert_eq!(player.deadline(), Some(now + Duration::from_millis(1000)));
        player.tick(now + Duration::from_millis(1000));
        assert_eq!(playing(&player), Some((0, 0)));
        // A finished non-looping seek plays the filler instead.
        player.play("finish", 1000, now);
        assert_eq!(playing(&player), Some((0, 0)));
        // Stop while a filler plays restarts the filler, as in EDI.
        player.stop(now);
        assert_eq!(playing(&player), Some((0, 0)));
    }

    #[test]
    fn pauses_keep_the_clock_and_hard_pauses_hold_new_scenes() {
        let now = Instant::now();
        let mut player = Player::new(gallery(&[
            ("a", DefinitionKind::Gallery, 10_000, true),
            ("b", DefinitionKind::Gallery, 10_000, true),
        ]));
        player.play("a", 0, now);
        player.pause(false, now + Duration::from_millis(1000));
        assert_eq!(playing(&player), None);
        player.resume(false, now + Duration::from_millis(3000));
        assert_eq!(playing(&player), Some((0, 1000)));
        player.pause(false, now + Duration::from_millis(4000));
        player.resume(true, now + Duration::from_millis(6000));
        assert_eq!(playing(&player), Some((0, 4000)));

        player.pause(true, now + Duration::from_millis(7000));
        player.play("b", 200, now + Duration::from_millis(7000));
        assert_eq!(playing(&player), None);
        player.resume(false, now + Duration::from_millis(8000));
        assert_eq!(playing(&player), Some((1, 200)));
        // A soft pause ends with the next scene.
        player.pause(false, now + Duration::from_millis(9000));
        player.play("a", 0, now + Duration::from_millis(9000));
        assert_eq!(playing(&player), Some((0, 0)));
    }
}
