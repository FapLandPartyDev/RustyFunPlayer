//! Shared bounded decoding for full URI unescaping and IRI transformation.

/// A UTF-8 scalar needs at most eleven UTF-16 units after its first '%'.
/// Fixed lookahead avoids cloning owned iterators or allocating a replay queue.
#[derive(Debug)]
pub(super) struct Lookahead<I: Iterator<Item = u16>> {
    input: std::iter::Fuse<I>,
    buffer: [u16; 11],
    filled: usize,
}

impl<I: Iterator<Item = u16>> Lookahead<I> {
    pub(super) fn new(input: I) -> Self {
        Self {
            input: input.fuse(),
            buffer: [0; 11],
            filled: 0,
        }
    }

    pub(super) fn peek(&mut self, index: usize) -> Option<u16> {
        assert!(
            index < self.buffer.len(),
            "percent lookahead exceeds one scalar"
        );
        while self.filled <= index {
            self.buffer[self.filled] = self.input.next()?;
            self.filled += 1;
        }
        Some(self.buffer[index])
    }

    pub(super) fn discard(&mut self, count: usize) {
        self.buffer.copy_within(count..self.filled, 0);
        self.filled -= count;
    }

    pub(super) fn next(&mut self) -> Option<u16> {
        if self.filled == 0 {
            self.input.next()
        } else {
            let first = self.buffer[0];
            self.discard(1);
            Some(first)
        }
    }
}

pub(super) fn decode(first: u16, second: u16) -> Option<u8> {
    Some((hex(first)? << 4) | hex(second)?)
}

pub(super) fn byte<I: Iterator<Item = u16>>(input: &mut Lookahead<I>, offset: usize) -> Option<u8> {
    decode(input.peek(offset)?, input.peek(offset + 1)?)
}

/// The first byte's two hex units remain buffered. Return the scalar and number
/// of buffered units to discard only when the entire encoding is valid.
pub(super) fn utf8<I: Iterator<Item = u16>>(
    first: u8,
    input: &mut Lookahead<I>,
) -> Option<(char, usize)> {
    let width = match first {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return None,
    };
    let mut bytes = [first, 0, 0, 0];
    for (index, slot) in bytes[1..width].iter_mut().enumerate() {
        let offset = 2 + index * 3;
        if input.peek(offset) != Some(37) {
            return None;
        }
        *slot = byte(input, offset + 1)?;
    }
    Some((
        std::str::from_utf8(&bytes[..width]).ok()?.chars().next()?,
        width * 3 - 1,
    ))
}

pub(super) fn encode(byte: u8, output: &mut Vec<u16>) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    output.extend_from_slice(&[
        37,
        u16::from(HEX[usize::from(byte >> 4)]),
        u16::from(HEX[usize::from(byte & 15)]),
    ]);
}

fn hex(unit: u16) -> Option<u8> {
    match unit {
        48..=57 => Some((unit - 48) as u8),
        65..=70 => Some((unit - 65 + 10) as u8),
        97..=102 => Some((unit - 97 + 10) as u8),
        _ => None,
    }
}
