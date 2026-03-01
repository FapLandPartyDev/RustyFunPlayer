//! Rebuilds a published file from the blocks an older copy already holds.
//!
//! A zsync control file, as `zsyncmake` 0.6 writes it next to a release,
//! lists the new file's length, SHA-1 and, for every block, a weak rolling
//! checksum and a truncated MD4. The old copy is scanned one byte at a time
//! with the rolling checksum. A window that agrees with a block on both
//! checksums is copied into place, and only the blocks no window supplied
//! are downloaded. The caller checks the finished file's SHA-1.
//!
//! The short checksums `zsyncmake` stores for large files are only safe in
//! pairs: when the control file asks for two sequential matches, a block is
//! taken from the old copy only together with the block after it, or when
//! it directly follows a block that was just taken.

use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    ops::Range,
};

use md4::{Digest, Md4};

/// Files larger than this are not rebuilt.
pub(super) const MAX_LENGTH: u64 = 4 << 30;
/// Range requests closer together than this are merged into one.
const MERGE_GAP: u64 = 256 * 1024;
/// How much of the old copy is read at a time.
const CHUNK: usize = 4 << 20;
/// Weak checksum filter size in bits; a miss here skips the table lookup.
const FILTER_BITS: u32 = 24;

#[derive(Debug, thiserror::Error)]
pub enum ControlError {
    #[error("The update's block list is not a zsync 0.6 control file")]
    Format,
    #[error("The update's block list lacks its {0} header")]
    Missing(&'static str),
    #[error("The update's block list has an invalid {0} header")]
    Invalid(&'static str),
    #[error("The update's block list describes a compressed file")]
    Compressed,
}

/// The parsed control file of one published file.
#[derive(Debug)]
pub(super) struct Control {
    pub block_size: usize,
    pub length: u64,
    pub sha1: [u8; 20],
    seq_matches: usize,
    rsum_mask: u32,
    checksum_bytes: usize,
    blocks: Vec<BlockSum>,
}

#[derive(Clone, Copy, Debug)]
struct BlockSum {
    /// The weak checksum, already masked to the stored bytes.
    rsum: u32,
    /// The leading bytes of the block's MD4; the rest are zero.
    md4: [u8; 16],
}

impl Control {
    pub fn parse(data: &[u8]) -> Result<Self, ControlError> {
        let split = data
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .ok_or(ControlError::Format)?;
        let header = std::str::from_utf8(&data[..split]).map_err(|_| ControlError::Format)?;
        let body = &data[split + 2..];
        let mut fields = HashMap::new();
        for line in header.lines() {
            let (key, value) = line.split_once(':').ok_or(ControlError::Format)?;
            fields.insert(key.trim(), value.trim());
        }
        let field =
            |name: &'static str| fields.get(name).copied().ok_or(ControlError::Missing(name));
        if !field("zsync")?.starts_with("0.") {
            return Err(ControlError::Invalid("zsync"));
        }
        // A compressed control file rebuilds a gzip stream, not the file.
        if fields.contains_key("Z-Map2") || fields.contains_key("Recompress") {
            return Err(ControlError::Compressed);
        }
        let block_size: usize = field("Blocksize")?
            .parse()
            .ok()
            .filter(|size: &usize| size.is_power_of_two() && (256..=1 << 20).contains(size))
            .ok_or(ControlError::Invalid("Blocksize"))?;
        let length: u64 = field("Length")?
            .parse()
            .ok()
            .filter(|length| (1..=MAX_LENGTH).contains(length))
            .ok_or(ControlError::Invalid("Length"))?;
        let lengths: Vec<usize> = field("Hash-Lengths")?
            .split(',')
            .map(|part| part.trim().parse())
            .collect::<Result<_, _>>()
            .map_err(|_| ControlError::Invalid("Hash-Lengths"))?;
        let [seq_matches, rsum_bytes, checksum_bytes] = lengths[..] else {
            return Err(ControlError::Invalid("Hash-Lengths"));
        };
        if !(1..=2).contains(&seq_matches)
            || !(1..=4).contains(&rsum_bytes)
            || !(3..=16).contains(&checksum_bytes)
        {
            return Err(ControlError::Invalid("Hash-Lengths"));
        }
        let sha1 = decode_hex(field("SHA-1")?).ok_or(ControlError::Invalid("SHA-1"))?;
        let count = usize::try_from(length.div_ceil(block_size as u64))
            .map_err(|_| ControlError::Invalid("Length"))?;
        let entry = rsum_bytes + checksum_bytes;
        if body.len() != count * entry {
            return Err(ControlError::Format);
        }
        let rsum_mask = if rsum_bytes == 4 {
            u32::MAX
        } else {
            (1 << (8 * rsum_bytes)) - 1
        };
        let blocks = body
            .chunks_exact(entry)
            .map(|entry| {
                let (rsum, checksum) = entry.split_at(rsum_bytes);
                let mut md4 = [0; 16];
                md4[..checksum_bytes].copy_from_slice(checksum);
                BlockSum {
                    rsum: rsum
                        .iter()
                        .fold(0, |sum, byte| (sum << 8) | u32::from(*byte)),
                    md4,
                }
            })
            .collect();
        Ok(Self {
            block_size,
            length,
            sha1,
            seq_matches,
            rsum_mask,
            checksum_bytes,
            blocks,
        })
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// The bytes of the file block `index` covers.
    fn block_range(&self, index: usize) -> Range<u64> {
        let start = index as u64 * self.block_size as u64;
        start..(start + self.block_size as u64).min(self.length)
    }

    fn strong_matches(&self, index: usize, window: &[u8]) -> bool {
        md4(window)[..self.checksum_bytes] == self.blocks[index].md4[..self.checksum_bytes]
    }

    fn weak_matches(&self, index: usize, rsum: u32) -> bool {
        rsum & self.rsum_mask == self.blocks[index].rsum
    }

    /// The lookup key of a window, or of a window and the one after it.
    fn key(&self, first: u32, second: u32) -> u64 {
        let first = u64::from(first & self.rsum_mask);
        if self.seq_matches > 1 {
            (first << 32) | u64::from(second & self.rsum_mask)
        } else {
            first
        }
    }

    /// The byte ranges still to download, merged where close.
    pub fn missing_ranges(&self, present: &[bool]) -> Vec<Range<u64>> {
        let mut ranges: Vec<Range<u64>> = Vec::new();
        for (index, _) in present.iter().enumerate().filter(|(_, present)| !**present) {
            let range = self.block_range(index);
            match ranges.last_mut() {
                Some(last) if range.start - last.end <= MERGE_GAP => last.end = range.end,
                _ => ranges.push(range),
            }
        }
        ranges
    }

    /// The blocks of `ranges`, which were downloaded rather than reused.
    pub fn bytes_in(ranges: &[Range<u64>]) -> u64 {
        ranges.iter().map(|range| range.end - range.start).sum()
    }
}

fn decode_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.as_bytes();
    if text.len() != 2 * N {
        return None;
    }
    let mut bytes = [0; N];
    for (byte, pair) in bytes.iter_mut().zip(text.as_chunks::<2>().0) {
        let digit = |digit: u8| char::from(digit).to_digit(16);
        *byte = u8::try_from(digit(pair[0])? * 16 + digit(pair[1])?).ok()?;
    }
    Some(bytes)
}

fn md4(block: &[u8]) -> [u8; 16] {
    let mut digest = [0; 16];
    digest.copy_from_slice(&Md4::digest(block));
    digest
}

/// The zsync rolling checksum: the byte sum and the position-weighted sum.
#[derive(Clone, Copy)]
struct Rsum {
    a: u16,
    b: u16,
}

impl Rsum {
    fn of(window: &[u8]) -> Self {
        let mut rsum = Self { a: 0, b: 0 };
        let mut weight = window.len() as u16;
        for &byte in window {
            rsum.a = rsum.a.wrapping_add(u16::from(byte));
            rsum.b = rsum.b.wrapping_add(weight.wrapping_mul(u16::from(byte)));
            weight = weight.wrapping_sub(1);
        }
        rsum
    }

    /// Moves a window of `size` bytes one byte on.
    fn roll(&mut self, leaving: u8, entering: u8, size: usize) {
        self.a = self
            .a
            .wrapping_add(u16::from(entering))
            .wrapping_sub(u16::from(leaving));
        self.b = self
            .b
            .wrapping_add(self.a)
            .wrapping_sub((size as u16).wrapping_mul(u16::from(leaving)));
    }

    fn value(self) -> u32 {
        (u32::from(self.a) << 16) | u32::from(self.b)
    }
}

/// The blocks to look up by window checksum, with a bit filter in front.
struct Index {
    filter: Vec<u64>,
    table: HashMap<u64, Vec<u32>>,
}

impl Index {
    fn new(control: &Control) -> Self {
        let mut index = Self {
            filter: vec![0; 1 << (FILTER_BITS - 6)],
            table: HashMap::new(),
        };
        // With sequential matches a block is found together with its
        // successor; the last block is reached by following its predecessor.
        let count = control.blocks.len() + 1 - control.seq_matches;
        for block in 0..count {
            let next = control.blocks.get(block + 1).map_or(0, |next| next.rsum);
            let key = control.key(control.blocks[block].rsum, next);
            let bit = Self::bit(key);
            index.filter[bit / 64] |= 1 << (bit % 64);
            index.table.entry(key).or_default().push(block as u32);
        }
        index
    }

    fn bit(key: u64) -> usize {
        (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - FILTER_BITS)) as usize
    }

    fn candidates(&self, key: u64) -> &[u32] {
        let bit = Self::bit(key);
        if self.filter[bit / 64] & (1 << (bit % 64)) == 0 {
            return &[];
        }
        self.table.get(&key).map_or(&[], Vec::as_slice)
    }
}

/// Writes every block of `control` found in `seed` into `output` and
/// returns which blocks it found. `progress` receives the seed bytes read.
pub(super) fn reuse(
    control: &Control,
    seed: &mut impl Read,
    output: &mut File,
    progress: &mut dyn FnMut(u64),
) -> io::Result<Vec<bool>> {
    let size = control.block_size;
    let span = size * control.seq_matches;
    let index = Index::new(control);
    let mut present = vec![false; control.blocks.len()];
    let mut buffer: Vec<u8> = Vec::with_capacity(CHUNK + 2 * span);
    let mut consumed = 0u64;
    let mut start = 0;
    let mut ended = false;
    // The window checksums at `start`, if current.
    let mut sums: Option<(Rsum, Rsum)> = None;
    // The block expected next after a match, tried before any lookup.
    let mut follows: Option<usize> = None;
    loop {
        if start >= CHUNK {
            buffer.drain(..start);
            consumed += start as u64;
            progress(consumed);
            start = 0;
        }
        while !ended && buffer.len() < start + span + 1 {
            let filled = buffer.len();
            buffer.resize(filled + CHUNK, 0);
            let read = seed.read(&mut buffer[filled..])?;
            buffer.truncate(filled + read);
            if read == 0 {
                // The last block of a file is checksummed padded with zeros.
                buffer.resize(filled + span, 0);
                ended = true;
            }
        }
        if buffer.len() < start + span {
            break;
        }
        let window = &buffer[start..start + size];
        let next = &buffer[start + size..start + span];
        let (first, second) = *sums.get_or_insert_with(|| (Rsum::of(window), Rsum::of(next)));

        let mut matched = false;
        if let Some(block) = follows.take()
            && control.weak_matches(block, first.value())
            && control.strong_matches(block, window)
        {
            write_block(control, output, block, window)?;
            present[block] = true;
            follows = Some(block + 1).filter(|next| *next < control.blocks.len());
            matched = true;
        }
        if !matched {
            let candidates = index.candidates(control.key(first.value(), second.value()));
            let mut strong = None;
            for &block in candidates {
                let block = block as usize;
                let (first_ok, second_ok) = *strong.get_or_insert_with(|| {
                    let digest = md4(window);
                    let next_digest = (control.seq_matches > 1).then(|| md4(next));
                    (digest, next_digest)
                });
                let checksum = control.checksum_bytes;
                if first_ok[..checksum] != control.blocks[block].md4[..checksum] {
                    continue;
                }
                if let Some(next_digest) = second_ok
                    && next_digest[..checksum] != control.blocks[block + 1].md4[..checksum]
                {
                    continue;
                }
                write_block(control, output, block, window)?;
                present[block] = true;
                if control.seq_matches > 1 {
                    write_block(control, output, block + 1, next)?;
                    present[block + 1] = true;
                }
                if !matched {
                    follows = Some(block + 1).filter(|next| *next < control.blocks.len());
                }
                matched = true;
            }
        }
        if matched {
            start += size;
            sums = None;
        } else {
            let Some(&entering) = buffer.get(start + span) else {
                break;
            };
            let leaving = buffer[start];
            let middle = buffer[start + size];
            let (mut first, mut second) = (first, second);
            first.roll(leaving, middle, size);
            if control.seq_matches > 1 {
                second.roll(middle, entering, size);
            }
            sums = Some((first, second));
            start += 1;
        }
    }
    progress(consumed + start as u64);
    Ok(present)
}

fn write_block(control: &Control, output: &mut File, block: usize, data: &[u8]) -> io::Result<()> {
    let range = control.block_range(block);
    output.seek(SeekFrom::Start(range.start))?;
    output.write_all(&data[..(range.end - range.start) as usize])
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Writes a control file for `data` the way `zsyncmake` 0.6.2 does.
    pub(crate) fn control_for(data: &[u8], block_size: usize, lengths: [usize; 3]) -> Vec<u8> {
        use sha1::Sha1;
        let [seq_matches, rsum_bytes, checksum_bytes] = lengths;
        let sha1: String = Sha1::digest(data)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let mut control = format!(
            "zsync: 0.6.2\nFilename: file\nMTime: Tue, 01 Jan 2030 00:00:00 +0000\n\
             Blocksize: {block_size}\nLength: {}\nHash-Lengths: {seq_matches},{rsum_bytes},{checksum_bytes}\n\
             URL: file\nSHA-1: {sha1}\n\n",
            data.len()
        )
        .into_bytes();
        for block in data.chunks(block_size) {
            let mut padded = block.to_vec();
            padded.resize(block_size, 0);
            control.extend_from_slice(&Rsum::of(&padded).value().to_be_bytes()[4 - rsum_bytes..]);
            control.extend_from_slice(&md4(&padded)[..checksum_bytes]);
        }
        control
    }

    /// Deterministic bytes that do not repeat at block scale.
    pub(crate) fn noise(seed: u64, length: usize) -> Vec<u8> {
        let mut state = seed | 1;
        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect()
    }

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    /// Rebuilds `new` from `old`, filling the missing blocks the way the
    /// downloader does.
    fn rebuild_from(old: &[u8], new: &[u8], control: &Control) -> TestResult<(Vec<u8>, Vec<bool>)> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("out");
        let mut output = File::create_new(&path)?;
        output.set_len(control.length)?;
        let present = reuse(control, &mut &old[..], &mut output, &mut |_| {})?;
        let mut rebuilt = std::fs::read(&path)?;
        for range in control.missing_ranges(&present) {
            let range = range.start as usize..range.end as usize;
            rebuilt[range.clone()].copy_from_slice(&new[range]);
        }
        Ok((rebuilt, present))
    }

