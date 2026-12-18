//! Colors and drawing helpers shared by the desktop shell windows.

use shellcore::entry::FileEntry;
use shellcore::win::{self, rgb, Color, DrawText};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    DT_CENTER, DT_SINGLELINE, DT_VCENTER, HFONT, HDC,
};

pub const PANEL: Color = rgb(24, 26, 32);
pub const PANEL_HOVER: Color = rgb(44, 48, 58);
pub const TEXT: Color = rgb(230, 234, 242);
pub const TEXT_DIM: Color = rgb(150, 156, 170);
pub const SELECT_TEXT: Color = rgb(255, 255, 255);
pub const ACCENT: Color = rgb(0, 160, 220);
pub const DESKTOP_FALLBACK: Color = rgb(16, 28, 44);
pub const DIVIDER: Color = rgb(52, 56, 68);

/// Two-letter tag and color for a file kind.
pub fn kind_badge(entry: &FileEntry) -> ([char; 2], Color) {
    if entry.is_dir {
        return (['F', 'D'], rgb(226, 176, 60));
    }
    let ext = entry.extension();
    let (tag, color) = match ext.as_str() {
        "exe" | "lnk" | "bat" | "cmd" | "msi" | "com" | "ps1" => ("EX", rgb(80, 150, 235)),
        "txt" | "md" | "log" | "ini" | "json" | "toml" | "rs" | "c" | "h" | "py" | "js" => {
            ("TX", rgb(160, 166, 180))
        }
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" => ("IM", rgb(90, 190, 120)),
        "zip" | "7z" | "rar" | "gz" | "tar" | "xz" => ("AR", rgb(170, 120, 220)),
        "mp3" | "wav" | "flac" | "ogg" | "mp4" | "mkv" | "avi" => ("MD", rgb(230, 120, 170)),
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" => ("DC", rgb(225, 95, 90)),
        _ => {
            let mut chars = ext.chars();
            let a = chars.next().unwrap_or('?').to_ascii_uppercase();
            let b = chars.next().unwrap_or('?').to_ascii_uppercase();
            return ([a, b], rgb(110, 116, 130));
        }
    };
    let mut chars = tag.chars();
    (
        [chars.next().unwrap_or('?'), chars.next().unwrap_or('?')],
        color,
    )
}

/// Rounded icon badge with its kind tag.
pub fn badge(hdc: HDC, x: i32, y: i32, size: i32, entry: &FileEntry, font: HFONT) {
    let (tag, color) = kind_badge(entry);
    let rect = RECT {
        left: x,
        top: y,
        right: x + size,
        bottom: y + size,
    };
    win::rounded(hdc, &rect, color, (size / 6).max(4));
    let label: String = tag.iter().collect();
    let mut text_rect = rect;
    DrawText { hdc, font }.text(
        &label,
        &mut text_rect,
        rgb(20, 22, 26),
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
}
