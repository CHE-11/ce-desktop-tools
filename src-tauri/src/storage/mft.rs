//! Reads an NTFS drive's Master File Table straight from the volume. One
//! sequential read lists every file on the drive, including folders a normal
//! walk cannot open. Opening the volume needs administrator rights.

use super::Progress;
use super::tree::{Entry, NONE, TreeBuilder};

const ROOT_RECORD: usize = 5;
const ATTR_STANDARD_INFORMATION: u32 = 0x10;
const ATTR_ATTRIBUTE_LIST: u32 = 0x20;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_END: u32 = 0xFFFF_FFFF;
const NAMESPACE_DOS: u8 = 2;
const RECORD_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;
const CHUNK: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootSector {
    pub bytes_per_sector: u64,
    pub bytes_per_cluster: u64,
    pub mft_lcn: u64,
    pub record_size: usize,
}

/// A run of clusters. `lcn` is `None` for a sparse run that has no clusters on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub lcn: Option<u64>,
    pub clusters: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub in_use: bool,
    pub is_dir: bool,
    pub base: u64,
    pub name: Option<(String, u64, u8)>,
    pub size: Option<(u64, u64)>,
    pub times: Option<(u32, u32)>,
    /// Records that hold more `$DATA` runs, from an attribute list.
    pub data_extensions: Vec<u64>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

pub fn parse_boot(sector: &[u8]) -> Result<BootSector, String> {
    if sector.get(3..11) != Some(b"NTFS    ".as_slice()) {
        return Err("the drive is not NTFS".into());
    }
    let bytes_per_sector = u64::from(u16_at(sector, 0x0B).unwrap_or(0));
    let raw_sectors = sector[0x0D];
    // Clusters past 64 KB store the sector count as a negative power of two.
    let sectors_per_cluster = if raw_sectors > 0x80 {
        1u64 << (256 - u32::from(raw_sectors))
    } else {
        u64::from(raw_sectors)
    };
    let bytes_per_cluster = bytes_per_sector * sectors_per_cluster;
    let mft_lcn = u64_at(sector, 0x30).unwrap_or(0);
    let raw_record = sector[0x40] as i8;
    let record_size = (if raw_record > 0 {
        raw_record as u64 * bytes_per_cluster
    } else {
        1u64 << (-(raw_record as i32)) as u32
    }) as usize;
    if bytes_per_sector == 0 || bytes_per_cluster == 0 || record_size < 256 || mft_lcn == 0 {
        return Err("the NTFS boot sector is not readable".into());
    }
    Ok(BootSector {
        bytes_per_sector,
        bytes_per_cluster,
        mft_lcn,
        record_size,
    })
}

/// Puts back the bytes NTFS swaps out at the end of each sector of a record.
pub fn apply_fixup(record: &mut [u8]) -> bool {
    let (Some(offset), Some(count)) = (u16_at(record, 4), u16_at(record, 6)) else {
        return false;
    };
    let (offset, count) = (offset as usize, count as usize);
    if count < 2 || offset + count * 2 > record.len() {
        return false;
    }
    let stride = record.len() / (count - 1);
    let check = [record[offset], record[offset + 1]];
    for index in 1..count {
        let at = index * stride - 2;
        if record[at..at + 2] != check {
            return false;
        }
        record[at] = record[offset + index * 2];
        record[at + 1] = record[offset + index * 2 + 1];
    }
    true
}

pub fn parse_runs(bytes: &[u8]) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut at = 0usize;
    let mut lcn = 0i64;
    while at < bytes.len() {
        let header = bytes[at];
        if header == 0 {
            break;
        }
        let length_size = (header & 0x0F) as usize;
        let offset_size = (header >> 4) as usize;
        at += 1;
        if length_size == 0
            || length_size > 8
            || offset_size > 8
            || at + length_size + offset_size > bytes.len()
        {
            break;
        }
        let mut clusters = 0u64;
        for index in 0..length_size {
            clusters |= u64::from(bytes[at + index]) << (index * 8);
        }
        at += length_size;
        if offset_size == 0 {
            runs.push(Run {
                lcn: None,
                clusters,
            });
            continue;
        }
        let mut delta = 0i64;
        for index in 0..offset_size {
            delta |= i64::from(bytes[at + index]) << (index * 8);
        }
        let shift = 64 - offset_size * 8;
        delta = (delta << shift) >> shift;
        at += offset_size;
        lcn += delta;
        runs.push(Run {
            lcn: u64::try_from(lcn).ok(),
            clusters,
        });
    }
    runs
}

