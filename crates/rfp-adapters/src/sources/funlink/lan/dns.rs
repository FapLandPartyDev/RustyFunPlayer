//! The little of DNS that browsing `_funlink._udp.local` needs: a PTR query,
//! and reading the PTR and TXT records of a response, with compressed names.

/// A domain name as its labels, lowercased, since DNS compares names without
/// regard to ASCII case.
pub(super) type Name = Vec<Vec<u8>>;

const TYPE_PTR: u16 = 12;
const TYPE_TXT: u16 = 16;
const CLASS_IN: u16 = 1;
/// The bit of the response flag in the header's flags.
const RESPONSE: u16 = 0x8000;
/// Pointers followed while reading one name; a loop ends here.
const MAX_JUMPS: usize = 32;
/// The longest name DNS allows, in its encoded form.
const MAX_NAME: usize = 255;

/// The service type peers register.
pub(super) fn service() -> Name {
    vec![b"_funlink".to_vec(), b"_udp".to_vec(), b"local".to_vec()]
}

/// One resource record of a response that browsing reads.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Record {
    /// A PTR record from `owner` to `target`.
    Ptr { owner: Name, target: Name, ttl: u32 },
    /// A TXT record of `owner` with its strings.
    Txt {
        owner: Name,
        strings: Vec<Vec<u8>>,
        /// The record's data length, which bounds the whole TXT record.
        length: usize,
        ttl: u32,
    },
}

/// A query for the PTR records of `_funlink._udp.local`, without known
/// answers, so that every peer answers.
pub(super) fn query() -> Vec<u8> {
    let mut packet = vec![0; 12];
    // One question.
    packet[5] = 1;
    write_name(&mut packet, &service());
    packet.extend_from_slice(&TYPE_PTR.to_be_bytes());
    packet.extend_from_slice(&CLASS_IN.to_be_bytes());
    packet
}

/// Appends `name` uncompressed.
pub(super) fn write_name(packet: &mut Vec<u8>, name: &Name) {
    for label in name {
        packet.push(u8::try_from(label.len()).unwrap_or(63).min(63));
        packet.extend_from_slice(&label[..label.len().min(63)]);
    }
    packet.push(0);
}

/// The PTR and TXT records of every section of a response; other records
/// are skipped. `None` for a query or a malformed packet.
pub(super) fn parse(packet: &[u8]) -> Option<Vec<Record>> {
    let number = |at: usize| Some(u16::from_be_bytes(packet.get(at..at + 2)?.try_into().ok()?));
    if number(2)? & RESPONSE == 0 {
        return None;
    }
    let questions = number(4)?;
    let records = usize::from(number(6)?) + usize::from(number(8)?) + usize::from(number(10)?);
    let mut at = 12;
    for _ in 0..questions {
        at = read_name(packet, at)?.1 + 4;
    }
    let mut found = Vec::new();
    for _ in 0..records {
        let (owner, next) = read_name(packet, at)?;
        let kind = number(next)?;
        let ttl = u32::from_be_bytes(packet.get(next + 4..next + 8)?.try_into().ok()?);
        let length = usize::from(number(next + 8)?);
        let data = next + 10;
        let end = data + length;
        let rdata = packet.get(data..end)?;
        match kind {
            TYPE_PTR => {
                let (target, _) = read_name(packet, data)?;
                found.push(Record::Ptr { owner, target, ttl });
            }
            TYPE_TXT => {
                let mut strings = Vec::new();
                let mut rest = rdata;
                while let Some((&size, tail)) = rest.split_first() {
                    let size = usize::from(size);
                    strings.push(tail.get(..size)?.to_vec());
                    rest = &tail[size..];
                }
                found.push(Record::Txt {
                    owner,
                    strings,
                    length,
                    ttl,
                });
            }
            _ => {}
        }
        at = end;
    }
    Some(found)
}

