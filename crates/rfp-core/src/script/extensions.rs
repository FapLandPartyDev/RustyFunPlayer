//! One-time DeviceAxisUtils suffix cache from public 1.32.1 (MIT).
//! The caller supplies default-device aliases followed by activated-axis aliases,
//! and the current culture's comparer. Later alias/culture changes keep this cache.

use crate::text::ClrString;
use std::{
    cmp::Ordering,
    collections::HashSet,
    sync::{Arc, Mutex, OnceLock},
};

use super::sort;

#[derive(Debug, Default)]
pub struct ExtensionCache(Mutex<Option<Arc<[ClrString]>>>);

impl ExtensionCache {
    pub fn get_or_init<'a>(
        &self,
        aliases: impl IntoIterator<Item = Option<&'a ClrString>>,
        compare: impl Fn(&ClrString, &ClrString) -> Ordering,
    ) -> Arc<[ClrString]> {
        if let Some(cached) = self.load() {
            return cached;
        }
        // The original field's ??= does not serialize initialization. Build
        // without the lock so simultaneous initializers can each publish.
        let values: Arc<[ClrString]> = {
            let mut distinct = HashSet::new();
            let mut values = Vec::new();
            static DOT: OnceLock<ClrString> = OnceLock::new();
            let prefix = DOT.get_or_init(|| ClrString::from("."));
            for alias in aliases {
                if alias.is_some_and(|name| name.utf16_units().eq([42])) {
                    continue;
                }
                let name = alias.map_or_else(|| prefix.clone(), |alias| prefix.concat(alias));
                if distinct.insert(name.clone()) {
                    values.push(name);
                }
            }
            let mut indices: Vec<_> = (0..values.len()).collect();
            sort::indices(&mut indices, &|a, b| compare(&values[a], &values[b]));
            // ImmutableSortedSet removes adjacent comparer-equal inputs after
            // its unstable .NET sort; the surviving spelling is observable.
            let kept: Vec<_> = indices
                .iter()
                .enumerate()
                .filter(|&(position, &index)| {
                    // Compare adjacent sorted inputs even when the preceding
                    // value was discarded. Do not assume collation equality
                    // is transitive for ICU's ignorable/combining sequences.
                    position == 0
                        || compare(&values[index], &values[indices[position - 1]])
                            != Ordering::Equal
                })
                .map(|(_, &index)| values[index].clone())
                .collect();
            if kept.is_empty() {
                static EMPTY: OnceLock<Arc<[ClrString]>> = OnceLock::new();
                EMPTY.get_or_init(|| Arc::from([])).clone()
            } else {
                kept.into()
            }
        };
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(values.clone());
        // Read after publication, as the source getter does. A competing
        // initializer may have replaced the field between these operations.
        self.load().unwrap_or(values)
    }

    fn load(&self) -> Option<Arc<[ClrString]>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}
