//! Lays a catalog's scenes out one after another in a single script, as EDI
//! bundles a game's galleries, so the device loads it once and each scene
//! starts with a play request at its offset.

use super::render::Action;

/// Time before each scene that holds its first position, so a play request
/// that lands slightly early does not show the previous scene.
const PREROLL_MS: u64 = 2000;
/// Time after a scene that does not loop, holding its last position.
const HOLD_MS: u64 = 5000;
/// Looping scenes repeat in the script for at least this long, plus
/// `LOOP_OVERRUN_MS`, so the device keeps moving until the source's next
/// loop restart reaches it.
const MIN_LOOP_MS: u64 = 7000;
const LOOP_OVERRUN_MS: u64 = 2000;

pub(super) struct BundleScene<'a> {
    pub(super) actions: Option<&'a [Action]>,
    pub(super) duration_ms: u64,
    pub(super) looped: bool,
}

pub(super) struct Bundle {
    pub(super) actions: Vec<Action>,
    /// Where each scene starts, for scenes with actions.
    pub(super) offsets: Vec<Option<u64>>,
}

pub(super) fn layout(scenes: &[BundleScene<'_>]) -> Bundle {
    let mut actions: Vec<Action> = Vec::new();
    let mut offsets = Vec::with_capacity(scenes.len());
    let mut cursor = 0;
    for scene in scenes {
        let Some(script) = scene.actions.filter(|script| !script.is_empty()) else {
            offsets.push(None);
            continue;
        };
        let (Some(first), Some(last)) = (script.first(), script.last()) else {
            offsets.push(None);
            continue;
        };
        push(&mut actions, cursor, first.pos);
        let offset = cursor + PREROLL_MS;
        offsets.push(Some(offset));
        let duration = scene.duration_ms.max(last.at);
        if scene.looped && duration > 0 {
            let repeats = MIN_LOOP_MS.div_ceil(duration);
            let end = repeats * duration + LOOP_OVERRUN_MS;
            let mut start = 0;
            while start < end {
                for action in script.iter().filter(|action| start + action.at <= end) {
                    push(&mut actions, offset + start + action.at, action.pos);
                }
                start += duration;
            }
            cursor = offset + end + 1;
        } else {
            for action in script {
                push(&mut actions, offset + action.at, action.pos);
            }
            push(&mut actions, offset + duration + HOLD_MS, last.pos);
            cursor = offset + duration + HOLD_MS + 1;
        }
    }
    Bundle { actions, offsets }
}

/// Appends a point. A point at the time of the previous one replaces it, as
/// the start of a loop's next repeat replaces the end of the last.
fn push(actions: &mut Vec<Action>, at: u64, pos: u8) {
    match actions.last_mut() {
        Some(previous) if previous.at >= at => {
            previous.pos = pos;
        }
        _ => actions.push(Action { at, pos }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_follow_each_other_with_preroll_loops_and_holds() {
        let once = [Action { at: 0, pos: 10 }, Action { at: 1000, pos: 90 }];
        let looped = [
            Action { at: 0, pos: 0 },
            Action { at: 2000, pos: 100 },
            Action { at: 4000, pos: 0 },
        ];
        let bundle = layout(&[
            BundleScene {
                actions: Some(&once),
                duration_ms: 1000,
                looped: false,
            },
            BundleScene {
                actions: None,
                duration_ms: 500,
                looped: false,
            },
            BundleScene {
                actions: Some(&looped),
                duration_ms: 4000,
                looped: true,
            },
        ]);
        assert_eq!(bundle.offsets, [Some(2000), None, Some(10_001)]);
        assert!(
            bundle
                .actions
                .windows(2)
                .all(|pair| pair[0].at < pair[1].at)
        );
        let at = |time| {
            bundle
                .actions
                .iter()
                .find(|action| action.at == time)
                .map(|a| a.pos)
        };
        assert_eq!(at(0), Some(10));
        assert_eq!(at(3000), Some(90));
        // The hold after the first scene.
        assert_eq!(at(8000), Some(90));
        // The loop repeats twice to pass 7 s and runs 2 s beyond.
        assert_eq!(at(8001), Some(0));
        assert_eq!(at(10_001 + 4000), Some(0));
        assert_eq!(at(10_001 + 6000), Some(100));
        assert_eq!(at(10_001 + 10_000), Some(100));
        assert_eq!(
            bundle.actions.last().map(|action| action.at),
            Some(10_001 + 10_000)
        );
    }
}
