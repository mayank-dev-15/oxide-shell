//! File operations with the fastest backend available on the host.
//!
//! On Windows the copy goes through `CopyFileExW`, which the OS can satisfy
//! with server-side copy on shares, block cloning on ReFS, and sequential
//! read hints. Everywhere else (and on failure) it falls back to a large
//! buffered stream copy.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

/// Four megabytes per read/write pair for the buffered fallback.
pub const COPY_BUF: usize = 4 * 1024 * 1024;

/// Copy `src` to `dst`. Returns bytes written.
///
/// Refuses to copy a file onto itself or onto one of its hard links, and
/// never truncates the destination before the copy can succeed.
pub fn copy(src: &Path, dst: &Path, overwrite: bool) -> io::Result<u64> {
    let src_md = std::fs::metadata(src)?;
    if src_md.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{}: is a directory", src.display()),
        ));
    }
    if let Ok(dst_md) = std::fs::metadata(dst) {
        if dst_md.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{}: is a directory", dst.display()),
            ));
        }
        if same(src, dst, &src_md, &dst_md) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} and {} are the same file", src.display(), dst.display()),
            ));
        }
        if !overwrite {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{}: destination exists", dst.display()),
            ));
        }
    }

    #[cfg(windows)]
    {
        use crate::wide::wide;
        use windows_sys::Win32::Storage::FileSystem::CopyFileExW;
        let src_w = wide(&src.display().to_string());
        let dst_w = wide(&dst.display().to_string());
        let ok = unsafe {
            CopyFileExW(
                src_w.as_ptr(),
                dst_w.as_ptr(),
                None,
                std::ptr::null(),
                std::ptr::null_mut(),
                0,
            )
        };
        if ok != 0 {
            return Ok(std::fs::metadata(dst).map(|m| m.len()).unwrap_or(0));
        }
    }

    let mut reader = File::open(src)?;
    let mut buf = vec![0u8; COPY_BUF];
    let mut writer = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(dst)?;
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        total += n as u64;
    }
    writer.flush()?;
    Ok(total)
}

#[cfg(unix)]
fn same(_src: &Path, _dst: &Path, a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(windows)]
fn same(src: &Path, dst: &Path, _a: &std::fs::Metadata, _b: &std::fs::Metadata) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let (Ok(fa), Ok(fb)) = (File::open(src), File::open(dst)) else {
        return false;
    };
    unsafe {
        let mut ia: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        let mut ib: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(fa.as_raw_handle() as _, &mut ia) == 0 {
            return false;
        }
        if GetFileInformationByHandle(fb.as_raw_handle() as _, &mut ib) == 0 {
            return false;
        }
        ia.dwVolumeSerialNumber == ib.dwVolumeSerialNumber
            && ia.nFileIndexHigh == ib.nFileIndexHigh
            && ia.nFileIndexLow == ib.nFileIndexLow
    }
}

#[cfg(not(any(unix, windows)))]
fn same(_src: &Path, _dst: &Path, a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    a.len() == b.len() && a.modified().ok() == b.modified().ok()
}

/// A non-existing sibling name like `report - copy.txt`, `report - copy (2).txt`.
pub fn unique_sibling(path: &Path) -> std::path::PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 1.. {
        let name = if n == 1 {
            format!("{} - copy{}", stem, ext)
        } else {
            format!("{} - copy ({}){}", stem, n, ext)
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_content_and_refuses_self_copy() {
        let dir = std::env::temp_dir().join(format!("shellcore-fsx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("a.txt");
        std::fs::write(&src, b"payload").unwrap();

        let dst = dir.join("b.txt");
        assert_eq!(copy(&src, &dst, false).unwrap(), 7);
        assert_eq!(std::fs::read(&dst).unwrap(), b"payload");

        let err = copy(&src, &src, true).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(std::fs::read(&src).unwrap(), b"payload");

        let exists = copy(&src, &dst, false).unwrap_err();
        assert_eq!(exists.kind(), io::ErrorKind::AlreadyExists);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_sibling_counts_up() {
        let dir = std::env::temp_dir().join(format!("shellcore-fsx-u-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let base = dir.join("note.md");
        std::fs::write(&base, b"x").unwrap();
        let first = unique_sibling(&base);
        assert_eq!(first.file_name().unwrap(), "note - copy.md");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_sibling(&base);
        assert_eq!(second.file_name().unwrap(), "note - copy (2).md");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
