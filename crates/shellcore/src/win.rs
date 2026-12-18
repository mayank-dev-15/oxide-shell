//! Thin Win32 helpers shared by the Oxide Shell windows.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{
    HWND, LPARAM, LRESULT, POINT, RECT, SYSTEMTIME, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetTextExtentPoint32W,
    LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetTextColor, HDC, HFONT, TRANSPARENT,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Shell::{SHGetKnownFolderPath, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW,
    LoadCursorW, LoadIconW, PostQuitMessage, RegisterClassW, TranslateMessage, IDC_ARROW,
    IDI_APPLICATION, MSG, SW_SHOWNORMAL, WNDCLASSW, WNDPROC,
};

use crate::wide::wide;

pub type Color = u32;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn instance() -> windows_sys::Win32::Foundation::HINSTANCE {
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

/// Register a window class. Returns false if it already exists elsewhere.
pub fn register_class(name: &str, wndproc: WNDPROC) -> bool {
    let class = wide(name);
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: wndproc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance(),
        hIcon: unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) },
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
    };
    unsafe { RegisterClassW(&wc) != 0 }
}

#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Place {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn full_screen() -> Self {
        Self::new(
            0,
            0,
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(0) },
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(1) },
        )
    }
}

pub fn create_window(
    class: &str,
    title: &str,
    style: u32,
    ex_style: u32,
    place: Place,
    parent: HWND,
    param: *mut c_void,
) -> HWND {
    let class = wide(class);
    let title = wide(title);
    unsafe {
        CreateWindowExW(
            ex_style,
            class.as_ptr(),
            title.as_ptr(),
            style,
            place.x,
            place.y,
            place.w,
            place.h,
            parent,
            std::ptr::null_mut(),
            instance(),
            param,
        )
    }
}

/// Pump messages until WM_QUIT. Returns the exit code.
pub fn message_loop() -> i32 {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        msg.wParam as i32
    }
}

pub fn client_rect(hwnd: HWND) -> RECT {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    rect
}

pub fn make_font(face: &str, height: i32, weight: i32) -> HFONT {
    let face = wide(face);
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            face.as_ptr(),
        )
    }
}

pub fn fill(hdc: HDC, rect: &RECT, color: Color) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(hdc, rect, brush);
        DeleteObject(brush);
    }
}

pub struct DrawText {
    pub hdc: HDC,
    pub font: HFONT,
}

impl DrawText {
    pub fn text(&self, s: &str, rect: &mut RECT, color: Color, flags: u32) {
        let buf: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.hdc, self.font);
            SetBkMode(self.hdc, TRANSPARENT as i32);
            SetTextColor(self.hdc, color);
            DrawTextW(self.hdc, buf.as_ptr(), buf.len() as i32, rect, flags);
            SelectObject(self.hdc, old);
        }
    }
}

pub fn text_width(hdc: HDC, font: HFONT, s: &str) -> i32 {
    let buf: Vec<u16> = s.encode_utf16().collect();
    let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
    unsafe {
        let old = SelectObject(hdc, font);
        GetTextExtentPoint32W(hdc, buf.as_ptr(), buf.len() as i32, &mut size);
        SelectObject(hdc, old);
    }
    size.cx
}

pub fn hline(hdc: HDC, x1: i32, y: i32, x2: i32, color: Color) {
    unsafe {
        let pen = CreatePen(0, 1, color);
        let old = SelectObject(hdc, pen);
        MoveToEx(hdc, x1, y, std::ptr::null_mut());
        LineTo(hdc, x2, y);
        SelectObject(hdc, old);
        DeleteObject(pen);
    }
}

/// Filled circle, used for traffic lights and status dots.
pub fn circle(hdc: HDC, cx: i32, cy: i32, radius: i32, color: Color) {
    use windows_sys::Win32::Graphics::Gdi::{Ellipse, GetStockObject, NULL_PEN};
    unsafe {
        let brush = CreateSolidBrush(color);
        let old_brush = SelectObject(hdc, brush);
        let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
        Ellipse(hdc, cx - radius, cy - radius, cx + radius, cy + radius);
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(brush);
    }
}