fn filetime_unix(ticks: u64) -> u32 {
    (ticks / 10_000_000)
        .saturating_sub(11_644_473_600)
        .min(u64::from(u32::MAX)) as u32
}

/// Reads one record after its fixup is applied. `None` when it is not a file record.
pub fn parse_record(record: &[u8]) -> Option<Record> {
    if record.get(0..4) != Some(b"FILE".as_slice()) {
        return None;
    }
    let flags = u16_at(record, 0x16)?;
    let mut parsed = Record {
        in_use: flags & 1 != 0,
        is_dir: flags & 2 != 0,
        base: u64_at(record, 0x20)? & RECORD_MASK,
        ..Record::default()
    };
    let used = (u32_at(record, 0x18)? as usize).min(record.len());
    let mut at = u16_at(record, 0x14)? as usize;
    while at + 16 <= used {
        let kind = u32_at(record, at)?;
        if kind == ATTR_END {
            break;
        }
        let length = u32_at(record, at + 4)? as usize;
        if length < 16 || at + length > used {
            break;
        }
        let attribute = &record[at..at + length];
        let resident = attribute[8] == 0;
        let named = attribute[9] != 0;
        let value = || {
            let size = u32_at(attribute, 0x10)? as usize;
            let offset = u16_at(attribute, 0x14)? as usize;
            attribute.get(offset..offset + size)
        };
        match kind {
            ATTR_STANDARD_INFORMATION if resident => {
                if let Some(value) = value() {
                    let modified = u64_at(value, 0x08).map(filetime_unix).unwrap_or(0);
                    let accessed = u64_at(value, 0x18).map(filetime_unix).unwrap_or(0);
                    parsed.times = Some((modified, accessed));
                }
            }
            ATTR_FILE_NAME if resident => {
                if let Some(value) = value() {
                    let parent = u64_at(value, 0)? & RECORD_MASK;
                    let chars = *value.get(0x40)? as usize;
                    let namespace = *value.get(0x41)?;
                    let units: Vec<u16> = value
                        .get(0x42..0x42 + chars * 2)?
                        .chunks_exact(2)
                        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                        .collect();
                    let better = match &parsed.name {
                        None => true,
                        Some((_, _, current)) => {
                            *current == NAMESPACE_DOS && namespace != NAMESPACE_DOS
                        }
                    };
                    if better {
                        parsed.name = Some((String::from_utf16_lossy(&units), parent, namespace));
                    }
                }
            }
            ATTR_DATA if !named => {
                if resident {
                    let size = u32_at(attribute, 0x10)? as u64;
                    parsed.size = Some((size, 0));
                } else if u64_at(attribute, 0x10)? == 0 {
                    let mut allocated = u64_at(attribute, 0x28)?;
                    let size = u64_at(attribute, 0x30)?;
                    let attribute_flags = u16_at(attribute, 0x0C)?;
                    if attribute_flags & 0x8001 != 0 {
                        if let Some(total) = u64_at(attribute, 0x40) {
                            allocated = total;
                        }
                    }
                    parsed.size = Some((size, allocated));
                }
            }
            ATTR_ATTRIBUTE_LIST if resident => {
                if let Some(list) = value() {
                    let mut entry = 0usize;
                    while entry + 0x1A <= list.len() {
                        let entry_kind = u32_at(list, entry)?;
                        let entry_length = u16_at(list, entry + 4)? as usize;
                        if entry_length == 0 {
                            break;
                        }
                        let name_length = list[entry + 6];
                        let starting_vcn = u64_at(list, entry + 8)?;
                        let reference = u64_at(list, entry + 0x10)? & RECORD_MASK;
                        if entry_kind == ATTR_DATA && name_length == 0 && starting_vcn > 0 {
                            parsed.data_extensions.push(reference);
                        }
                        entry += entry_length;
                    }
                }
            }
            _ => {}
        }
        at += length;
    }
    Some(parsed)
}

/// The run list of the first unnamed non-resident `$DATA` in a record. The
/// size is only known from the extent that starts at VCN 0.
pub fn data_runs(record: &[u8]) -> Option<(Vec<Run>, u64)> {
    let used = (u32_at(record, 0x18)? as usize).min(record.len());
    let mut at = u16_at(record, 0x14)? as usize;
    while at + 16 <= used {
        let kind = u32_at(record, at)?;
        if kind == ATTR_END {
            break;
        }
        let length = u32_at(record, at + 4)? as usize;
        if length < 16 || at + length > used {
            break;
        }
        let attribute = &record[at..at + length];
        if kind == ATTR_DATA && attribute[8] != 0 && attribute[9] == 0 {
            let runs_at = u16_at(attribute, 0x20)? as usize;
            let size = if u64_at(attribute, 0x10)? == 0 {
                u64_at(attribute, 0x30)?
            } else {
                0
            };
            return Some((parse_runs(attribute.get(runs_at..)?), size));
        }
        at += length;
    }
    None
}