    fn rebuild(
        old: &[u8],
        new: &[u8],
        lengths: [usize; 3],
    ) -> TestResult<(Vec<u8>, Vec<bool>, Control)> {
        let control = Control::parse(&control_for(new, 1024, lengths))?;
        let (rebuilt, present) = rebuild_from(old, new, &control)?;
        Ok((rebuilt, present, control))
    }

    #[test]
    fn the_rolling_checksum_matches_a_fresh_one() {
        let data = noise(7, 5000);
        let size = 512;
        let mut rolling = Rsum::of(&data[..size]);
        for start in 1..data.len() - size {
            rolling.roll(data[start - 1], data[start + size - 1], size);
            assert_eq!(
                rolling.value(),
                Rsum::of(&data[start..start + size]).value(),
                "{start}"
            );
        }
    }

    #[test]
    fn shifted_and_edited_content_is_reused() -> TestResult {
        let old = noise(1, 40 * 1024 + 300);
        // Insert bytes near the start, change a block in the middle and
        // append a tail, as a rebuilt image moves and changes content.
        let mut new = noise(2, 77);
        new.extend_from_slice(&old[..20 * 1024]);
        new.extend_from_slice(&noise(3, 1024));
        new.extend_from_slice(&old[21 * 1024..]);
        new.extend_from_slice(&noise(4, 999));
        for lengths in [[2, 2, 5], [1, 4, 16], [2, 3, 4]] {
            let (rebuilt, present, control) = rebuild(&old, &new, lengths)?;
            assert_eq!(rebuilt, new, "{lengths:?}");
            let reused = present.iter().filter(|present| **present).count();
            // Every block made only of old content is found; the blocks
            // spanning an insertion edge or new bytes are downloaded.
            assert!(
                reused + 6 >= control.block_count(),
                "{lengths:?}: reused {reused} of {}",
                control.block_count()
            );
        }
        Ok(())
    }

