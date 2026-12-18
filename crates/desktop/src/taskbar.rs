//! Taskbar as a floating dock: rounded glass bar with a start orb,
//! window buttons and a clock, plus the start menu popup.

use std::path::PathBuf;

use shellcore::anim::{Anim, Easing};
use shellcore::config::Config;
use shellcore::win::{self, rgb, DrawText};

use crate::startmenu;
use crate::ui::{ACCENT, PANEL, PANEL_HOVER, TEXT, TEXT_DIM};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    InvalidateRect, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HFONT, HDC,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_CONTROL, VK_ESCAPE};
use windows_sys::Win32::UI::Shell::{SHAppBarMessage, APPBARDATA, ABE_BOTTOM, ABM_NEW, ABM_SETPOS};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowLongPtrW,
    GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    KillTimer, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    CREATESTRUCTW, GWL_EXSTYLE, GWLP_USERDATA, GW_OWNER, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE,
    SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, WM_APP, WM_CREATE, WM_DESTROY, WM_HOTKEY,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCCREATE, WM_PAINT, WM_TIMER, WS_EX_TOOLWINDOW, WS_POPUP,
    WS_VISIBLE,
};

const CLASS: &str = "OxideTaskbar";
const CLOCK_W: i32 = 96;
const TASK_MAX_W: i32 = 170;
const HOTKEY_START: i32 = 1;
const TIMER_CLOCK: usize = 1;
const TIMER_ANIM: usize = 2;

const DOCK_MARGIN: i32 = 8;
const DOCK_H: i32 = 48;

fn config() -> Config {
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_default();
    Config::load(&base.join("OxideShell").join("config.ini"))
}

struct Taskbar {
    hwnd: HWND,
    menu: HWND,
    font: HFONT,
    font_bold: HFONT,
    font_small: HFONT,
    tasks: Vec<HWND>,
    clock: String,
    date: String,
    start_hover: bool,
    start_scale: Anim,
    hover_task: Option<usize>,
    reserved_h: i32,
}

impl Taskbar {
    fn new() -> Box<Self> {
        let reserved = config().get_u32("taskbar.height", 64) as i32;
        Box::new(Self {
            hwnd: std::ptr::null_mut(),
            menu: std::ptr::null_mut(),
            font: win::make_font("Segoe UI", -14, 400),
            font_bold: win::make_font("Segoe UI", -15, 600),
            font_small: win::make_font("Segoe UI", -12, 400),
            tasks: Vec::new(),
            clock: String::new(),
            date: String::new(),
            start_hover: false,
            start_scale: Anim::settled(0.0),
            hover_task: None,
            reserved_h: reserved.clamp(DOCK_H + 2 * DOCK_MARGIN, 140),
        })
    }

    fn attach(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
        win::glass(hwnd, true);
        self.menu = startmenu::create(hwnd);
        self.update_clock();
        self.enum_tasks();
        unsafe {
            RegisterHotKey(hwnd, HOTKEY_START, MOD_CONTROL, VK_ESCAPE as u32);
            SetTimer(hwnd, TIMER_CLOCK, 1000, None);
        }
        self.register_appbar();
    }

    fn register_appbar(&mut self) {
        unsafe {
            let mut data: APPBARDATA = std::mem::zeroed();
            data.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
            data.hWnd = self.hwnd;
            data.uCallbackMessage = WM_APP + 1;
            data.uEdge = ABE_BOTTOM;
            SHAppBarMessage(ABM_NEW, &mut data);
            data.rc = RECT {
                left: 0,
                top: GetSystemMetrics(SM_CYSCREEN) - self.reserved_h,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            };
            SHAppBarMessage(ABM_SETPOS, &mut data);
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                data.rc.left,
                data.rc.top,
                data.rc.right - data.rc.left,
                data.rc.bottom - data.rc.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            // Shape the window into a floating rounded dock; the rest of the
            // reserved strip stays click-through.
            let width = GetSystemMetrics(SM_CXSCREEN);
            let region = windows_sys::Win32::Graphics::Gdi::CreateRoundRectRgn(
                DOCK_MARGIN,
                DOCK_MARGIN,
                width - DOCK_MARGIN + 1,
                DOCK_MARGIN + DOCK_H + 1,
                20,
                20,
            );
            windows_sys::Win32::Graphics::Gdi::SetWindowRgn(self.hwnd, region, 1);
        }
    }

