//! Regress the adversarially discovered owned-iterator quadratic copy path.

use std::{cell::Cell, rc::Rc, vec::IntoIter};

use rfp_core::media::uri::{iri, unescape};

#[derive(Debug)]
struct Counted {
    units: IntoIter<u16>,
    reads: Rc<Cell<usize>>,
}

impl Iterator for Counted {
    type Item = u16;
    fn next(&mut self) -> Option<Self::Item> {
        self.reads.set(self.reads.get() + 1);
        self.units.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.units.size_hint()
    }
}

fn counted(text: &str) -> (Counted, Rc<Cell<usize>>, usize) {
    let units: Vec<_> = text.encode_utf16().collect();
    let length = units.len();
    let reads = Rc::new(Cell::new(0));
    (
        Counted {
            units: units.into_iter(),
            reads: reads.clone(),
        },
        reads,
        length,
    )
}

#[test]
fn owned_non_clone_cursors_keep_original_text_and_bounded_reads() {
    // Expected text is independently observed from .NET9 public/private URI
    // helpers; malformed triples differ between IRI and full unescaping.
    for (input, iri_text, unescaped_text) in [
        ("%2F", "%2F", "/"),
        ("%F0%9F%A6%80", "🦀", "🦀"),
        ("%C0%AF", "%C0%AF", "%C0%AF"),
        ("%E2%28%A1", "%E2%28%A1", "%E2(%A1"),
        ("%%41", "%%41", "%A"),
        ("%", "%", "%"),
    ] {
        for count in [1, 256, 16384] {
            let input = input.repeat(count);
            let (cursor, reads, length) = counted(&input);
            assert_eq!(
                iri::transform(cursor, false).as_str(),
                Some(iri_text.repeat(count).as_str())
            );
            assert!(reads.get() <= length + 1);

            let (cursor, reads, length) = counted(&input);
            let mut output = vec![0xd800, 65];
            unescape::all_into(cursor, &mut output);
            let expected: Vec<_> = [0xd800, 65]
                .into_iter()
                .chain(unescaped_text.repeat(count).encode_utf16())
                .collect();
            assert_eq!(output, expected);
            assert!(reads.get() <= length + 1);
        }
    }
}

#[test]
fn constructor_gate_is_separate_from_text_transformation() {
    for (input, expected) in [
        ("%2F", false),
        ("%20", false),
        ("%%41", true),
        ("%41", true),
        ("%é", true),
    ] {
        let input = input.repeat(16384);
        let (cursor, reads, length) = counted(&input);
        assert_eq!(iri::needs_transform(cursor), expected);
        assert!(reads.get() <= length + 1);
    }
}