    #[test]
    fn an_identical_copy_downloads_nothing() -> TestResult {
        let data = noise(9, 10 * 1024 + 17);
        let (rebuilt, present, control) = rebuild(&data, &data, [2, 2, 5])?;
        assert_eq!(rebuilt, data);
        assert!(control.missing_ranges(&present).is_empty(), "{present:?}");
        Ok(())
    }

    #[test]
    fn unrelated_content_downloads_everything() -> TestResult {
        let (rebuilt, present, control) = rebuild(&noise(5, 8192), &noise(6, 8192), [2, 2, 5])?;
        assert_eq!(rebuilt, noise(6, 8192));
        assert_eq!(control.missing_ranges(&present), vec![0..8192]);
        Ok(())
    }

    #[test]
    fn missing_blocks_merge_across_small_gaps() -> TestResult {
        let control = Control::parse(&control_for(&noise(1, 1024 * 1024), 1024, [2, 2, 5]))?;
        let mut present = vec![true; control.block_count()];
        present[0] = false;
        present[10] = false;
        present[1000] = false;
        assert_eq!(
            control.missing_ranges(&present),
            [0..11 * 1024, 1000 * 1024..1001 * 1024]
        );
        Ok(())
    }

    #[test]
    fn malformed_control_files_are_rejected() {
        let good = control_for(&noise(1, 3000), 1024, [2, 2, 5]);
        assert!(Control::parse(&good).is_ok());
        let text = String::from_utf8_lossy(&good[..good.len() - 21]).into_owned();
        for (from, to) in [
            ("Blocksize: 1024", "Blocksize: 1000"),
            ("Hash-Lengths: 2,2,5", "Hash-Lengths: 3,2,5"),
            ("Length: 3000", "Length: 0"),
            ("zsync: 0.6.2", "zsync: 1.0"),
            ("SHA-1: ", "SHA-1: 0"),
            ("URL: file", "Z-Map2: 1"),
        ] {
            let mut changed = text.replacen(from, to, 1).into_bytes();
            changed.extend_from_slice(&good[good.len() - 21..]);
            assert!(Control::parse(&changed).is_err(), "{to}");
        }
        assert!(Control::parse(&good[..good.len() - 1]).is_err());
    }

