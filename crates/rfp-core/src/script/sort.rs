//! .NET 9 ArraySortHelper introsort (MIT, .NET Foundation), specialized to indices.
//! Equal-key permutations are observable in ImmutableSortedSet's chosen spelling.

use super::ordering::InvalidComparer;
use std::{cmp::Ordering, convert::Infallible};

pub(super) fn indices(keys: &mut [usize], compare: &impl Fn(usize, usize) -> Ordering) {
    if keys.len() > 1 {
        let result = intro_sort(
            keys,
            2 * (keys.len().ilog2() + 1),
            compare,
            &|keys, compare| Ok::<_, Infallible>(partition(keys, compare)),
        );
        match result {
            Ok(()) => {}
            Err(impossible) => match impossible {},
        }
    }
}

pub(super) fn comparisons(
    keys: &mut [usize],
    compare: &impl Fn(usize, usize) -> Ordering,
) -> Result<(), InvalidComparer> {
    if keys.len() > 1 {
        intro_sort(
            keys,
            2 * (keys.len().ilog2() + 1),
            compare,
            &comparison_partition,
        )
    } else {
        Ok(())
    }
}

fn intro_sort<E, C, P>(
    mut keys: &mut [usize],
    mut depth: u32,
    compare: &C,
    partition: &P,
) -> Result<(), E>
where
    C: Fn(usize, usize) -> Ordering,
    P: Fn(&mut [usize], &C) -> Result<usize, E>,
{
    while keys.len() > 1 {
        if keys.len() <= 16 {
            match keys.len() {
                2 => swap_if_greater(keys, 0, 1, compare),
                3 => {
                    swap_if_greater(keys, 0, 1, compare);
                    swap_if_greater(keys, 0, 2, compare);
                    swap_if_greater(keys, 1, 2, compare);
                }
                _ => insertion_sort(keys, compare),
            }
            return Ok(());
        }
        if depth == 0 {
            heap_sort(keys, compare);
            return Ok(());
        }
        depth -= 1;
        let pivot = partition(keys, compare)?;
        let (left, rest) = keys.split_at_mut(pivot);
        intro_sort(&mut rest[1..], depth, compare, partition)?;
        keys = left;
    }
    Ok(())
}

fn swap_if_greater(
    keys: &mut [usize],
    a: usize,
    b: usize,
    compare: &impl Fn(usize, usize) -> Ordering,
) {
    if compare(keys[a], keys[b]) == Ordering::Greater {
        keys.swap(a, b);
    }
}

fn pivot(keys: &mut [usize], compare: &impl Fn(usize, usize) -> Ordering) -> (usize, usize) {
    let high = keys.len() - 1;
    let middle = high / 2;
    swap_if_greater(keys, 0, middle, compare);
    swap_if_greater(keys, 0, high, compare);
    swap_if_greater(keys, middle, high, compare);
    let pivot = keys[middle];
    keys.swap(middle, high - 1);
    (pivot, high)
}

fn partition(keys: &mut [usize], compare: &impl Fn(usize, usize) -> Ordering) -> usize {
    let (pivot, high) = pivot(keys, compare);
    let (mut left, mut right) = (0, high - 1);
    while left < right {
        while left < high - 1 {
            left += 1;
            if compare(pivot, keys[left]) != Ordering::Greater {
                break;
            }
        }
        while right > 0 {
            right -= 1;
            if compare(pivot, keys[right]) != Ordering::Less {
                break;
            }
        }
        if left >= right {
            break;
        }
        keys.swap(left, right);
    }
    if left != high - 1 {
        keys.swap(left, high - 1);
    }
    left
}

fn comparison_partition(
    keys: &mut [usize],
    compare: &impl Fn(usize, usize) -> Ordering,
) -> Result<usize, InvalidComparer> {
    let (pivot, high) = pivot(keys, compare);
    let (mut left, mut right) = (0, high - 1);
    while left < right {
        loop {
            left += 1;
            if compare(*keys.get(left).ok_or(InvalidComparer)?, pivot) != Ordering::Less {
                break;
            }
        }
        loop {
            right = right.checked_sub(1).ok_or(InvalidComparer)?;
            if compare(pivot, keys[right]) != Ordering::Less {
                break;
            }
        }
        if left >= right {
            break;
        }
        keys.swap(left, right);
    }
    if left != high - 1 {
        keys.swap(left, high - 1);
    }
    Ok(left)
}

fn insertion_sort(keys: &mut [usize], compare: &impl Fn(usize, usize) -> Ordering) {
    for index in 1..keys.len() {
        let value = keys[index];
        let mut position = index;
        while position > 0 && compare(value, keys[position - 1]) == Ordering::Less {
            keys[position] = keys[position - 1];
            position -= 1;
        }
        keys[position] = value;
    }
}

fn heap_sort(keys: &mut [usize], compare: &impl Fn(usize, usize) -> Ordering) {
    for root in (1..=keys.len() / 2).rev() {
        down_heap(keys, root, keys.len(), compare);
    }
    for end in (2..=keys.len()).rev() {
        keys.swap(0, end - 1);
        down_heap(keys, 1, end - 1, compare);
    }
}

fn down_heap(
    keys: &mut [usize],
    mut root: usize,
    count: usize,
    compare: &impl Fn(usize, usize) -> Ordering,
) {
    let value = keys[root - 1];
    while root <= count / 2 {
        let mut child = root * 2;
        if child < count && compare(keys[child - 1], keys[child]) == Ordering::Less {
            child += 1;
        }
        if compare(value, keys[child - 1]) != Ordering::Less {
            break;
        }
        keys[root - 1] = keys[child - 1];
        root = child;
    }
    keys[root - 1] = value;
}
