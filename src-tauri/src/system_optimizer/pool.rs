//! Kernel pool tags. Process objects still held after exit show up as the `Proc` tag.

use super::{LockstepTag, PoolTagRow};

const SYSTEM_POOL_TAG_INFORMATION: i32 = 22;
const STATUS_INFO_LENGTH_MISMATCH: i32 = -1073741820;
const WINDOWS_TAGS: &[&str] = &["Thre", "Toke", "MiP2", "PsIn", "EtwS", "SeTl", "SeAt", "Even"];

#[cfg(windows)]
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(
        system_information_class: i32,
        system_information: *mut u8,
        system_information_length: u32,
        return_length: *mut u32,
    ) -> i32;
}

#[derive(Clone, Debug)]
pub struct PoolTags {
    pub rows: Vec<PoolTagRow>,
}

impl PoolTags {
    pub fn count(&self, tag: &str) -> i64 {
        self.rows
            .iter()
            .find(|row| row.tag == tag)
            .map(|row| row.paged_count.saturating_add(row.nonpaged_count))
            .unwrap_or(0)
    }

    pub fn largest(&self, limit: usize) -> Vec<PoolTagRow> {
        let mut rows = self.rows.clone();
        rows.sort_by(|left, right| right.total_bytes.cmp(&left.total_bytes));
        rows.truncate(limit);
        rows
    }

    pub fn lockstep(&self, proc_objects: i64, driver_paths: &[String]) -> Vec<LockstepTag> {
        if proc_objects < 20_000 {
            return Vec::new();
        }
        let mut found = Vec::new();
        for row in &self.rows {
            if row.tag == "Proc" {
                continue;
            }
            for (pool, count, bytes) in [
                ("NonPaged", row.nonpaged_count, row.nonpaged_bytes),
                ("Paged", row.paged_count, row.paged_bytes),
            ] {
                if count <= 0 {
                    continue;
                }
                let ratio = count as f64 / proc_objects as f64;
                if (0.9..=1.1).contains(&ratio) {
                    let mut found_in = if WINDOWS_TAGS.contains(&row.tag.as_str()) {
                        "Windows".to_string()
                    } else {
                        "?".to_string()
                    };
                    found.push(LockstepTag {
                        tag: row.tag.clone(),
                        pool: pool.into(),
                        count,
                        bytes,
                        ratio: (ratio * 1000.0).round() / 1000.0,
                        found_in: {
                            if found_in == "?" && !row.tag.contains('.') {
                                found_in = find_tag_in_drivers(&row.tag, driver_paths);
                            }
                            found_in
                        },
                    });
                }
            }
        }
        found.sort_by(|left, right| {
            let left_delta = (1.0 - left.ratio).abs();
            let right_delta = (1.0 - right.ratio).abs();
            left_delta
                .partial_cmp(&right_delta)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        found
    }
}

#[cfg(windows)]
pub fn read() -> Result<PoolTags, String> {
    let bytes = query_pool_bytes()?;
    parse_pool_bytes(&bytes)
}

#[cfg(not(windows))]
pub fn read() -> Result<PoolTags, String> {
    Err("Pool tags are only available on Windows.".into())
}

#[cfg(windows)]
fn query_pool_bytes() -> Result<Vec<u8>, String> {
    let mut size = 1024 * 1024usize;
    for _ in 0..10 {
        let mut buffer = vec![0u8; size];
        let mut needed = 0u32;
        let status = unsafe {
            NtQuerySystemInformation(
                SYSTEM_POOL_TAG_INFORMATION,
                buffer.as_mut_ptr(),
                size as u32,
                &mut needed,
            )
        };
        if status == 0 {
            let count = i32::from_le_bytes(buffer[0..4].try_into().unwrap_or([0; 4])) as usize;
            let len = 8 + 40 * count;
            if len > size {
                return Err("Unexpected pool tag buffer size.".into());
            }
            buffer.truncate(len);
            return Ok(buffer);
        }
        if status != STATUS_INFO_LENGTH_MISMATCH {
            return Err(format!(
                "Couldn't read kernel pool tags (NTSTATUS 0x{status:08X}). Restart as administrator and try again."
            ));
        }
        size = (size * 2).max(needed as usize + 64 * 1024);
    }
    Err("Couldn't read kernel pool tags.".into())
}

fn parse_pool_bytes(bytes: &[u8]) -> Result<PoolTags, String> {
    if bytes.len() < 8 {
        return Err("Pool tag data was too short.".into());
    }
    let count = i32::from_le_bytes(bytes[0..4].try_into().unwrap_or([0; 4])) as usize;
    let mut rows = Vec::with_capacity(count);
    for index in 0..count {
        let offset = 8 + 40 * index;
        if offset + 40 > bytes.len() {
            break;
        }
        let tag = tag_text(&bytes[offset..offset + 4]);
        let paged_allocs = u32_at(bytes, offset + 4);
        let paged_frees = u32_at(bytes, offset + 8);
        let paged_used = u64_at(bytes, offset + 16);
        let nonpaged_allocs = u32_at(bytes, offset + 24);
        let nonpaged_frees = u32_at(bytes, offset + 28);
        let nonpaged_used = u64_at(bytes, offset + 32);
        let paged_count = outstanding(paged_allocs, paged_frees);
        let nonpaged_count = outstanding(nonpaged_allocs, nonpaged_frees);
        rows.push(PoolTagRow {
            tag,
            nonpaged_bytes: nonpaged_used,
            nonpaged_count,
            paged_bytes: paged_used,
            paged_count,
            total_bytes: paged_used.saturating_add(nonpaged_used),
        });
    }
    if !rows.iter().any(|row| row.tag == "Proc") {
        return Err("Pool tag 'Proc' was not found.".into());
    }
    Ok(PoolTags { rows })
}

fn tag_text(bytes: &[u8]) -> String {
    let mut chars = [b'.'; 4];
    for (index, byte) in bytes.iter().take(4).enumerate() {
        let value = if index == 3 { byte & 0x7F } else { *byte };
        chars[index] = if (0x20..=0x7E).contains(&value) {
            value
        } else {
            b'.'
        };
    }
    String::from_utf8_lossy(&chars).into_owned()
}

fn outstanding(allocs: u32, frees: u32) -> i64 {
    let mut count = allocs as i64 - frees as i64;
    if count < 0 {
        count += 4_294_967_296;
    }
    count
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap_or([0; 4]))
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap_or([0; 8]))
}

fn find_tag_in_drivers(tag: &str, paths: &[String]) -> String {
    let needle = tag.as_bytes();
    if needle.len() != 4 {
        return "(not in 3rd-party drivers)".into();
    }
    let mut hits = Vec::new();
    for path in paths {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if bytes.windows(4).any(|window| window == needle) {
            if let Some(name) = std::path::Path::new(path).file_name() {
                hits.push(name.to_string_lossy().into_owned());
            }
        }
    }
    if hits.is_empty() {
        "(not in 3rd-party drivers)".into()
    } else {
        hits.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outstanding_wraps_32_bit_counters() {
        assert_eq!(outstanding(5, 2), 3);
        assert_eq!(outstanding(1, 2), 4_294_967_295);
    }

    #[test]
    fn tag_masks_protected_bit() {
        assert_eq!(tag_text(&[b'P', b'r', b'o', 0xE3]), "Proc");
    }
}