#[derive(Clone, Copy, Default)]
struct Slot {
    name_start: u32,
    name_len: u16,
    namespace: u8,
    in_use: bool,
    is_dir: bool,
    has_name: bool,
    parent: u64,
    size: u64,
    allocated: u64,
    modified: u32,
    accessed: u32,
}

struct Table {
    names: String,
    slots: Vec<Slot>,
}

impl Table {
    fn merge(&mut self, number: usize, record: Record) {
        let target = if record.base != 0 {
            record.base as usize
        } else {
            number
        };
        let Some(slot) = self.slots.get_mut(target) else {
            return;
        };
        if record.base == 0 {
            slot.in_use = record.in_use;
            slot.is_dir = record.is_dir;
        }
        if let Some((name, parent, namespace)) = record.name {
            let better =
                !slot.has_name || (slot.namespace == NAMESPACE_DOS && namespace != NAMESPACE_DOS);
            if better {
                slot.name_start = self.names.len() as u32;
                slot.name_len = name.len().min(u16::MAX as usize) as u16;
                self.names.push_str(&name[..slot.name_len as usize]);
                slot.namespace = namespace;
                slot.parent = parent;
                slot.has_name = true;
            }
        }
        if let Some((size, allocated)) = record.size {
            slot.size = size;
            slot.allocated = allocated;
        }
        if let Some((modified, accessed)) = record.times {
            slot.modified = modified;
            slot.accessed = accessed;
        }
    }

    fn name(&self, slot: &Slot) -> &str {
        let start = slot.name_start as usize;
        self.names
            .get(start..start + slot.name_len as usize)
            .unwrap_or("")
    }
}

fn build(letter: &str, table: &Table) -> TreeBuilder {
    let mut builder = TreeBuilder::with_root(letter);
    let mut node_of = vec![NONE; table.slots.len()];
    if ROOT_RECORD < node_of.len() {
        node_of[ROOT_RECORD] = 0;
    }
    let mut linked = Vec::new();
    for (number, slot) in table.slots.iter().enumerate() {
        if number == ROOT_RECORD || !slot.in_use || !slot.has_name {
            continue;
        }
        let id = builder.push(
            NONE,
            Entry {
                name: table.name(slot),
                is_dir: slot.is_dir,
                size: slot.size,
                allocated: slot.allocated,
                modified: slot.modified,
                accessed: slot.accessed,
            },
        );
        node_of[number] = id;
        linked.push((id, slot.parent as usize));
    }
    for (id, parent) in linked {
        if let Some(&parent_id) = node_of.get(parent) {
            if parent_id != NONE && parent_id != id {
                builder.set_parent(id, parent_id);
            }
        }
    }
    builder
}

