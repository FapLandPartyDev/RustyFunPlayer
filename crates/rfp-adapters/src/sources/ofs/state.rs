//! OpenFunscripter's saved state, `state.ofs`, which holds whether its
//! WebSocket API server runs and on which port. OpenFunscripter reads the
//! file when it starts and writes it when it closes, so a change made while
//! it runs is lost. The file is CBOR: a map from each state's name to its
//! `State` and `TypeName`. Only the WebSocket API's two values are changed,
//! in place, so every other byte stays as OpenFunscripter wrote it.

use std::{
    ffi::OsStr,
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
};

/// The folders below the user's data folder that hold the state: SDL's
/// preference path for OpenFunscripter 3.
const FOLDER: [&str; 2] = ["OFS", "OFS3_data"];
pub const FILE: &str = "state.ofs";
const ENTRY: &str = "WebsocketApi";
const TYPE_NAME: &str = "WebsocketApiState";

/// The WebSocket API settings in a state file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Api {
    pub active: bool,
    pub port: Option<u16>,
}

/// Where a native OpenFunscripter of a user with these variables keeps its
/// state.
pub fn native_path(data_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    let data = match data_home.filter(|path| Path::new(path).is_absolute()) {
        Some(data) => PathBuf::from(data),
        None => Path::new(home.filter(|home| !home.is_empty())?).join(".local/share"),
    };
    Some(
        FOLDER
            .iter()
            .fold(data, |path, part| path.join(part))
            .join(FILE),
    )
}

