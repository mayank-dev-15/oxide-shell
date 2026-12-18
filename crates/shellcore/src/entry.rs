//! Directory entries and ordering used by both the explorer and the desktop.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub len: u64,
    pub modified: Option<SystemTime>,
}

impl FileEntry {
    pub fn from_path(path: &Path) -> Option<Self> {
        let md = fs::metadata(path).ok()?;
        Some(Self {
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
            path: path.to_path_buf(),
            is_dir: md.is_dir(),
            len: md.len(),
            modified: md.modified().ok(),
        })
    }

    pub fn extension(&self) -> String {
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    }
}

/// Read a directory into entries. Unreadable entries are skipped; the
/// directory itself must be readable.
pub fn list_dir(dir: &Path) -> std::io::Result<Vec<FileEntry>> {
    let mut out = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = match item {
            Ok(i) => i,
            Err(_) => continue,
        };
        if let Some(entry) = FileEntry::from_path(&item.path()) {
            out.push(entry);
        }
    }
    sort_entries(&mut out, SortOrder::default());
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortOrder {
    pub key: SortKey,
    pub descending: bool,
}

impl Default for SortOrder {
    fn default() -> Self {
        Self {
            key: SortKey::Name,
            descending: false,
        }
    }
}

impl SortOrder {
    /// Flip direction when the same column is clicked again.
    pub fn toggle(&mut self, key: SortKey) {
        if self.key == key {
            self.descending = !self.descending;
        } else {
            self.key = key;
            self.descending = false;
        }
    }
}

/// Directories always sort before files; the key orders within each group.
pub fn sort_entries(entries: &mut [FileEntry], order: SortOrder) {
    entries.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            let base = match order.key {
                SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortKey::Size => a.len.cmp(&b.len),
                SortKey::Modified => a.modified.cmp(&b.modified),
            };
            let base = base.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            if order.descending {
                base.reverse()
            } else {
                base
            }
        })
    });
}

pub fn human_size(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if n < 1024 {
        return format!("{} B", n);
    }
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{:.1} {}", value, UNITS[unit])
}

/// Local-ish timestamp from system time, without a chrono dependency.
pub fn format_modified(t: Option<SystemTime>) -> String {
    let Some(t) = t else {
        return "-".to_string();
    };
    let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) else {
        return "pre-epoch".to_string();
    };
    let secs = d.as_secs() as i64;
    let days = secs.div_euclid(86400);
    let sod = secs.rem_euclid(86400);
    let (y, m, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        y,
        m,
        day,
        sod / 3600,
        (sod % 3600) / 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_dir: bool, len: u64) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            path: PathBuf::from(name),
            is_dir,
            len,
            modified: None,
        }
    }

    #[test]
    fn directories_come_first_then_case_insensitive_name() {
        let mut items = vec![
            entry("zeta.txt", false, 3),
            entry("Alpha", true, 0),
            entry("beta.txt", false, 1),
            entry("gamma", true, 0),
        ];
        sort_entries(&mut items, SortOrder::default());
        let names: Vec<_> = items.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "gamma", "beta.txt", "zeta.txt"]);
    }

    #[test]
    fn size_sort_descending_keeps_dirs_first() {
        let mut items = vec![
            entry("small", false, 1),
            entry("big", false, 100),
            entry("folder", true, 0),
        ];
        sort_entries(
            &mut items,
            SortOrder {
                key: SortKey::Size,
                descending: true,
            },
        );
        let names: Vec<_> = items.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["folder", "big", "small"]);
    }

    #[test]
    fn toggling_same_key_flips_direction() {
        let mut order = SortOrder::default();
        order.toggle(SortKey::Name);
        assert!(order.descending);
        order.toggle(SortKey::Name);
        assert!(!order.descending);
        order.toggle(SortKey::Size);
        assert_eq!(order.key, SortKey::Size);
        assert!(!order.descending);
    }

    #[test]
    fn listing_round_trips_through_the_filesystem() {
        let dir = std::env::temp_dir().join(format!("shellcore-entry-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("file.txt"), b"hello").unwrap();
        let entries = list_dir(&dir).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_dir, "directories sort first");
        assert_eq!(entries[0].name, "sub");
        assert_eq!(entries[1].len, 5);
        assert_eq!(entries[1].extension(), "txt");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn human_size_scales_units() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2.0 KB");
        assert_eq!(human_size(3 * 1024 * 1024), "3.0 MB");
    }

    #[test]
    fn modified_time_formats_known_epoch() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        assert_eq!(format_modified(Some(t)), "2023-11-14 22:13");
        assert_eq!(format_modified(None), "-");
    }
}
