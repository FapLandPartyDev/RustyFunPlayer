//! Minimized native cache regressions. Comparer matrices come from .NET9/ICU72.

use rfp_core::{script::extensions::ExtensionCache, text::ClrString};
use std::{cmp::Ordering, sync::Arc};

fn texts(values: &[&str]) -> Vec<ClrString> {
    values.iter().map(|&value| ClrString::from(value)).collect()
}

#[test]
fn nontransitive_collation_compares_adjacent_sorted_inputs() {
    // Native th-TH: A=B and A=C, but B<C. Last-kept dedup wrongly removes C.
    let aliases = texts(&["\u{301}", "", "\u{ad}\u{301}"]);
    let keys = texts(&[".\u{301}", ".", ".\u{ad}\u{301}"]);
    let cache = ExtensionCache::default();
    let selected = cache.get_or_init(aliases.iter().map(Some), |a, b| {
        if a == &keys[1] && b == &keys[2] {
            Ordering::Less
        } else if a == &keys[2] && b == &keys[1] {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
    assert_eq!(&*selected, &[keys[0].clone(), keys[2].clone()]);

    // Native en-US-u-ka-shifted: A=B and B=C, but A<C. Last-kept dedup
    // wrongly keeps C. The original compares C to discarded B and removes it.
    let aliases = texts(&["\u{ad}", "\u{301}", "\0\u{ad}\u{301}"]);
    let keys = texts(&[".\u{ad}", ".\u{301}", ".\0\u{ad}\u{301}"]);
    let selected = ExtensionCache::default().get_or_init(aliases.iter().map(Some), |a, b| {
        if a == &keys[0] && b == &keys[2] {
            Ordering::Less
        } else if a == &keys[2] && b == &keys[0] {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
    assert_eq!(&*selected, &[keys[0].clone()]);
}

#[test]
fn cached_values_survive_alias_and_comparer_changes_without_polling() {
    let aliases = texts(&["*", "roll", "ROLL", "", "roll"]);
    let cache = ExtensionCache::default();
    let selected = cache.get_or_init(aliases.iter().map(Some), |a, b| {
        a.utf16_units().cmp(b.utf16_units())
    });
    let repeated = cache.get_or_init(
        std::iter::from_fn(|| panic!("cached aliases were polled")),
        |_, _| panic!("cached comparer was polled"),
    );
    assert!(Arc::ptr_eq(&selected, &repeated));
    assert_eq!(&*selected, texts(&[".", ".ROLL", ".roll"]));
}
