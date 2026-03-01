//! LINQ OrderBy's index sorting and stable ties from .NET9 (MIT, .NET Foundation).
//! Native collation equality need not be transitive, so Rust's sort is insufficient.

use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the comparer produced inconsistent sort bounds")]
pub struct InvalidComparer;

/// Compare only after enumeration succeeds. Preserve original index order for
/// equal keys, and finish sorting indices before moving any owned values.
pub fn order_by<T>(
    values: &mut [T],
    compare: impl Fn(&T, &T) -> Ordering,
) -> Result<(), InvalidComparer> {
    if values.len() < 2 {
        return Ok(());
    }
    let mut order: Vec<_> = (0..values.len()).collect();
    super::sort::comparisons(
        &mut order,
        &|left, right| match compare(&values[left], &values[right]) {
            Ordering::Equal => left.cmp(&right),
            order => order,
        },
    )?;
    // Apply each permutation cycle using swaps, without cloning path strings
    // or allocating another vector of complete records.
    for start in 0..order.len() {
        let mut current = start;
        loop {
            let next = order[current];
            order[current] = current;
            if next == start {
                break;
            }
            values.swap(current, next);
            current = next;
        }
    }
    Ok(())
}