    #[test]
    fn zsyncmake_output_rebuilds_its_file() -> TestResult {
        // `zsyncmake 0.6.4 -b 1024 -u noise.bin` of `noise(11, 65_659)`.
        let written = include_bytes!("../../tests/fixtures/zsync/noise.bin.zsync");
        let data = noise(11, 65536 + 123);
        let control = Control::parse(written)?;
        assert_eq!(control.length, data.len() as u64);
        assert_eq!(
            (
                control.block_size,
                control.seq_matches,
                control.checksum_bytes
            ),
            (1024, 1, 6)
        );
        // The block checksums agree with ones computed here.
        let body = |control: &[u8]| {
            let split = control.windows(2).position(|pair| pair == b"\n\n");
            split.map(|split| control[split + 2..].to_vec())
        };
        assert_eq!(body(written), body(&control_for(&data, 1024, [1, 3, 6])));

        let mut old = data.clone();
        old.drain(30_000..30_500);
        old.splice(0..0, noise(12, 3000));
        let (rebuilt, present) = rebuild_from(&old, &data, &control)?;
        assert_eq!(control.missing_ranges(&present), vec![29 * 1024..30 * 1024]);
        assert_eq!(rebuilt, data);
        use sha1::Sha1;
        assert_eq!(Sha1::digest(&rebuilt)[..], control.sha1);
        Ok(())
    }
}
