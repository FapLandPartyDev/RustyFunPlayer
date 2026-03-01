//! Application icons for the game selector. Windows programs keep theirs in
//! the executable's resources; engines and Steam also leave image files.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const MAX_ICON_BYTES: u32 = 4 * 1024 * 1024;
const MAX_DIRECTORY_ENTRIES: u16 = 4096;

/// Image files engines ship beside the game, relative to its folder.
const ENGINE_ICONS: [&str; 4] = [
    "icon.png",
    "icon/icon.png",
    "www/icon/icon.png",
    "game/gui/window_icon.png",
];

/// An icon image file in the game folder, without opening any executable.
pub fn engine_icon(root: &Path) -> Option<PathBuf> {
    let unity = std::fs::read_dir(root).ok()?.flatten().find_map(|entry| {
        let name = entry.file_name();
        let path = entry.path();
        (name.to_string_lossy().ends_with("_Data") && path.is_dir())
            .then(|| path.join("Resources/UnityPlayer.png"))
            .filter(|icon| icon.is_file())
    });
    unity.or_else(|| {
        ENGINE_ICONS
            .iter()
            .map(|relative| root.join(relative))
            .find(|path| path.is_file())
    })
}

/// The application icon of a Windows executable as a PNG or a single-image
/// ICO file. `None` when the program has no icon resource.
pub fn executable_icon(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut file = File::open(path)?;
    let Some(image) = Pe::read(&mut file)? else {
        return Ok(None);
    };
    image.icon(&mut file)
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "malformed executable resources")
}

fn read_at(file: &mut (impl Read + Seek), offset: u64, length: usize) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(offset))?;
    let mut buffer = vec![0; length];
    file.read_exact(&mut buffer)?;
    Ok(buffer)
}

fn u16_at(bytes: &[u8], offset: usize) -> io::Result<u16> {
    bytes
        .get(offset..offset + 2)
        .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
        .ok_or_else(invalid)
}

fn u32_at(bytes: &[u8], offset: usize) -> io::Result<u32> {
    bytes
        .get(offset..offset + 4)
        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        .ok_or_else(invalid)
}

struct Section {
    address: u32,
    size: u32,
    raw: u32,
}

struct Pe {
    sections: Vec<Section>,
    resources: u32,
}

impl Pe {
    fn read(file: &mut (impl Read + Seek)) -> io::Result<Option<Self>> {
        let dos = read_at(file, 0, 64)?;
        if &dos[..2] != b"MZ" {
            return Ok(None);
        }
        let header = u64::from(u32_at(&dos, 0x3c)?);
        let coff = read_at(file, header, 24)?;
        if &coff[..4] != b"PE\0\0" {
            return Ok(None);
        }
        let section_count = u16_at(&coff, 6)?;
        let optional_size = u16_at(&coff, 20)?;
        let optional = read_at(file, header + 24, optional_size.into())?;
        let directories = match u16_at(&optional, 0)? {
            0x10b => 96,
            0x20b => 112,
            _ => return Ok(None),
        };
        if u32_at(&optional, directories - 4)? <= 2 {
            return Ok(None);
        }
        let resources = u32_at(&optional, directories + 16)?;
        if resources == 0 {
            return Ok(None);
        }
        let table = read_at(
            file,
            header + 24 + u64::from(optional_size),
            usize::from(section_count.min(96)) * 40,
        )?;
        let sections = table
            .as_chunks::<40>()
            .0
            .iter()
            .map(|section| {
                Ok(Section {
                    size: u32_at(section, 8)?.max(u32_at(section, 16)?),
                    address: u32_at(section, 12)?,
                    raw: u32_at(section, 20)?,
                })
            })
            .collect::<io::Result<_>>()?;
        Ok(Some(Self {
            sections,
            resources,
        }))
    }