/// Where a native OpenFunscripter of this user keeps its state.
pub fn user_path() -> Option<PathBuf> {
    native_path(
        std::env::var_os("XDG_DATA_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

/// Where a Windows OpenFunscripter keeps its state, given its user's
/// `AppData\Roaming` folder.
pub fn roaming_path(roaming: &Path) -> PathBuf {
    FOLDER
        .iter()
        .fold(roaming.to_path_buf(), |path, part| path.join(part))
        .join(FILE)
}

/// The WebSocket API settings in `state`, if it holds them.
pub fn read_api(state: &[u8]) -> Option<Api> {
    let fields = api_fields(state)?;
    let active = match state.get(fields.active?.start)? {
        0xf5 => true,
        0xf4 => false,
        _ => return None,
    };
    let port = fields.port.and_then(|port| match head(state, port.start)? {
        Head {
            major: 0, value, ..
        } => u16::try_from(value?).ok(),
        Head { major: 3, .. } => text(state, port.start)?.parse().ok(),
        _ => None,
    });
    Some(Api { active, port })
}

/// `state` with the WebSocket API turned on at `port`, or `None` when it is
/// not a state file this understands. Without any state, a file that holds
/// only the API's state, which OpenFunscripter completes with its defaults.
pub fn with_api(state: &[u8], port: u16) -> Option<Vec<u8>> {
    if state.is_empty() {
        return Some(entry_map(&[(ENTRY, &api_value(port))]));
    }
    if let Some(Fields {
        port: Some(port_range),
        active: Some(active_range),
    }) = api_fields(state)
    {
        let mut edits = [
            (port_range, encode_text(&port.to_string())),
            (active_range, vec![0xf5]),
        ];
        edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        let mut patched = state.to_vec();
        for (range, bytes) in edits {
            patched.splice(range, bytes);
        }
        return Some(patched);
    }
    set_entry(state, 0, ENTRY, &api_value(port))
}

/// Turns the API on at `port` in the state file at `path`, creating it when
/// missing. Returns whether the file changed. A file this does not
/// understand is left as it is.
pub fn enable(path: &Path, port: u16) -> io::Result<bool> {
    let state = match fs::read(path) {
        Ok(state) => state,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    if read_api(&state)
        == Some(Api {
            active: true,
            port: Some(port),
        })
    {
        return Ok(false);
    }
    let patched = with_api(&state, port).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not an OpenFunscripter state", path.display()),
        )
    })?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // Written beside and renamed, so OpenFunscripter never reads half a file.
    let partial = path.with_extension("ofs.partial");
    fs::write(&partial, patched)?;
    fs::rename(&partial, path)?;
    Ok(true)
}

#[derive(Debug, Default)]
struct Fields {
    port: Option<Range<usize>>,
    active: Option<Range<usize>>,
}

/// The byte ranges of the API's port and switch.
fn api_fields(state: &[u8]) -> Option<Fields> {
    let api = value_of(state, 0, ENTRY)?;
    let fields = value_of(state, api, "State")?;
    let range = |key| {
        let start = value_of(state, fields, key)?;
        Some(start..skip(state, start)?)
    };
    Some(Fields {
        port: range("port"),
        active: range("serverActive"),
    })
}

/// The API's state as OpenFunscripter writes it.
fn api_value(port: u16) -> Vec<u8> {
    let mut fields = encode_head(5, 2);
    fields.extend(encode_text("port"));
    fields.extend(encode_text(&port.to_string()));
    fields.extend(encode_text("serverActive"));
    fields.push(0xf5);
    entry_map(&[("State", &fields), ("TypeName", &encode_text(TYPE_NAME))])
}

fn entry_map(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut map = encode_head(5, entries.len() as u64);
    for (key, value) in entries {
        map.extend(encode_text(key));
        map.extend_from_slice(value);
    }
    map
}

/// The map at `at` in `bytes` with `key` set to the encoded `value`.
fn set_entry(bytes: &[u8], at: usize, key: &str, value: &[u8]) -> Option<Vec<u8>> {
    let map = head(bytes, at)?;
    if map.major != 5 {
        return None;
    }
    if let Some(start) = value_of(bytes, at, key) {
        let mut patched = bytes.to_vec();
        patched.splice(start..skip(bytes, start)?, value.iter().copied());
        return Some(patched);
    }
    let end = skip(bytes, at)?;
    let mut entry = encode_text(key);
    entry.extend_from_slice(value);
    let mut patched = bytes[..at].to_vec();
    match map.value {
        Some(count) => {
            patched.extend(encode_head(5, count + 1));
            patched.extend_from_slice(&bytes[map.end..end]);
            patched.extend(entry);
        }
        // An indefinite map ends with a break byte.
        None => {
            patched.extend_from_slice(&bytes[at..end - 1]);
            patched.extend(entry);
            patched.push(0xff);
        }
    }
    patched.extend_from_slice(&bytes[end..]);
    Some(patched)
}

/// Where the value of `key` starts in the map at `at`.
fn value_of(bytes: &[u8], at: usize, key: &str) -> Option<usize> {
    let map = head(bytes, at)?;
    if map.major != 5 {
        return None;
    }
    let mut cursor = map.end;
    let mut remaining = map.value;
    loop {
        match remaining {
            Some(0) => return None,
            None if *bytes.get(cursor)? == 0xff => return None,
            _ => {}
        }
        let value = skip(bytes, cursor)?;
        if text(bytes, cursor) == Some(key) {
            return Some(value);
        }
        cursor = skip(bytes, value)?;
        remaining = remaining.map(|count| count - 1);
    }
}

#[derive(Debug)]
struct Head {
    major: u8,
    /// The argument; `None` for an indefinite length.
    value: Option<u64>,
    end: usize,
}

fn head(bytes: &[u8], at: usize) -> Option<Head> {
    let first = *bytes.get(at)?;
    let (major, info) = (first >> 5, first & 0x1f);
    let width = match info {
        0..=23 => {
            return Some(Head {
                major,
                value: Some(info.into()),
                end: at + 1,
            });
        }
        24 => 1,
        25 => 2,
        26 => 4,
        27 => 8,
        31 if matches!(major, 2..=5) => {
            return Some(Head {
                major,
                value: None,
                end: at + 1,
            });
        }
        _ => return None,
    };
    let argument = bytes.get(at + 1..at + 1 + width)?;
    let value = argument
        .iter()
        .fold(0_u64, |value, byte| value << 8 | u64::from(*byte));
    Some(Head {
        major,
        value: Some(value),
        end: at + 1 + width,
    })
}

/// Where the item at `at` ends.
fn skip(bytes: &[u8], at: usize) -> Option<usize> {
    let item = head(bytes, at)?;
    let items = |count: u64, mut cursor: usize| {
        for _ in 0..count {
            cursor = skip(bytes, cursor)?;
        }
        Some(cursor)
    };
    let indefinite = |per_entry: usize| {
        let mut cursor = item.end;
        while *bytes.get(cursor)? != 0xff {
            for _ in 0..per_entry {
                cursor = skip(bytes, cursor)?;
            }
        }
        Some(cursor + 1)
    };
    match (item.major, item.value) {
        (0 | 1 | 7, _) => Some(item.end),
        (2 | 3, Some(length)) => {
            let end = item.end.checked_add(usize::try_from(length).ok()?)?;
            (end <= bytes.len()).then_some(end)
        }
        (2 | 3, None) => indefinite(1),
        (4, Some(count)) => items(count, item.end),
        (5, Some(count)) => items(count.checked_mul(2)?, item.end),
        (4, None) => indefinite(1),
        (5, None) => indefinite(2),
        (6, _) => skip(bytes, item.end),
        _ => None,
    }
}

/// The definite text at `at`.
fn text(bytes: &[u8], at: usize) -> Option<&str> {
    let item = head(bytes, at)?;
    if item.major != 3 {
        return None;
    }
    std::str::from_utf8(bytes.get(item.end..skip(bytes, at)?)?).ok()
}

fn encode_head(major: u8, value: u64) -> Vec<u8> {
    let major = major << 5;
    match value {
        0..=23 => vec![major | value as u8],
        24..=0xff => vec![major | 24, value as u8],
        0x100..=0xffff => [vec![major | 25], (value as u16).to_be_bytes().to_vec()].concat(),
        0x1_0000..=0xffff_ffff => {
            [vec![major | 26], (value as u32).to_be_bytes().to_vec()].concat()
        }
        _ => [vec![major | 27], value.to_be_bytes().to_vec()].concat(),
    }
}

fn encode_text(text: &str) -> Vec<u8> {
    let mut bytes = encode_head(3, text.len() as u64);
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state as OpenFunscripter 3.2 writes it: other states around the
    /// API's, with floats and booleans.
    fn written(active: bool, port: &str) -> Vec<u8> {
        let mut overlay = encode_head(5, 2);
        overlay.extend(encode_text("MaxSpeedPerSecond"));
        overlay.extend([0xfa, 0x43, 0xc8, 0, 0]);
        overlay.extend(encode_text("SplineMode"));
        overlay.push(0xf5);
        let overlay = entry_map(&[
            ("State", &overlay),
            ("TypeName", &encode_text("BaseOverlayState")),
        ]);
        let mut fields = encode_head(5, 2);
        fields.extend(encode_text("port"));
        fields.extend(encode_text(port));
        fields.extend(encode_text("serverActive"));
        fields.push(if active { 0xf5 } else { 0xf4 });
        let api = entry_map(&[("State", &fields), ("TypeName", &encode_text(TYPE_NAME))]);
        entry_map(&[
            ("BaseOverlay", &overlay),
            (ENTRY, &api),
            ("Simulator", &[0xa0]),
        ])
    }

    #[test]
    fn turns_the_api_on_and_keeps_everything_else() -> Result<(), &'static str> {
        let state = written(false, "8080");
        assert_eq!(
            read_api(&state),
            Some(Api {
                active: false,
                port: Some(8080)
            })
        );
        let patched = with_api(&state, 18080).ok_or("patch")?;
        assert_eq!(
            read_api(&patched),
            Some(Api {
                active: true,
                port: Some(18080)
            })
        );
        assert_eq!(patched, written(true, "18080"));
        Ok(())
    }

    #[test]
    fn adds_the_api_to_a_state_without_it() -> Result<(), &'static str> {
        let empty = with_api(&[], 8093).ok_or("fresh")?;
        assert_eq!(
            read_api(&empty),
            Some(Api {
                active: true,
                port: Some(8093)
            })
        );
        let other = entry_map(&[("Simulator", &[0xa0])]);
        let added = with_api(&other, 8093).ok_or("added")?;
        assert_eq!(read_api(&added).map(|api| api.active), Some(true));
        assert_eq!(value_of(&added, 0, "Simulator"), Some(11));
        // An indefinite map keeps its break byte last.
        let indefinite = [&[0xbf][..], &encode_text("Simulator"), &[0xa0, 0xff]].concat();
        let added = with_api(&indefinite, 8093).ok_or("indefinite")?;
        assert_eq!(added.last(), Some(&0xff));
        assert_eq!(read_api(&added).and_then(|api| api.port), Some(8093));
        Ok(())
    }

    #[test]
    fn a_file_it_does_not_understand_is_left_alone() -> std::io::Result<()> {
        assert_eq!(with_api(b"not cbor", 8080), None);
        assert_eq!(with_api(&[0x82, 0x01, 0x02], 8080), None);
        assert_eq!(read_api(&[0xa1, 0x61]), None);
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("OFS/OFS3_data/state.ofs");
        assert!(enable(&path, 8090)?);
        assert!(!enable(&path, 8090)?);
        assert_eq!(
            read_api(&fs::read(&path)?).and_then(|api| api.port),
            Some(8090)
        );
        let broken = folder.path().join("broken.ofs");
        fs::write(&broken, b"\xff\xff")?;
        assert!(enable(&broken, 8090).is_err());
        assert_eq!(fs::read(&broken)?, b"\xff\xff");
        Ok(())
    }

    #[test]
    fn the_state_lives_in_the_data_folder() {
        assert_eq!(
            native_path(None, Some(OsStr::new("/home/me"))),
            Some(PathBuf::from(
                "/home/me/.local/share/OFS/OFS3_data/state.ofs"
            ))
        );
        assert_eq!(
            native_path(Some(OsStr::new("/data")), Some(OsStr::new("/home/me"))),
            Some(PathBuf::from("/data/OFS/OFS3_data/state.ofs"))
        );
        assert_eq!(native_path(Some(OsStr::new("relative")), None), None);
    }
}
