//! The desktop: wallpaper plus a grid of desktop icons.

use std::path::PathBuf;

use shellcore::entry::{list_dir, sort_entries, FileEntry, SortOrder};
use shellcore::wide::wide;
use shellcore::win::{self, rgb, DrawText, Place};

use crate::ui::{self, DESKTOP_FALLBACK, SELECT_TEXT};
use crate::taskbar;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, GetObjectW, InvalidateRect, SelectObject, SetStretchBltMode,
    StretchBlt, BITMAP, DT_CENTER, DT_SINGLELINE, DT_VCENTER, HALFTONE, HBITMAP, HFONT, HDC, SRCCOPY,
};
use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, LoadImageW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    SystemParametersInfoW, CREATESTRUCTW, GWLP_USERDATA, HWND_BOTTOM, IMAGE_BITMAP,
    LR_CREATEDIBSECTION, LR_LOADFROMFILE, SPI_GETDESKWALLPAPER, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, WM_CREATE, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_NCCREATE, WM_PAINT, WM_TIMER, WS_POPUP, WS_VISIBLE,
};

const CLASS: &str = "OxideDesktop";
const CELL_W: i32 = 110;
const CELL_H: i32 = 100;
const ICON: i32 = 40;
const MARGIN: i32 = 16;

struct Desktop {
    hwnd: HWND,
    entries: Vec<FileEntry>,
    selected: Option<usize>,
    hover: Option<usize>,
    font: HFONT,
    font_small: HFONT,
    wallpaper: Option<HBITMAP>,
}

fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(p) = win::known_folder(&FOLDERID_Desktop) {
        dirs.push(p);
    }
    if let Some(p) = win::known_folder(&FOLDERID_PublicDesktop) {
        dirs.push(p);
    }
    dirs
}

fn load_wallpaper() -> Option<HBITMAP> {
    unsafe {
        let mut buf = [0u16; 512];
        let ok = SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            buf.as_mut_ptr() as *mut _,
            0,
        );
        if ok == 0 {
            return None;
        }
        let path = shellcore::wide::from_wide(&buf);
        if path.is_empty() {
            return None;
        }
        let w = wide(&path);
        let handle = LoadImageW(
            std::ptr::null_mut(),
            w.as_ptr(),
            IMAGE_BITMAP,
            0,
            0,
            LR_LOADFROMFILE | LR_CREATEDIBSECTION,
        );
        if handle.is_null() {
            None
        } else {
            Some(handle as HBITMAP)
        }
    }
}

impl Desktop {
    fn new() -> Box<Self> {
        Box::new(Self {
            hwnd: std::ptr::null_mut(),
            entries: Vec::new(),
            selected: None,
            hover: None,
            font: win::make_font("Segoe UI", -16, 600),
            font_small: win::make_font("Segoe UI", -13, 400),
            wallpaper: load_wallpaper(),
        })
    }

    fn attach(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
        self.refresh();
    }

    fn refresh(&mut self) {
        let mut merged = Vec::new();
        for dir in desktop_dirs() {
            if let Ok(items) = list_dir(&dir) {
                merged.extend(items);
            }
        }
        sort_entries(&mut merged, SortOrder::default());
        let changed = merged.len() != self.entries.len()
            || merged
                .iter()
                .zip(self.entries.iter())
                .any(|(a, b)| a.name != b.name || a.len != b.len);
        if changed {
            self.entries = merged;
            if self.selected.map_or(false, |i| i >= self.entries.len()) {
                self.selected = None;
            }
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
        } else {
            // Keep timestamps current even when only metadata changed.
            self.entries = merged;
        }
    }

    fn icons_per_column(&self) -> usize {
        let rect = win::client_rect(self.hwnd);
        (((rect.bottom - 2 * MARGIN) / CELL_H).max(1)) as usize
    }

    fn cell_at(&self, x: i32, y: i32) -> Option<usize> {
        if x < MARGIN || y < MARGIN {
            return None;
        }
        let per_col = self.icons_per_column();
        let col = (x - MARGIN) / CELL_W;
        let row = (y - MARGIN) / CELL_H;
        let index = (col as usize) * per_col + row as usize;
        if index < self.entries.len() {
            Some(index)
        } else {
            None
        }
    }