    fn update_clock(&mut self) {
        let t = win::local_time();
        self.clock = format!("{:02}:{:02}", t.wHour, t.wMinute);
        self.date = format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay);
    }

    fn enum_tasks(&mut self) {
        let mut list: Vec<HWND> = Vec::new();
        unsafe {
            EnumWindows(Some(enum_windows), &mut list as *mut _ as isize);
        }
        self.tasks = list;
    }

    fn title_of(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }

    fn activate(hwnd: HWND) {
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }

    fn dock_rect(&self) -> RECT {
        let width = win::client_rect(self.hwnd).right;
        RECT {
            left: DOCK_MARGIN,
            top: DOCK_MARGIN,
            right: width - DOCK_MARGIN,
            bottom: DOCK_MARGIN + DOCK_H,
        }
    }

    fn orb_center(&self) -> (i32, i32) {
        let dock = self.dock_rect();
        (dock.left + 28, (dock.top + dock.bottom) / 2)
    }

    fn task_rects(&self) -> Vec<(HWND, RECT)> {
        let dock = self.dock_rect();
        let mut out = Vec::new();
        if self.tasks.is_empty() {
            return out;
        }
        let mut x = dock.left + 56;
        let avail = (dock.right - CLOCK_W - x - 8).max(0);
        let each = (avail / self.tasks.len() as i32).clamp(40, TASK_MAX_W);
        for task in &self.tasks {
            if x + each > dock.right - CLOCK_W {
                break;
            }
            out.push((
                *task,
                RECT {
                    left: x,
                    top: dock.top + 8,
                    right: x + each - 4,
                    bottom: dock.bottom - 8,
                },
            ));
            x += each;
        }
        out
    }

    fn toggle_menu(&mut self) {
        unsafe {
            if IsWindowVisible(self.menu) != 0 {
                ShowWindow(self.menu, SW_HIDE);
            } else {
                ShowWindow(self.menu, SW_SHOW);
            }
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }

    fn on_click(&mut self, x: i32, y: i32) {
        let (ox, oy) = self.orb_center();
        let (dx, dy) = (x - ox, y - oy);
        if dx * dx + dy * dy <= 20 * 20 {
            self.toggle_menu();
            return;
        }
        for (i, (task, rect)) in self.task_rects().into_iter().enumerate() {
            if x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom {
                let _ = i;
                Self::activate(task);
                return;
            }
        }
    }

    fn paint(&self, hdc: HDC) {
        let dock = self.dock_rect();

        // Floating dock: vertical sheen, frosted tint, hairline top edge.
        win::vgradient(
            hdc,
            &dock,
            rgb(52, 58, 74),
            rgb(22, 25, 33),
        );
        win::blend(hdc, &dock, PANEL, 120);
        win::hline(hdc, dock.left + 10, dock.top + 1, dock.right - 10, rgb(90, 98, 118));

        // Start orb with an eased hover scale.
        let (ox, oy) = self.orb_center();
        let radius = 13 + (self.start_scale.value() * 3.0) as i32;
        win::circle(hdc, ox, oy, radius, ACCENT);
        win::circle(hdc, ox, oy, radius - 5, rgb(255, 255, 255));
        DrawText { hdc, font: self.font_bold }.text(
            "S",
            &mut RECT { left: ox - 10, top: oy - 10, right: ox + 10, bottom: oy + 10 },
            ACCENT,
            windows_sys::Win32::Graphics::Gdi::DT_CENTER
                | windows_sys::Win32::Graphics::Gdi::DT_VCENTER
                | DT_SINGLELINE,
        );

        // Window buttons.
        let foreground = unsafe { GetForegroundWindow() };
        for (i, (task, r)) in self.task_rects().into_iter().enumerate() {
            let active = task == foreground;
            if active {
                win::blend(hdc, &r, ACCENT, 120);
            } else if self.hover_task == Some(i) {
                win::blend(hdc, &r, rgb(255, 255, 255), 30);
            } else {
                win::blend(hdc, &r, PANEL_HOVER, 90);
            }
            let mut title = r;
            title.left += 10;
            title.right -= 8;
            DrawText { hdc, font: self.font }.text(
                &Self::title_of(task),
                &mut title,
                if active { rgb(255, 255, 255) } else { TEXT },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }

        // Clock.
        let mut time_rect = RECT {
            left: dock.right - CLOCK_W,
            top: dock.top + 6,
            right: dock.right - 14,
            bottom: dock.top + 26,
        };
        DrawText { hdc, font: self.font_bold }.text(
            &self.clock,
            &mut time_rect,
            TEXT,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
        let mut date_rect = RECT {
            left: dock.right - CLOCK_W,
            top: dock.top + 24,
            right: dock.right - 14,
            bottom: dock.bottom - 4,
        };
        DrawText { hdc, font: self.font_small }.text(
            &self.date,
            &mut date_rect,
            TEXT_DIM,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        unsafe {
            use windows_sys::Win32::Graphics::Gdi::DeleteObject;
            DeleteObject(self.font);
            DeleteObject(self.font_bold);
            DeleteObject(self.font_small);
        }
    }
}

unsafe extern "system" fn enum_windows(hwnd: HWND, lparam: LPARAM) -> i32 {
    let list = &mut *(lparam as *mut Vec<HWND>);
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    if !GetWindow(hwnd, GW_OWNER).is_null() {
        return 1;
    }
    if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
        return 1;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == std::process::id() {
        return 1;
    }
    let mut buf = [0u16; 256];
    if GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) <= 0 {
        return 1;
    }
    list.push(hwnd);
    1
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam as *const CREATESTRUCTW;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        return win::default_proc(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Taskbar;
    if ptr.is_null() {
        return win::default_proc(hwnd, msg, wparam, lparam);
    }
    let bar = &mut *ptr;
    match msg {
        WM_CREATE => {
            bar.attach(hwnd);
            0
        }
        WM_PAINT => {
            win::paint(hwnd, |hdc| bar.paint(hdc));
            0
        }
        WM_TIMER => {
            match wparam {
                TIMER_CLOCK => {
                    bar.update_clock();
                    bar.enum_tasks();
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                TIMER_ANIM => {
                    if bar.start_scale.done() {
                        KillTimer(hwnd, TIMER_ANIM);
                    }
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                _ => {}
            }
            0
        }
        WM_HOTKEY => {
            bar.toggle_menu();
            0
        }
        WM_LBUTTONDOWN => {
            bar.on_click((lparam & 0xffff) as i16 as i32, ((lparam >> 16) & 0xffff) as i16 as i32);
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let (ox, oy) = bar.orb_center();
            let (dx, dy) = (x - ox, y - oy);
            let hover = dx * dx + dy * dy <= 20 * 20;
            if hover != bar.start_hover {
                bar.start_hover = hover;
                bar.start_scale.retarget(if hover { 1.0 } else { 0.0 }, 160);
                bar.start_scale.set_easing(Easing::OutBack);
                SetTimer(hwnd, TIMER_ANIM, 16, None);
            }
            let task_hover = bar
                .task_rects()
                .iter()
                .position(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
            if task_hover != bar.hover_task {
                bar.hover_task = task_hover;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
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
    let bar = Taskbar::new();
    let height = bar.reserved_h;
    let hwnd = win::create_window(
        CLASS,
        "",
        WS_POPUP | WS_VISIBLE,
        0,
        win::Place::new(0, 0, 0, height),
        std::ptr::null_mut(),
        Box::into_raw(bar) as *mut std::ffi::c_void,
    );
    if hwnd.is_null() {
        return;
    }
}