pub fn rounded(hdc: HDC, rect: &RECT, color: Color, radius: i32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        let old = SelectObject(hdc, brush);
        RoundRect(hdc, rect.left, rect.top, rect.right, rect.bottom, radius, radius);
        SelectObject(hdc, old);
        DeleteObject(brush);
    }
}

/// Resolve a KNOWNFOLDERID to a filesystem path.
pub fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    unsafe {
        let mut raw: *mut u16 = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut raw);
        if hr < 0 || raw.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *raw.add(len) != 0 {
            len += 1;
        }
        let path = PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(raw, len)));
        CoTaskMemFree(raw as *const c_void);
        Some(path)
    }
}

/// Open a file, directory or URL with its registered handler.
pub fn launch(path: &Path) {
    let file = wide(&path.display().to_string());
    let verb = wide("open");
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn local_time() -> SYSTEMTIME {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        GetLocalTime(&mut t);
    }
    t
}

/// Cursor position in screen coordinates.
pub fn cursor_pos() -> POINT {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
    }
    pt
}

pub fn default_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub fn quit() {
    unsafe { PostQuitMessage(0) }
}

/// Paint into an off-screen buffer and blit once, avoiding flicker.
pub fn paint<F: FnOnce(HDC)>(hwnd: HWND, draw: F) {
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, EndPaint,
        PAINTSTRUCT, SRCCOPY,
    };
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let rect = client_rect(hwnd);
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w > 0 && h > 0 {
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old = SelectObject(mem, bmp);
            draw(mem);
            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
        EndPaint(hwnd, &ps);
    }
}

/// Alpha-blend a solid color over a rectangle for frosted glass tints.
pub fn blend(hdc: HDC, rect: &RECT, color: Color, alpha: u8) {
    use windows_sys::Win32::Graphics::Gdi::{
        AlphaBlend, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, AC_SRC_OVER,
        BLENDFUNCTION,
    };
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w <= 0 || h <= 0 {
        return;
    }
    unsafe {
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old = SelectObject(mem, bmp);
        let local = RECT { left: 0, top: 0, right: w, bottom: h };
        fill(mem, &local, color);
        let bf = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: 0,
        };
        AlphaBlend(hdc, rect.left, rect.top, w, h, mem, 0, 0, w, h, bf);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
}

/// Vertical two-color gradient.
pub fn vgradient(hdc: HDC, rect: &RECT, top: Color, bottom: Color) {
    use windows_sys::Win32::Graphics::Gdi::{
        GradientFill, GRADIENT_FILL_RECT_V, GRADIENT_RECT, TRIVERTEX,
    };
    let channel = |color: Color, shift: u32| (((color >> shift) & 0xff) as u16) << 8;
    let vertex = |y: i32, color: Color| TRIVERTEX {
        x: rect.left,
        y,
        Red: channel(color, 0),
        Green: channel(color, 8),
        Blue: channel(color, 16),
        Alpha: 0xff00,
    };
    let mut vertices = [vertex(rect.top, top), vertex(rect.bottom, bottom)];
    let mut mesh = GRADIENT_RECT { UpperLeft: 0, LowerRight: 1 };
    unsafe {
        GradientFill(
            hdc,
            vertices.as_mut_ptr(),
            2,
            &mut mesh as *mut _ as *const _,
            1,
            GRADIENT_FILL_RECT_V,
        );
    }
}

/// Dark title area, rounded corners and an acrylic backdrop where the OS
/// supports it (Windows 11). Harmless no-op elsewhere.
pub fn glass(hwnd: HWND, acrylic: bool) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMSBT_MAINWINDOW,
        DWMSBT_TRANSIENTWINDOW, DWMWCP_ROUND,
    };
    use windows_sys::Win32::UI::Controls::MARGINS;
    unsafe {
        let dark: i32 = 1;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const _ as *const _,
            4,
        );
        let corners: i32 = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corners as *const _ as *const _,
            4,
        );
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        DwmExtendFrameIntoClientArea(hwnd, &margins);
        let backdrop: i32 = if acrylic {
            DWMSBT_TRANSIENTWINDOW
        } else {
            DWMSBT_MAINWINDOW
        };
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            &backdrop as *const _ as *const _,
            4,
        );
    }
}
