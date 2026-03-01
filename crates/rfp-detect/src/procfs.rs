//! What the detector reads about the user's processes in `/proc`.

use std::{
    collections::{HashMap, HashSet},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// The processes below `proc` that belong to the user who owns
/// `proc/self`, without the detector itself, by PID and folder.
pub fn own_processes(proc: &Path) -> Vec<(u32, PathBuf)> {
    let uid = fs::metadata(proc.join("self")).ok().map(|meta| meta.uid());
    let own_pid = std::process::id();
    let Ok(entries) = fs::read_dir(proc) else {
        return Vec::new();
    };
    let mut found: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let directory = entry.path();
            let owned =
                fs::metadata(&directory).is_ok_and(|meta| uid.is_none_or(|uid| meta.uid() == uid));
            (pid != own_pid && owned).then_some((pid, directory))
        })
        .collect();
    found.sort();
    found
}

/// The command name, which the kernel cuts to 15 bytes.
pub fn command_name(process: &Path) -> String {
    fs::read_to_string(process.join("comm"))
        .map(|name| name.trim_end().to_owned())
        .unwrap_or_default()
}

/// The program as named first on the command line.
pub fn first_argument(process: &Path) -> Option<String> {
    let command = fs::read(process.join("cmdline")).ok()?;
    let first = command.split(|byte| *byte == 0).next()?;
    Some(String::from_utf8_lossy(first).trim_matches('"').to_owned())
}

/// The last part of a Unix or Windows path.
pub fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The inodes of the sockets the process holds open.
pub fn socket_inodes(process: &Path) -> HashSet<u64> {
    let Ok(entries) = fs::read_dir(process.join("fd")) else {
        return HashSet::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let target = fs::read_link(entry.path()).ok()?;
            target
                .to_str()?
                .strip_prefix("socket:[")?
                .strip_suffix(']')?
                .parse()
                .ok()
        })
        .collect()
}

pub fn environment(process: &Path) -> HashMap<String, String> {
    fs::read(process.join("environ"))
        .unwrap_or_default()
        .split(|byte| *byte == 0)
        .filter_map(|pair| {
            let pair = String::from_utf8_lossy(pair);
            let (key, value) = pair.split_once('=')?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}
