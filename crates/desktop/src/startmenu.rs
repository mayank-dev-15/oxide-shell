//! Start menu popup: flattened Start Menu programs with a slide-and-fade
//! entrance, hover pills, scroll and launch.

use std::path::{Path, PathBuf};

use shellcore::anim::{Anim, Easing};
use shellcore::win::{self, rgb, DrawText};
use windows_sys::Win32::UI::Shell::{FOLDERID_CommonPrograms, FOLDERID_Programs};

use crate::ui::{DIVIDER, PANEL, TEXT, TEXT_DIM};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    InvalidateRect, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HFONT, HDC,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, GetWindowRect, KillTimer, MoveWindow, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW, GWLP_USERDATA, SW_HIDE, WA_INACTIVE,
    WM_ACTIVATE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT,
    WM_SHOWWINDOW, WM_TIMER, WS_POPUP,
};

pub const CLASS: &str = "OxideStartMenu";

const WIDTH: i32 = 360;
const ROW_H: i32 = 26;
const PAD: i32 = 6;
const MAX_HEIGHT: i32 = 560;
const TIMER_ANIM: usize = 3;

pub struct StartItem {
    pub label: String,
    pub path: PathBuf,
}

fn collect_dir(root: &Path, dir: &Path, items: &mut Vec<StartItem>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for item in read.flatten() {
        let path = item.path();
        if path.is_dir() {
            collect_dir(root, &path, items);
            continue;
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "lnk" | "exe" | "bat" | "cmd" | "url" | "msc") {
            continue;
        }
        let rel = path.strip_prefix(root).unwrap_or(&path);
        let label = rel.with_extension("").display().to_string().replace('\\', " > ");
        items.push(StartItem { label, path });
    }
}

pub fn collect_items() -> Vec<StartItem> {
    let mut roots = Vec::new();
    if let Some(p) = win::known_folder(&FOLDERID_Programs) {
        roots.push(p);
    }
    if let Some(p) = win::known_folder(&FOLDERID_CommonPrograms) {
        roots.push(p);
    }
    let mut items = Vec::new();
    for root in roots {
        collect_dir(&root, &root, &mut items);
    }
    items.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
    items.dedup_by(|a, b| a.label == b.label);
    items
}

struct StartMenu {
    hwnd: HWND,
    owner: HWND,
    items: Vec<StartItem>,
    hover: Option<usize>,
    scroll: i32,
    offset: Anim,
    alpha: Anim,
    font: HFONT,
    font_bold: HFONT,
}

impl StartMenu {
    fn reload(&mut self) {
        self.items = collect_items();
        self.hover = None;
        self.scroll = 0;
    }

    fn height(&self) -> i32 {
        ((self.items.len() as i32 * ROW_H + 2 * PAD + 24).min(MAX_HEIGHT)).max(ROW_H * 3)
    }

    fn place(&self) {
        let mut owner = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe {
            GetWindowRect(self.owner, &mut owner);
        }
        let h = self.height();
        unsafe {
            MoveWindow(self.hwnd, 8, owner.top - h - 4, WIDTH, h, 1);
        }
    }

    fn max_scroll(&self) -> i32 {
        let view = self.height() - 2 * PAD - 24;
        (self.items.len() as i32 * ROW_H - view).max(0)
    }

    fn offset_px(&self) -> i32 {
        self.offset.value().round() as i32
    }

    fn row_at(&self, y: i32) -> Option<usize> {
        let local = y - self.offset_px() - PAD - 24;
        if local < 0 {
            return None;
        }
        let index = ((local + self.scroll) / ROW_H) as usize;
        if index < self.items.len() {
            Some(index)
        } else {
            None
        }
    }