    fn offset(&self, address: u32) -> io::Result<u64> {
        self.sections
            .iter()
            .find(|section| address >= section.address && address - section.address < section.size)
            .map(|section| u64::from(section.raw) + u64::from(address - section.address))
            .ok_or_else(invalid)
    }

    /// `(id, offset)` pairs of one resource directory, relative to the
    /// resource section. The high bit of an offset marks a subdirectory.
    fn entries(
        &self,
        file: &mut (impl Read + Seek),
        directory: u32,
    ) -> io::Result<Vec<(u32, u32)>> {
        let base = self.offset(self.resources)?;
        let header = read_at(file, base + u64::from(directory), 16)?;
        let count = u16_at(&header, 12)?.saturating_add(u16_at(&header, 14)?);
        let count = count.min(MAX_DIRECTORY_ENTRIES);
        let entries = read_at(
            file,
            base + u64::from(directory) + 16,
            usize::from(count) * 8,
        )?;
        entries
            .as_chunks::<8>()
            .0
            .iter()
            .map(|entry| Ok((u32_at(entry, 0)?, u32_at(entry, 4)?)))
            .collect()
    }

    /// The first language's data of the first or requested resource.
    fn resource(
        &self,
        file: &mut (impl Read + Seek),
        kind: u32,
        id: Option<u32>,
    ) -> io::Result<Option<Vec<u8>>> {
        let Some(&(_, kinds)) = self
            .entries(file, 0)?
            .iter()
            .find(|(entry, offset)| *entry == kind && offset & 0x8000_0000 != 0)
        else {
            return Ok(None);
        };
        let names = self.entries(file, kinds & 0x7fff_ffff)?;
        let name = match id {
            Some(id) => names.iter().find(|(entry, _)| *entry == id),
            None => names.first(),
        };
        let Some(&(_, mut offset)) = name else {
            return Ok(None);
        };
        // Descend through the language level to the data entry.
        for _ in 0..2 {
            if offset & 0x8000_0000 == 0 {
                break;
            }
            let Some(&(_, next)) = self.entries(file, offset & 0x7fff_ffff)?.first() else {
                return Ok(None);
            };
            offset = next;
        }
        if offset & 0x8000_0000 != 0 {
            return Ok(None);
        }
        let base = self.offset(self.resources)?;
        let entry = read_at(file, base + u64::from(offset), 8)?;
        let size = u32_at(&entry, 4)?;
        if size > MAX_ICON_BYTES {
            return Err(invalid());
        }
        let data = self.offset(u32_at(&entry, 0)?)?;
        read_at(file, data, size as usize).map(Some)
    }