    fn on_click(&mut self, x: i32, y: i32, double: bool) {
        match self.cell_at(x, y) {
            Some(index) => {
                self.selected = Some(index);
                if double {
                    if let Some(entry) = self.entries.get(index) {
                        win::launch(&entry.path);
                    }
                }
            }
            None => self.selected = None,
        }
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn paint_wallpaper(&self, hdc: HDC, rect: &RECT) {
        if let Some(bmp) = self.wallpaper {
            unsafe {
                let mem = CreateCompatibleDC(hdc);
                let old = SelectObject(mem, bmp);
                let mut bm: BITMAP = std::mem::zeroed();
                let read = GetObjectW(
                    bmp,
                    std::mem::size_of::<BITMAP>() as i32,
                    &mut bm as *mut _ as *mut _,
                );
                if read != 0 && bm.bmWidth > 0 && bm.bmHeight > 0 {
                    SetStretchBltMode(hdc, HALFTONE);
                    StretchBlt(
                        hdc,
                        0,
                        0,
                        rect.right,
                        rect.bottom,
                        mem,
                        0,
                        0,
                        bm.bmWidth,
                        bm.bmHeight,
                        SRCCOPY,
                    );
                } else {
                    win::fill(hdc, rect, DESKTOP_FALLBACK);
                }
                SelectObject(mem, old);
                DeleteDC(mem);
            }
        } else {
            win::fill(hdc, rect, DESKTOP_FALLBACK);
        }
    }

    fn paint(&self, hdc: HDC) {
        let rect = win::client_rect(self.hwnd);
        self.paint_wallpaper(hdc, &rect);
        let per_col = self.icons_per_column();
        for (i, entry) in self.entries.iter().enumerate() {
            let col = (i / per_col) as i32;
            let row = (i % per_col) as i32;
            let x = MARGIN + col * CELL_W;
            let y = MARGIN + row * CELL_H;
            if self.selected == Some(i) {
                let cell = RECT {
                    left: x + 2,
                    top: y,
                    right: x + CELL_W - 2,
                    bottom: y + CELL_H - 8,
                };
                win::rounded(hdc, &cell, rgb(0, 90, 130), 4);
            } else if self.hover == Some(i) {
                let cell = RECT {
                    left: x + 2,
                    top: y,
                    right: x + CELL_W - 2,
                    bottom: y + CELL_H - 8,
                };
                win::blend(hdc, &cell, rgb(255, 255, 255), 20);
            }
            ui::badge(hdc, x + (CELL_W - ICON) / 2, y + 4, ICON, entry, self.font);
            let label = RECT {
                left: x + 4,
                top: y + ICON + 10,
                right: x + CELL_W - 4,
                bottom: y + CELL_H,
            };
            let mut shadow = label;
            shadow.left += 1;
            shadow.top += 1;
            DrawText { hdc, font: self.font_small }.text(
                &entry.name,
                &mut shadow,
                rgb(0, 0, 0),
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
            let mut text_rect = label;
            DrawText { hdc, font: self.font_small }.text(
                &entry.name,
                &mut text_rect,
                SELECT_TEXT,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            use windows_sys::Win32::Graphics::Gdi::DeleteObject;
            DeleteObject(self.font);
            DeleteObject(self.font_small);
            if let Some(bmp) = self.wallpaper {
                DeleteObject(bmp);
            }
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam as *const CREATESTRUCTW;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        return win::default_proc(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Desktop;
    if ptr.is_null() {
        return win::default_proc(hwnd, msg, wparam, lparam);
    }
    let desk = &mut *ptr;
    match msg {
        WM_CREATE => {
            desk.attach(hwnd);
            SetTimer(hwnd, 1, 5000, None);
            0
        }
        WM_PAINT => {
            win::paint(hwnd, |hdc| desk.paint(hdc));
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            desk.on_click(x, y, msg == WM_LBUTTONDBLCLK);
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let hover = desk.cell_at(x, y);
            if hover != desk.hover {
                desk.hover = hover;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_TIMER => {
            desk.refresh();
            0
        }
        WM_DESTROY => {
            let _ = Box::from_raw(ptr);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            win::quit();
            0
        }
        _ => win::default_proc(hwnd, msg, wparam, lparam),
    }
}

pub fn run() {
    if !win::register_class(CLASS, Some(wndproc)) {
        return;
    }
    let desk = Desktop::new();
    let hwnd = win::create_window(
        CLASS,
        "",
        WS_POPUP | WS_VISIBLE,
        0,
        Place::full_screen(),
        std::ptr::null_mut(),
        Box::into_raw(desk) as *mut std::ffi::c_void,
    );
    if hwnd.is_null() {
        return;
    }
    unsafe {
        // Keep the desktop behind every other window.
        SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        ShowWindow(hwnd, SW_SHOW);
    }
    taskbar::run();
    win::message_loop();
}