    fn hide(&self) {
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    fn start_entrance(&mut self) {
        self.offset = Anim::new(18.0, 0.0, 200, Easing::OutCubic);
        self.alpha = Anim::new(0.0, 255.0, 180, Easing::OutCubic);
        unsafe { SetTimer(self.hwnd, TIMER_ANIM, 16, None) };
    }

    fn paint(&self, hdc: HDC) {
        let rect = win::client_rect(self.hwnd);
        let alpha = self.alpha.value().clamp(0.0, 255.0) as u8;
        let dy = self.offset_px();

        // Frosted body.
        win::blend(hdc, &rect, PANEL, alpha);

        let shift = |r: RECT| RECT { left: r.left, top: r.top + dy, right: r.right, bottom: r.bottom + dy };
        let text = DrawText { hdc, font: self.font_bold };
        let mut title = shift(RECT { left: 12, top: 4, right: rect.right - 12, bottom: 24 });
        text.text("All programs", &mut title, TEXT_DIM, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
        win::hline(hdc, 8, 26 + dy, rect.right - 8, DIVIDER);

        let view_top = PAD + 24;
        let view_bottom = rect.bottom - PAD;
        let rows = ((view_bottom - view_top) / ROW_H + 1).max(0) as usize;
        let first = (self.scroll / ROW_H).max(0) as usize;
        let row_text = DrawText { hdc, font: self.font };
        for (offset, item) in self.items.iter().skip(first).take(rows).enumerate() {
            let index = first + offset;
            let y = view_top + index as i32 * ROW_H - self.scroll + dy;
            if y + ROW_H > view_bottom + dy {
                break;
            }
            let row = RECT { left: 6, top: y, right: rect.right - 6, bottom: y + ROW_H };
            if self.hover == Some(index) {
                win::blend(hdc, &row, rgb(255, 255, 255), 26);
            }
            let mut label = RECT { left: 16, top: y, right: rect.right - 16, bottom: y + ROW_H };
            row_text.text(&item.label, &mut label, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }
}

impl Drop for StartMenu {
    fn drop(&mut self) {
        unsafe {
            use windows_sys::Win32::Graphics::Gdi::DeleteObject;
            DeleteObject(self.font);
            DeleteObject(self.font_bold);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam as *const CREATESTRUCTW;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        return win::default_proc(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut StartMenu;
    if ptr.is_null() {
        return win::default_proc(hwnd, msg, wparam, lparam);
    }
    let menu = &mut *ptr;
    match msg {
        WM_SHOWWINDOW => {
            if wparam != 0 {
                menu.reload();
                menu.place();
                menu.start_entrance();
                InvalidateRect(hwnd, std::ptr::null(), 0);
                SetForegroundWindow(hwnd);
            }
            0
        }
        WM_PAINT => {
            win::paint(hwnd, |hdc| menu.paint(hdc));
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM {
                if menu.offset.done() && menu.alpha.done() {
                    KillTimer(hwnd, TIMER_ANIM);
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_MOUSEMOVE => {
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let hover = menu.row_at(y);
            if hover != menu.hover {
                menu.hover = hover;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            if let Some(index) = menu.row_at(y) {
                if let Some(item) = menu.items.get(index) {
                    win::launch(&item.path);
                    menu.hide();
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xffff) as i16 as i32;
            menu.scroll = (menu.scroll - delta / 120 * ROW_H * 3).clamp(0, menu.max_scroll());
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_KEYDOWN => {
            if (wparam as u16) == VK_ESCAPE {
                menu.hide();
            }
            0
        }
        WM_ACTIVATE => {
            if (wparam & 0xffff) as u32 == WA_INACTIVE {
                menu.hide();
            }
            0
        }
        _ => win::default_proc(hwnd, msg, wparam, lparam),
    }
}

/// Create the hidden start menu popup owned by `owner`.
pub fn create(owner: HWND) -> HWND {
    win::register_class(CLASS, Some(wndproc));
    let menu = Box::new(StartMenu {
        hwnd: std::ptr::null_mut(),
        owner,
        items: Vec::new(),
        hover: None,
        scroll: 0,
        offset: Anim::settled(0.0),
        alpha: Anim::settled(255.0),
        font: win::make_font("Segoe UI", -14, 400),
        font_bold: win::make_font("Segoe UI", -13, 600),
    });
    let hwnd = win::create_window(
        CLASS,
        "Start",
        WS_POPUP,
        0,
        win::Place::new(0, 0, WIDTH, MAX_HEIGHT),
        owner,
        Box::into_raw(menu) as *mut std::ffi::c_void,
    );
    if !hwnd.is_null() {
        win::glass(hwnd, true);
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut StartMenu;
        if !ptr.is_null() {
            unsafe { (*ptr).hwnd = hwnd };
        }
    }
    hwnd
}