    fn icon(&self, file: &mut (impl Read + Seek)) -> io::Result<Option<Vec<u8>>> {
        let Some(group) = self.resource(file, RT_GROUP_ICON, None)? else {
            return Ok(None);
        };
        let count = usize::from(u16_at(&group, 4)?);
        // Prefer the largest image, then the deepest colour.
        let best = (0..count)
            .filter_map(|index| group.get(6 + index * 14..6 + (index + 1) * 14))
            .max_by_key(|entry| {
                let width = if entry[0] == 0 {
                    256
                } else {
                    u32::from(entry[0])
                };
                (width, u16::from_le_bytes([entry[6], entry[7]]))
            });
        let Some(entry) = best else {
            return Ok(None);
        };
        let id = u32::from(u16_at(entry, 12)?);
        let Some(image) = self.resource(file, RT_ICON, Some(id))? else {
            return Ok(None);
        };
        if image.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Ok(Some(image));
        }
        let mut icon = Vec::with_capacity(22 + image.len());
        icon.extend([0, 0, 1, 0, 1, 0]);
        icon.extend(&entry[..8]);
        icon.extend((image.len() as u32).to_le_bytes());
        icon.extend(22_u32.to_le_bytes());
        icon.extend(image);
        Ok(Some(icon))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A minimal PE32+ image with one group icon whose 16-pixel image is
    /// `image`.
    pub(in crate::sources::edi) fn executable_with_icon(image: &[u8]) -> Vec<u8> {
        let mut file = vec![0; 0x400];
        file[..2].copy_from_slice(b"MZ");
        file[0x3c..0x40].copy_from_slice(&0x40_u32.to_le_bytes());
        file[0x40..0x44].copy_from_slice(b"PE\0\0");
        // COFF: one section, 240-byte optional header.
        file[0x46..0x48].copy_from_slice(&1_u16.to_le_bytes());
        file[0x54..0x56].copy_from_slice(&240_u16.to_le_bytes());
        let optional = 0x58;
        file[optional..optional + 2].copy_from_slice(&0x20b_u16.to_le_bytes());
        file[optional + 108..optional + 112].copy_from_slice(&16_u32.to_le_bytes());
        file[optional + 128..optional + 132].copy_from_slice(&0x1000_u32.to_le_bytes());
        let section = optional + 240;
        file[section..section + 5].copy_from_slice(b".rsrc");
        file[section + 8..section + 12].copy_from_slice(&0x1000_u32.to_le_bytes());
        file[section + 12..section + 16].copy_from_slice(&0x1000_u32.to_le_bytes());
        file[section + 16..section + 20].copy_from_slice(&0x1000_u32.to_le_bytes());
        file[section + 20..section + 24].copy_from_slice(&0x200_u32.to_le_bytes());

        let mut resources = vec![0_u8; 0x200];
        let mut directory = |at: usize, entries: &[(u32, u32)]| {
            resources[at + 14..at + 16].copy_from_slice(&(entries.len() as u16).to_le_bytes());
            for (index, (id, offset)) in entries.iter().enumerate() {
                let entry = at + 16 + index * 8;
                resources[entry..entry + 4].copy_from_slice(&id.to_le_bytes());
                resources[entry + 4..entry + 8].copy_from_slice(&offset.to_le_bytes());
            }
        };
        let sub = 0x8000_0000;
        directory(0x00, &[(RT_ICON, sub | 0x20), (RT_GROUP_ICON, sub | 0x38)]);
        directory(0x20, &[(7, 0x50)]);
        directory(0x38, &[(1, 0x60)]);
        let group = [
            0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0, 7, 0,
        ];
        let mut data = |at: usize, rva: u32, size: usize| {
            resources[at..at + 4].copy_from_slice(&rva.to_le_bytes());
            resources[at + 4..at + 8].copy_from_slice(&(size as u32).to_le_bytes());
        };
        data(0x50, 0x1100, image.len());
        data(0x60, 0x1080, group.len());
        resources[0x80..0x80 + group.len()].copy_from_slice(&group);
        resources.resize(0x100 + image.len(), 0);
        resources[0x100..].copy_from_slice(image);
        file.truncate(0x200);
        file.extend(resources);
        file
    }

    #[test]
    fn executable_icons_become_single_image_icons() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("Game.exe");
        std::fs::write(&path, executable_with_icon(b"DIBDATA"))?;
        let icon = executable_icon(&path)?.ok_or("missing icon")?;
        assert_eq!(&icon[..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!(icon[6], 16);
        assert_eq!(&icon[22..], b"DIBDATA");

        let png = b"\x89PNG\r\n\x1a\nrest";
        std::fs::write(&path, executable_with_icon(png))?;
        assert_eq!(executable_icon(&path)?.as_deref(), Some(&png[..]));

        std::fs::write(&path, b"#!/bin/sh\n")?;
        assert!(executable_icon(&path).is_err() || executable_icon(&path)?.is_none());
        Ok(())
    }

    #[test]
    fn unity_games_expose_their_window_icon() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let resources = folder.path().join("Game_Data/Resources");
        std::fs::create_dir_all(&resources)?;
        std::fs::write(resources.join("UnityPlayer.png"), b"png")?;
        assert_eq!(
            engine_icon(folder.path()),
            Some(resources.join("UnityPlayer.png"))
        );
        Ok(())
    }
}
