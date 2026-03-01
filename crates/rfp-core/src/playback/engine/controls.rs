//! Media seek, loop and gap commands from public 1.32.1 ScriptViewModel (MIT).

use std::cmp::Ordering;

use crate::{
    axis::AxisId,
    search::{compare_positions, index_after},
    text::{ClrString, ordinal},
    time::{TimeSpan, TimeSpanError},
};

use super::Engine;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum MediaSeekError {
    #[error("media seek has reversed clamp bounds")]
    ReversedBounds,
    #[error(transparent)]
    Time(#[from] TimeSpanError),
}

#[derive(Clone, Copy, Debug)]
pub enum MarkerKind {
    Chapter,
    Bookmark,
}

#[derive(Debug)]
pub enum MarkerSeek {
    Next,
    Previous,
    Index(usize),
    Name(Option<ClrString>),
}

impl Engine {
    pub fn seek_media_to_time(&self, time: f64) -> Result<Option<TimeSpan>, MediaSeekError> {
        if !self.media_duration.is_finite() || !time.is_finite() {
            return Ok(None);
        }
        if self.media_duration < 0.0 {
            return Err(MediaSeekError::ReversedBounds);
        }
        Ok(Some(TimeSpan::from_seconds(
            time.clamp(0.0, self.media_duration),
        )?))
    }

    pub fn seek_media_to_percent(&self, percent: f64) -> Result<Option<TimeSpan>, MediaSeekError> {
        if !self.media_duration.is_finite() || !percent.is_finite() {
            return Ok(None);
        }
        // This command scales directly; unlike seek-to-time, the original does
        // not reject a negative duration or clamp the resulting media time.
        Ok(Some(TimeSpan::from_seconds(
            self.media_duration * percent.clamp(0.0, 1.0),
        )?))
    }

    pub fn seek_media_marker(
        &self,
        kind: MarkerKind,
        selection: MarkerSeek,
    ) -> Result<Option<TimeSpan>, MediaSeekError> {
        let position = match kind {
            MarkerKind::Chapter => self
                .axes
                .iter()
                .find_map(|axis| axis.script.as_ref()?.chapters.as_deref())
                .and_then(|chapters| {
                    marker_position(
                        chapters,
                        selection,
                        self.media_position,
                        |item| item.start,
                        |item| item.name.as_ref(),
                    )
                }),
            MarkerKind::Bookmark => self
                .axes
                .iter()
                .find_map(|axis| axis.script.as_ref()?.bookmarks.as_deref())
                .and_then(|bookmarks| {
                    marker_position(
                        bookmarks,
                        selection,
                        self.media_position,
                        |item| item.position,
                        |item| item.name.as_ref(),
                    )
                }),
        };
        position.map_or(Ok(None), |position| self.seek_media_to_time(position))
    }

    pub fn set_media_loop_start(&mut self, start: f64) -> Result<Option<TimeSpan>, MediaSeekError> {
        self.media_loop.set_start(Some(start));
        self.seek_valid_loop()
    }

    pub fn set_media_loop_end(&mut self, end: f64) -> Result<Option<TimeSpan>, MediaSeekError> {
        self.media_loop.set_end(Some(end));
        self.seek_valid_loop()
    }

    pub fn set_media_loop(
        &mut self,
        start: f64,
        end: f64,
    ) -> Result<Option<TimeSpan>, MediaSeekError> {
        self.media_loop.clear();
        self.set_media_loop_start(start)?;
        self.set_media_loop_end(end)
    }

    fn seek_valid_loop(&mut self) -> Result<Option<TimeSpan>, MediaSeekError> {
        let seek = match self.media_loop.positions() {
            Some((start, _)) => self.seek_media_to_time(start),
            None => Ok(None),
        }?;
        if seek.is_some() {
            self.media_loop.wait_for_restart();
        }
        Ok(seek)
    }

    pub fn seek_media_to_script_start(
        &self,
        offset: f64,
        only_before: bool,
    ) -> Result<Option<TimeSpan>, MediaSeekError> {
        if !self.media_duration.is_finite() || !offset.is_finite() {
            return Ok(None);
        }
        // FirstOrDefault applies after selecting the first nonnull collection.
        // An empty/one-frame first collection prevents trying a later axis.
        let Some(frames) = self.axes.iter().find_map(|axis| axis.keyframes()) else {
            return Ok(None);
        };
        let Some(index) = frames.skip_gap(0) else {
            return Ok(None);
        };
        let start = frames[index].position;
        if start.is_nan() {
            return Ok(None);
        }
        let target = (start.min(self.media_duration) + offset).max(0.0);
        if only_before && target <= self.media_position {
            return Ok(None);
        }
        self.seek_media_to_time(target)
    }

    pub fn skip_gap(
        &self,
        axes: Option<&[AxisId]>,
        minimum_skip: f64,
    ) -> Result<Option<TimeSpan>, MediaSeekError> {
        if axes.is_some_and(<[AxisId]>::is_empty) {
            return Ok(None);
        }
        // Upstream checks whether the requested axes are empty, then enumerates
        // every configured axis. Filtering here would change the selected gap.
        let mut selected = None;
        let mut first = true;
        for axis in &self.axes {
            let candidate = axis.keyframes().and_then(|frames| {
                let index = if axis.state.inside_script() {
                    axis.state.index as usize
                } else {
                    0
                };
                let after = frames.skip_gap(index)?;
                if after == index && axis.state.inside_script() {
                    return None;
                }
                frames.get(after).map(|frame| frame.position)
            });
            if first
                || compare_positions(
                    candidate.unwrap_or(f64::INFINITY),
                    selected.unwrap_or(f64::INFINITY),
                ) == Ordering::Less
            {
                selected = candidate;
                first = false;
            }
        }
        let Some(position) = selected else {
            return Ok(None);
        };
        if self.media_position >= position || position - self.media_position <= minimum_skip {
            return Ok(None);
        }
        self.seek_media_to_time(position)
    }

    pub fn set_media_loop_from_current_chapter(
        &mut self,
    ) -> Result<Option<TimeSpan>, MediaSeekError> {
        let Some(chapters) = self
            .axes
            .iter()
            .find_map(|axis| axis.script.as_ref()?.chapters.as_deref())
        else {
            return Ok(None);
        };
        let position = self.media_position;
        let chapter = chapters
            .iter()
            .find(|chapter| position >= chapter.start && position <= chapter.end)
            .or_else(|| {
                chapters.iter().find(|chapter| {
                    position >= chapter.start - 1.0 && position <= chapter.end + 1.0
                })
            });
        match chapter {
            Some(chapter) => self.set_media_loop(chapter.start, chapter.end),
            None => Ok(None),
        }
    }
}

fn marker_position<T>(
    markers: &[T],
    selection: MarkerSeek,
    current: f64,
    position: impl Fn(&T) -> f64,
    name: impl Fn(&T) -> Option<&ClrString>,
) -> Option<f64> {
    let index = match selection {
        MarkerSeek::Next => index_after(markers, current + 1.5, &position),
        MarkerSeek::Previous => index_after(markers, current - 1.5, &position).checked_sub(1)?,
        MarkerSeek::Index(index) => index,
        MarkerSeek::Name(target) => {
            return markers
                .iter()
                .find(|marker| match (name(marker), target.as_ref()) {
                    (Some(name), Some(target)) => ordinal::equals(name, target),
                    (None, None) => true,
                    _ => false,
                })
                .map(position);
        }
    };
    markers.get(index).map(position)
}

#[cfg(test)]
mod marker_tests {
    use std::{convert::Infallible, error::Error, sync::Arc};

    use crate::script::{Bookmark, Bookmarks, Chapter, Chapters, Resource};

    use super::*;

    #[test]
    fn marker_seek_preserves_ordinal_names_relative_edges_and_first_collections()
    -> Result<(), Box<dyn Error>> {
        let stroke = AxisId::STROKE;
        let surge = "L1".parse()?;
        let mut engine = Engine::new([(stroke, 0.5), (surge, 0.5)])?;
        engine.media_duration = 30.0;
        engine.media_position = 15.5;
        let mut observer = |_: &mut Engine, _| Ok::<_, Infallible>(());
        engine.set_script(
            surge,
            Some(Arc::new(Resource {
                chapters: Some(Arc::new(Chapters::from_chapters([Chapter {
                    name: Some("Café".into()),
                    start: 17.0,
                    end: 19.0,
                }]))),
                bookmarks: Some(Arc::new(Bookmarks::from_bookmarks([
                    Bookmark {
                        name: None,
                        position: 4.0,
                    },
                    Bookmark {
                        name: Some("".into()),
                        position: 14.0,
                    },
                ]))),
                ..Resource::default()
            })),
            &mut observer,
        )?;
        assert_eq!(
            engine.seek_media_marker(MarkerKind::Chapter, MarkerSeek::Next)?,
            Some(TimeSpan::from_ticks(170_000_000))
        );
        assert_eq!(
            engine.seek_media_marker(MarkerKind::Chapter, MarkerSeek::Name(Some("CAFÉ".into())))?,
            Some(TimeSpan::from_ticks(170_000_000))
        );
        assert_eq!(
            engine.seek_media_marker(MarkerKind::Bookmark, MarkerSeek::Previous)?,
            Some(TimeSpan::from_ticks(40_000_000))
        );
        assert_eq!(
            engine.seek_media_marker(MarkerKind::Bookmark, MarkerSeek::Name(None))?,
            Some(TimeSpan::from_ticks(40_000_000))
        );
        assert_eq!(
            engine.seek_media_marker(MarkerKind::Bookmark, MarkerSeek::Name(Some("".into())))?,
            Some(TimeSpan::from_ticks(140_000_000))
        );
        assert_eq!(
            engine.seek_media_marker(MarkerKind::Bookmark, MarkerSeek::Index(2))?,
            None
        );

        engine.set_script(
            stroke,
            Some(Arc::new(Resource {
                chapters: Some(Arc::new(Chapters::default())),
                ..Resource::default()
            })),
            &mut observer,
        )?;
        assert_eq!(
            engine.seek_media_marker(MarkerKind::Chapter, MarkerSeek::Index(0))?,
            None
        );
        assert_eq!(
            engine.seek_media_marker(MarkerKind::Bookmark, MarkerSeek::Index(0))?,
            Some(TimeSpan::from_ticks(40_000_000))
        );
        Ok(())
    }
}
