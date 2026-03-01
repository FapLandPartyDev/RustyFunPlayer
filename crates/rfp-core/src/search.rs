use std::cmp::Ordering;

pub(crate) fn compare_positions(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b)
        .unwrap_or_else(|| match (a.is_nan(), b.is_nan()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Less,
            _ => Ordering::Greater,
        })
}

/// .NET List.BinarySearch uses the lower middle of an inclusive range.
pub(crate) fn index_after<T>(items: &[T], position: f64, get: impl Fn(&T) -> f64) -> usize {
    if items.is_empty() || position < get(&items[0]) {
        return 0;
    }
    if position > get(&items[items.len() - 1]) {
        return items.len();
    }
    let mut low = 0;
    let mut high = items.len();
    while low < high {
        let middle = low + (high - low - 1) / 2;
        match compare_positions(get(&items[middle]), position) {
            Ordering::Equal => return middle,
            Ordering::Less => low = middle + 1,
            Ordering::Greater => high = middle,
        }
    }
    low
}
