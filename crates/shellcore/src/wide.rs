//! UTF-16 helpers for talking to Win32.

/// NUL-terminated UTF-16 buffer.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Decode a NUL-terminated UTF-16 buffer.
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_including_non_ascii() {
        let s = "C:\\Users\\名前\\file.txt";
        let w = wide(s);
        assert_eq!(*w.last().unwrap(), 0);
        assert_eq!(from_wide(&w), s);
    }

    #[test]
    fn stray_nul_terminates() {
        let buf = [b'o' as u16, b'k' as u16, 0, b'x' as u16];
        assert_eq!(from_wide(&buf), "ok");
    }
}