/// The name at `at`, following compression pointers, and where the data
/// after it starts.
fn read_name(packet: &[u8], mut at: usize) -> Option<(Name, usize)> {
    let mut name = Vec::new();
    let mut size = 0;
    let mut after = None;
    let mut jumps = 0;
    loop {
        let length = *packet.get(at)?;
        match length {
            0 => return Some((name, after.unwrap_or(at + 1))),
            1..=63 => {
                let label = packet.get(at + 1..at + 1 + usize::from(length))?;
                size += label.len() + 1;
                if size > MAX_NAME {
                    return None;
                }
                name.push(label.to_ascii_lowercase());
                at += 1 + usize::from(length);
            }
            0xc0..=0xff => {
                let low = *packet.get(at + 1)?;
                after.get_or_insert(at + 2);
                jumps += 1;
                if jumps > MAX_JUMPS {
                    return None;
                }
                at = usize::from(u16::from_be_bytes([length & 0x3f, low]));
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A response, as a peer sends it: the PTR record as the answer, the
    /// TXT record of the instance as an additional record, with the
    /// instance's name compressed against the PTR's data and the service's
    /// against the question-free header.
    pub(in crate::sources::funlink) fn response(instance: &str, txt: &[&str], ttl: u32) -> Vec<u8> {
        let mut packet = vec![0x00, 0x00, 0x84, 0x00, 0, 0, 0, 1, 0, 0, 0, 1];
        let service_at = packet.len();
        write_name(&mut packet, &service());
        packet.extend_from_slice(&TYPE_PTR.to_be_bytes());
        packet.extend_from_slice(&CLASS_IN.to_be_bytes());
        packet.extend_from_slice(&ttl.to_be_bytes());
        // The target: the instance label, then a pointer to the service.
        let length_at = packet.len();
        packet.extend_from_slice(&[0, 0]);
        let instance_at = packet.len();
        packet.push(u8::try_from(instance.len()).unwrap_or(63));
        packet.extend_from_slice(instance.as_bytes());
        packet.extend_from_slice(&pointer(service_at));
        let length = u16::try_from(packet.len() - instance_at).unwrap_or(0);
        packet[length_at..length_at + 2].copy_from_slice(&length.to_be_bytes());
        // The TXT record's owner points at the PTR's target.
        packet.extend_from_slice(&pointer(instance_at));
        packet.extend_from_slice(&TYPE_TXT.to_be_bytes());
        packet.extend_from_slice(&(CLASS_IN | 0x8000).to_be_bytes());
        packet.extend_from_slice(&ttl.to_be_bytes());
        let data: Vec<u8> = txt
            .iter()
            .flat_map(|entry| {
                std::iter::once(u8::try_from(entry.len()).unwrap_or(255)).chain(entry.bytes())
            })
            .collect();
        packet.extend_from_slice(&u16::try_from(data.len()).unwrap_or(0).to_be_bytes());
        packet.extend_from_slice(&data);
        packet
    }

    fn pointer(at: usize) -> [u8; 2] {
        (0xc000 | u16::try_from(at).unwrap_or(0)).to_be_bytes()
    }

    #[test]
    fn questions_and_authority_records_are_skipped() -> Result<(), &'static str> {
        let instance: Name = std::iter::once(b"sr6 f3a91c0e".to_vec())
            .chain(service())
            .collect();
        let record = |packet: &mut Vec<u8>, owner: &Name, kind: u16, data: &[u8]| {
            write_name(packet, owner);
            packet.extend_from_slice(&kind.to_be_bytes());
            packet.extend_from_slice(&CLASS_IN.to_be_bytes());
            packet.extend_from_slice(&15_u32.to_be_bytes());
            packet.extend_from_slice(&u16::try_from(data.len()).unwrap_or(0).to_be_bytes());
            packet.extend_from_slice(data);
        };
        // One question, answer, authority and additional record each.
        let mut packet = vec![0x00, 0x00, 0x84, 0x00, 0, 1, 0, 1, 0, 1, 0, 1];
        write_name(&mut packet, &service());
        packet.extend_from_slice(&TYPE_PTR.to_be_bytes());
        packet.extend_from_slice(&CLASS_IN.to_be_bytes());
        let mut target = Vec::new();
        write_name(&mut target, &instance);
        record(&mut packet, &service(), TYPE_PTR, &target);
        let host: Name = vec![b"sr6".to_vec(), b"local".to_vec()];
        record(&mut packet, &host, 1, &[192, 168, 1, 20]);
        record(&mut packet, &instance, TYPE_TXT, b"\x03v=1");
        let records = parse(&packet).ok_or("parse")?;
        assert_eq!(
            records,
            vec![
                Record::Ptr {
                    owner: service(),
                    target: instance.clone(),
                    ttl: 15,
                },
                Record::Txt {
                    owner: instance,
                    strings: vec![b"v=1".to_vec()],
                    length: 4,
                    ttl: 15,
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn responses_parse_with_compressed_names() -> Result<(), &'static str> {
        let packet = response("Stroker f3a91c0e", &["v=1", "id=sr6"], 15);
        let records = parse(&packet).ok_or("parse")?;
        let instance: Name = std::iter::once(b"stroker f3a91c0e".to_vec())
            .chain(service())
            .collect();
        assert_eq!(
            records,
            vec![
                Record::Ptr {
                    owner: service(),
                    target: instance.clone(),
                    ttl: 15,
                },
                Record::Txt {
                    owner: instance,
                    strings: vec![b"v=1".to_vec(), b"id=sr6".to_vec()],
                    length: 11,
                    ttl: 15,
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn queries_ask_for_the_service_and_are_not_read_as_responses() {
        let packet = query();
        assert_eq!(&packet[..12], &[0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert!(packet.ends_with(b"\x08_funlink\x04_udp\x05local\x00\x00\x0c\x00\x01"));
        assert_eq!(parse(&packet), None);
    }

    #[test]
    fn names_may_take_255_bytes_and_32_jumps_but_no_more() {
        let name = |last: usize| {
            let mut packet = Vec::new();
            for length in [63, 63, 63, last] {
                packet.push(u8::try_from(length).unwrap_or(0));
                packet.extend(std::iter::repeat_n(b'a', length));
            }
            packet.push(0);
            packet
        };
        // Four labels with their length bytes: 3 * 64 + 63 bytes.
        let longest = name(62);
        assert_eq!(
            read_name(&longest, 0).map(|(name, at)| (name.len(), at)),
            Some((4, 256))
        );
        assert_eq!(read_name(&name(63), 0), None);
        // A label at 0, then pointers each to the one before.
        let chain = |jumps: usize| {
            let mut packet = vec![1, b'a', 0];
            let mut previous = 0;
            for _ in 0..jumps {
                let at = packet.len();
                packet.extend_from_slice(&pointer(previous));
                previous = at;
            }
            (packet, previous)
        };
        let (packet, start) = chain(32);
        assert_eq!(
            read_name(&packet, start),
            Some((vec![b"a".to_vec()], start + 2))
        );
        let (packet, start) = chain(33);
        assert_eq!(read_name(&packet, start), None);
    }

    #[test]
    fn malformed_names_are_rejected() {
        // A pointer to itself loops.
        let mut packet = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        packet.extend_from_slice(&[0xc0, 12]);
        assert_eq!(parse(&packet), None);
        // A record that ends early.
        let mut short = response("x", &["v=1"], 15);
        short.truncate(short.len() - 2);
        assert_eq!(parse(&short), None);
    }
}