#[cfg(windows)]
pub fn scan(letter: &str, progress: &Progress) -> Result<TreeBuilder, String> {
    use std::fs::OpenOptions;
    use std::io::{Read, Seek, SeekFrom};
    use std::os::windows::fs::OpenOptionsExt;

    const SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;

    let mut volume = OpenOptions::new()
        .read(true)
        .share_mode(SHARE_ALL)
        .open(format!(r"\\.\{letter}"))
        .map_err(|error| format!("couldn't open the volume: {error}"))?;

    let mut read_at = |offset: u64, length: usize, sector: u64| -> Result<Vec<u8>, String> {
        let start = offset - offset % sector;
        let end = (offset + length as u64).div_ceil(sector) * sector;
        let mut buffer = vec![0u8; (end - start) as usize];
        volume
            .seek(SeekFrom::Start(start))
            .and_then(|_| volume.read_exact(&mut buffer))
            .map_err(|error| format!("couldn't read the volume: {error}"))?;
        let skip = (offset - start) as usize;
        Ok(buffer[skip..skip + length].to_vec())
    };

    let boot = parse_boot(&read_at(0, 4096, 4096)?)?;
    let sector = boot.bytes_per_sector.max(512);
    let mut first = read_at(
        boot.mft_lcn * boot.bytes_per_cluster,
        boot.record_size,
        sector,
    )?;
    if !apply_fixup(&mut first) {
        return Err("the first MFT record is damaged".into());
    }
    let (mut runs, mft_size) = data_runs(&first).ok_or("the MFT has no data runs")?;
    if mft_size == 0 {
        return Err("the MFT reported no size".into());
    }

    // A fragmented MFT keeps the rest of its runs in extension records.
    if let Some(record) = parse_record(&first) {
        for extension in record.data_extensions {
            let offset = extension * boot.record_size as u64;
            let Some(disk) = disk_offset(&runs, boot.bytes_per_cluster, offset) else {
                continue;
            };
            let mut bytes = read_at(disk, boot.record_size, sector)?;
            if apply_fixup(&mut bytes) {
                if let Some((more, _)) = data_runs(&bytes) {
                    runs.extend(more);
                }
            }
        }
    }

    let record_count = (mft_size / boot.record_size as u64) as usize;
    let mut table = Table {
        names: String::with_capacity(record_count * 16),
        slots: vec![Slot::default(); record_count],
    };
    let mut number = 0usize;
    let mut pending: Vec<u8> = Vec::with_capacity(CHUNK as usize + boot.record_size);
    let mut read_bytes = 0u64;

    'runs: for run in &runs {
        let run_bytes = run.clusters * boot.bytes_per_cluster;
        let Some(lcn) = run.lcn else {
            number += (run_bytes / boot.record_size as u64) as usize;
            continue;
        };
        let mut done = 0u64;
        while done < run_bytes {
            if progress.cancelled() {
                return Err("Scan cancelled.".into());
            }
            if number >= record_count {
                break 'runs;
            }
            let length = (run_bytes - done).min(CHUNK);
            let chunk = read_at(lcn * boot.bytes_per_cluster + done, length as usize, sector)?;
            done += length;
            read_bytes += length;
            pending.extend_from_slice(&chunk);
            let mut files = 0u64;
            let mut bytes = 0u64;
            let mut offset = 0usize;
            while offset + boot.record_size <= pending.len() && number < record_count {
                let record = &mut pending[offset..offset + boot.record_size];
                if apply_fixup(record) {
                    if let Some(parsed) = parse_record(record) {
                        if parsed.in_use && !parsed.is_dir && parsed.base == 0 {
                            files += 1;
                            bytes += parsed.size.map_or(0, |(size, _)| size);
                        }
                        table.merge(number, parsed);
                    }
                }
                number += 1;
                offset += boot.record_size;
            }
            pending.drain(..offset);
            progress.add(files, bytes);
            if let Ok(mut current) = progress.current.try_lock() {
                let percent = (read_bytes * 100 / mft_size.max(1)).min(100);
                *current = format!("Reading the Master File Table, {percent}%");
            }
        }
    }
    if let Ok(mut current) = progress.current.lock() {
        *current = "Adding up folder sizes".into();
    }
    Ok(build(letter, &table))
}

/// Where byte `offset` of a run-mapped stream sits on the volume.
pub fn disk_offset(runs: &[Run], cluster: u64, offset: u64) -> Option<u64> {
    let mut start = 0u64;
    for run in runs {
        let length = run.clusters * cluster;
        if offset < start + length {
            return run.lcn.map(|lcn| lcn * cluster + (offset - start));
        }
        start += length;
    }
    None
}

