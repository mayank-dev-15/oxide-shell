//! Colors, file-kind icons and small widgets for the explorer.

use shellcore::entry::FileEntry;
use shellcore::win::{self, rgb, Color, DrawText};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{HFONT, HDC, DT_CENTER, DT_SINGLELINE, DT_VCENTER};

pub const BG: Color = rgb(28, 30, 36);
pub const PANEL: Color = rgb(40, 43, 52);
pub const PANEL_HOVER: Color = rgb(54, 58, 70);
pub const TEXT: Color = rgb(226, 230, 238);
pub const TEXT_DIM: Color = rgb(138, 144, 158);
pub const ROW_ALT: Color = rgb(32, 34, 41);
pub const DIVIDER: Color = rgb(56, 60, 72);

/// Two-letter tag and color describing a file's kind.
pub fn kind_badge(entry: &FileEntry) -> ([char; 2], Color) {
    if entry.is_dir {
        return (['F', 'D'], rgb(226, 176, 60));
    }
    let ext = entry.extension();
    let (tag, color) = match ext.as_str() {
        "exe" | "lnk" | "bat" | "cmd" | "msi" | "com" | "ps1" => ("EX", rgb(80, 150, 235)),
        "txt" | "md" | "log" | "ini" | "toml" | "json" | "yaml" | "yml" | "rs" | "c" | "h"
        | "py" | "js" | "ts" | "xml" | "csv" => ("TX", rgb(160, 166, 180)),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" => ("IM", rgb(90, 190, 120)),
        "zip" | "7z" | "rar" | "gz" | "tar" | "xz" | "bz2" => ("AR", rgb(170, 120, 220)),
        "mp3" | "wav" | "flac" | "ogg" | "mp4" | "mkv" | "avi" | "mov" => ("MD", rgb(230, 120, 170)),
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" => ("DC", rgb(225, 95, 90)),
        _ => {
            let mut chars = ext.chars();
            let a = chars.next().unwrap_or('?');
            let b = chars.next().unwrap_or('?');
            return ([a.to_ascii_uppercase(), b.to_ascii_uppercase()], rgb(110, 116, 130));
        }
    };
    let mut chars = tag.chars();
    (
        [
            chars.next().unwrap_or('?'),
            chars.next().unwrap_or('?'),
        ],
        color,
    )
}

/// Draw a rounded badge with a two-letter kind tag.
pub fn draw_badge(hdc: HDC, x: i32, y: i32, size: i32, entry: &FileEntry, font: HFONT) {
    let (tag, color) = kind_badge(entry);
    let rect = RECT {
        left: x,
        top: y,
        right: x + size,
        bottom: y + size,
    };
    win::rounded(hdc, &rect, color, 5);
    let label: String = tag.iter().collect();
    let mut text_rect = rect;
    DrawText { hdc, font }.text(&label, &mut text_rect, rgb(20, 22, 26), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
}

/// Flat toolbar button; `enabled` dims it.
pub fn toolbar_button(hdc: HDC, rect: RECT, label: &str, font: HFONT, active: bool, hovered: bool) {
    if hovered && active {
        win::rounded(hdc, &rect, PANEL_HOVER, 6);
    }
    let color = if active { TEXT } else { TEXT_DIM };
    let mut r = rect;
    DrawText { hdc, font }.text(label, &mut r, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
}