#[cfg(not(windows))]
pub fn scan(_letter: &str, _progress: &Progress) -> Result<TreeBuilder, String> {
    Err("the fast scan only works on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boot_sector_gives_cluster_and_record_sizes() {
        let mut sector = vec![0u8; 512];
        sector[3..11].copy_from_slice(b"NTFS    ");
        sector[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
        sector[0x0D] = 8;
        sector[0x30..0x38].copy_from_slice(&786_432u64.to_le_bytes());
        sector[0x40] = (-10i8) as u8;
        let boot = parse_boot(&sector).unwrap();
        assert_eq!(boot.bytes_per_cluster, 4096);
        assert_eq!(boot.record_size, 1024);
        assert_eq!(boot.mft_lcn, 786_432);

        sector[3] = b'X';
        assert!(parse_boot(&sector).is_err());
    }

    #[test]
    fn run_lists_use_signed_offsets_from_the_previous_run() {
        // 0x18 clusters at LCN 0x5634, then 0x10 clusters 0x100 before that, then a sparse run.
        let bytes = [
            0x21, 0x18, 0x34, 0x56, 0x21, 0x10, 0x00, 0xFF, 0x01, 0x05, 0x00,
        ];
        let runs = parse_runs(&bytes);
        assert_eq!(
            runs,
            vec![
                Run {
                    lcn: Some(0x5634),
                    clusters: 0x18
                },
                Run {
                    lcn: Some(0x5534),
                    clusters: 0x10
                },
                Run {
                    lcn: None,
                    clusters: 5
                },
            ]
        );
        assert_eq!(
            disk_offset(&runs, 4096, 4096 * 0x18 + 10),
            Some(0x5534 * 4096 + 10)
        );
    }

    fn sample_record() -> Vec<u8> {
        let mut record = vec![0u8; 1024];
        record[0..4].copy_from_slice(b"FILE");
        record[4..6].copy_from_slice(&0x30u16.to_le_bytes());
        record[6..8].copy_from_slice(&3u16.to_le_bytes());
        record[0x14..0x16].copy_from_slice(&0x38u16.to_le_bytes());
        record[0x16..0x18].copy_from_slice(&1u16.to_le_bytes());
        record[0x18..0x1C].copy_from_slice(&1024u32.to_le_bytes());

        let mut at = 0x38;
        // $FILE_NAME "a.txt" in folder 5.
        let name: Vec<u8> = "a.txt".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let value_len = 0x42 + name.len();
        let length = (0x18 + value_len).next_multiple_of(8);
        record[at..at + 4].copy_from_slice(&ATTR_FILE_NAME.to_le_bytes());
        record[at + 4..at + 8].copy_from_slice(&(length as u32).to_le_bytes());
        record[at + 0x10..at + 0x14].copy_from_slice(&(value_len as u32).to_le_bytes());
        record[at + 0x14..at + 0x16].copy_from_slice(&0x18u16.to_le_bytes());
        let value = at + 0x18;
        record[value..value + 8].copy_from_slice(&5u64.to_le_bytes());
        record[value + 0x40] = 5;
        record[value + 0x41] = 1;
        record[value + 0x42..value + 0x42 + name.len()].copy_from_slice(&name);
        at += length;
        // Resident $DATA of 300 bytes.
        record[at..at + 4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        record[at + 4..at + 8].copy_from_slice(&0x18u32.to_le_bytes());
        record[at + 0x10..at + 0x14].copy_from_slice(&300u32.to_le_bytes());
        at += 0x18;
        record[at..at + 4].copy_from_slice(&ATTR_END.to_le_bytes());

        // Fixup: sequence number 0x0007 at the end of each 512-byte stride.
        record[0x30..0x32].copy_from_slice(&7u16.to_le_bytes());
        for index in 1..3 {
            let end = index * 512 - 2;
            let original = [record[end], record[end + 1]];
            record[0x30 + index * 2..0x32 + index * 2].copy_from_slice(&original);
            record[end..end + 2].copy_from_slice(&7u16.to_le_bytes());
        }
        record
    }

    #[test]
    fn a_record_gives_its_name_parent_and_size() {
        let mut record = sample_record();
        assert!(apply_fixup(&mut record));
        let parsed = parse_record(&record).unwrap();
        assert!(parsed.in_use);
        assert!(!parsed.is_dir);
        assert_eq!(parsed.name, Some(("a.txt".into(), 5, 1)));
        assert_eq!(parsed.size, Some((300, 0)));
    }

    #[test]
    fn a_torn_record_fails_the_fixup() {
        let mut record = sample_record();
        record[510] = 0xAA;
        assert!(!apply_fixup(&mut record));
    }

    #[test]
    fn the_table_links_files_to_their_folders() {
        let mut table = Table {
            names: String::new(),
            slots: vec![Slot::default(); 8],
        };
        table.merge(
            5,
            Record {
                in_use: true,
                is_dir: true,
                name: Some((".".into(), 5, 3)),
                ..Record::default()
            },
        );
        table.merge(
            6,
            Record {
                in_use: true,
                is_dir: true,
                name: Some(("Users".into(), 5, 3)),
                ..Record::default()
            },
        );
        table.merge(
            7,
            Record {
                in_use: true,
                name: Some(("big.iso".into(), 6, 1)),
                size: Some((5000, 8192)),
                ..Record::default()
            },
        );
        let index = build("C:", &table).finish(
            "C:",
            super::super::ScanMethod::Mft,
            &super::super::exclude::Exclude::none(),
        );
        assert_eq!(index.size_of(r"C:\Users"), Some(5000));
        assert_eq!(index.size_of(r"C:\Users\big.iso"), Some(5000));
    }
}
