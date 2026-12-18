//! The explorer window, Finder-style: frameless vibrancy, traffic lights,
//! a places sidebar, and eased scrolling.

use std::path::PathBuf;

use shellcore::anim::{Anim, Easing};
use shellcore::entry::{format_modified, human_size, list_dir, sort_entries, FileEntry, SortKey, SortOrder};
use shellcore::fsx;
use shellcore::history::History;
use shellcore::wide::wide;
use shellcore::win::{self, rgb, DrawText, Place};

use crate::ui::{self, BG, DIVIDER, PANEL, ROW_ALT, TEXT, TEXT_DIM};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, InvalidateRect, DT_END_ELLIPSIS, DT_LEFT, DT_PATH_ELLIPSIS, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, HFONT, HDC,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_F5, VK_HOME, VK_LEFT, VK_MENU, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Profile, FOLDERID_Videos,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, DestroyWindow, GetWindowLongPtrW, IsZoomed,
    MessageBoxW, SetTimer, SetWindowLongPtrW, SetWindowTextW, ShowWindow, TrackPopupMenu,
    CREATESTRUCTW, GWLP_USERDATA, HTCLIENT, IDYES, MB_ICONQUESTION, MB_YESNO, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN, WM_CREATE, WM_DESTROY,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE,
    WM_NCCREATE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_SIZE, WM_TIMER, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE,
};

const CLASS: &str = "OxideExplorer";

const TOOLBAR_H: i32 = 40;
const HEADER_H: i32 = 26;
const ROW_H: i32 = 28;
const STATUS_H: i32 = 24;
const SIDEBAR_W: i32 = 190;
const BTN_W: i32 = 34;
const BTN_H: i32 = 28;
const TIMER_ANIM: usize = 2;

const CMD_NEW_FOLDER: usize = 1;
const CMD_REFRESH: usize = 2;
const CMD_DELETE: usize = 3;
const CMD_DUPLICATE: usize = 4;

const LIGHT_RED: u32 = 0x00_57_5f_ff;
const LIGHT_YELLOW: u32 = 0x00_2e_bc_fe;
const LIGHT_GREEN: u32 = 0x00_40_c8_28;

struct Explorer {
    hwnd: HWND,
    history: History,
    entries: Vec<FileEntry>,
    order: SortOrder,
    selected: Option<usize>,
    hover_row: Option<usize>,
    hover_light: Option<usize>,
    hover_button: Option<usize>,
    scroll: Anim,
    pill: Anim,
    places: Vec<(String, PathBuf)>,
    active_place: Option<usize>,
    font: HFONT,
    font_bold: HFONT,
    font_small: HFONT,
    error: Option<String>,
}

fn loword(v: LPARAM) -> i32 {
    (v & 0xffff) as i16 as i32
}

fn hiword(v: LPARAM) -> i32 {
    ((v >> 16) & 0xffff) as i16 as i32
}

fn light_centers() -> [(i32, i32); 3] {
    [(22, 20), (42, 20), (62, 20)]
}

impl Explorer {
    fn new() -> Box<Self> {
        let start = std::env::current_dir()
            .or_else(|_| std::env::var("USERPROFILE").map(PathBuf::from))
            .unwrap_or_else(|_| PathBuf::from("C:\\"));
        let mut places = Vec::new();
        for (label, id) in [
            ("Home", &FOLDERID_Profile),
            ("Desktop", &FOLDERID_Desktop),
            ("Documents", &FOLDERID_Documents),
            ("Downloads", &FOLDERID_Downloads),
            ("Pictures", &FOLDERID_Pictures),
            ("Music", &FOLDERID_Music),
            ("Videos", &FOLDERID_Videos),
        ] {
            if let Some(path) = win::known_folder(id) {
                places.push((label.to_string(), path));
            }
        }
        if let Ok(drive) = std::env::var("SystemDrive") {
            places.push(("System".to_string(), PathBuf::from(format!("{}\\", drive))));
        }
        Box::new(Self {
            hwnd: std::ptr::null_mut(),
            history: History::new(start),
            entries: Vec::new(),
            order: SortOrder::default(),
            selected: None,
            hover_row: None,
            hover_light: None,
            hover_button: None,
            scroll: Anim::settled(0.0),
            pill: Anim::settled(0.0),
            places,
            active_place: None,
            font: win::make_font("Segoe UI", -14, 400),
            font_bold: win::make_font("Segoe UI", -14, 600),
            font_small: win::make_font("Segoe UI", -13, 400),
            error: None,
        })
    }

    fn attach(&mut self, hwnd: HWND) {
        self.hwnd = hwnd;
        win::glass(hwnd, true);
        self.reload();
    }

    fn reload(&mut self) {
        match list_dir(self.history.current()) {
            Ok(mut entries) => {
                sort_entries(&mut entries, self.order);
                self.entries = entries;
                self.error = None;
            }
            Err(e) => {
                self.entries.clear();
                self.error = Some(format!("{}: {}", self.history.current().display(), e));
            }
        }
        self.selected = None;
        self.scroll = Anim::settled(0.0);
        self.active_place = self
            .places
            .iter()
            .position(|(_, p)| p == self.history.current());
        let y = self.active_place.map(|i| sidebar_row_y(i)).unwrap_or(0) as f32;
        self.pill = Anim::settled(y);
        let title = self.history.current().display().to_string();
        unsafe {
            if !self.hwnd.is_null() {
                SetWindowTextW(self.hwnd, wide(&title).as_ptr());
                InvalidateRect(self.hwnd, std::ptr::null(), 0);
            }
        }
    }

    fn navigate(&mut self, target: PathBuf) {
        if self.history.navigate(target) {
            self.reload();
        }
    }

    fn list_top(&self) -> i32 {
        TOOLBAR_H + HEADER_H
    }

    fn list_height(&self) -> i32 {
        let rect = win::client_rect(self.hwnd);
        (rect.bottom - rect.top - self.list_top() - STATUS_H).max(0)
    }

    fn max_scroll(&self) -> i32 {
        (self.entries.len() as i32 * ROW_H - self.list_height()).max(0)
    }

    fn scroll_px(&self) -> i32 {
        self.scroll.value().round() as i32
    }

    fn scroll_to(&mut self, target: i32) {
        let clamped = target.clamp(0, self.max_scroll()) as f32;
        if (self.scroll.target() - clamped).abs() > 0.5 {
            self.scroll.retarget(clamped, 220);
            self.scroll.set_easing(Easing::OutCubic);
            self.kick();
        }
    }

    fn ensure_visible(&mut self, index: usize) {
        let top = index as i32 * ROW_H;
        let bottom = top + ROW_H;
        let view = self.list_height();
        let current = self.scroll_px();
        if top < current {
            self.scroll_to(top);
        } else if bottom > current + view {
            self.scroll_to(bottom - view);
        }
    }

    fn kick(&self) {
        unsafe { SetTimer(self.hwnd, TIMER_ANIM, 16, None) };
    }

    fn select(&mut self, index: usize) {
        if index < self.entries.len() {
            self.selected = Some(index);
            self.ensure_visible(index);
        }
    }

    fn open_selected(&mut self) {
        let Some(index) = self.selected else { return };
        let Some(entry) = self.entries.get(index) else { return };
        if entry.is_dir {
            let path = entry.path.clone();
            self.navigate(path);
        } else {
            win::launch(&entry.path);
        }
    }

    fn delete_selected(&mut self) {
        let Some(index) = self.selected else { return };
        let Some(entry) = self.entries.get(index) else { return };
        let what = if entry.is_dir { "folder and everything inside it" } else { "file" };
        let prompt = format!("Delete the {} \"{}\"?", what, entry.name);
        let answer = unsafe {
            MessageBoxW(
                self.hwnd,
                wide(&prompt).as_ptr(),
                wide("Confirm delete").as_ptr(),
                MB_YESNO | MB_ICONQUESTION,
            )
        };
        if answer != IDYES {
            return;
        }
        let path = entry.path.clone();
        let result = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if let Err(e) = result {
            self.error = Some(format!("{}: {}", path.display(), e));
        }
        self.reload();
    }

    fn duplicate_selected(&mut self) {
        let Some(index) = self.selected else { return };
        let Some(entry) = self.entries.get(index) else { return };
        if entry.is_dir {
            return;
        }
        let target = fsx::unique_sibling(&entry.path);
        if let Err(e) = fsx::copy(&entry.path, &target, false) {
            self.error = Some(format!("{}", e));
        }
        self.reload();
    }

    fn new_folder(&mut self) {
        let base = self.history.current().to_path_buf();
        for n in 1.. {
            let name = if n == 1 {
                "New folder".to_string()
            } else {
                format!("New folder ({})", n)
            };
            let path = base.join(name);
            if path.exists() {
                continue;
            }
            match std::fs::create_dir(&path) {
                Ok(()) => self.reload(),
                Err(e) => {
                    self.error = Some(format!("{}: {}", path.display(), e));
                    unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
                }
            }
            return;
        }
    }

    fn on_click(&mut self, x: i32, y: i32, double: bool) {
        // Traffic lights.
        for (i, (cx, cy)) in light_centers().iter().enumerate() {
            let (dx, dy) = (x - cx, y - cy);
            if dx * dx + dy * dy <= 8 * 8 {
                unsafe {
                    match i {
                        0 => {
                            DestroyWindow(self.hwnd);
                        }
                        1 => {
                            ShowWindow(self.hwnd, SW_MINIMIZE);
                        }
                        _ => {
                            if IsZoomed(self.hwnd) != 0 {
                                ShowWindow(self.hwnd, SW_RESTORE);
                            } else {
                                ShowWindow(self.hwnd, SW_MAXIMIZE);
                            }
                        }
                    }
                }
                return;
            }
        }

        if y < TOOLBAR_H {
            let start = 88;
            if x >= start && (x - start) % BTN_W < BTN_W - 4 {
                match ((x - start) / BTN_W) as usize {
                    0 => {
                        if self.history.go_back().is_some() {
                            self.reload();
                        }
                    }
                    1 => {
                        if self.history.go_forward().is_some() {
                            self.reload();
                        }
                    }
                    2 => {
                        if self.history.go_up().is_some() {
                            self.reload();
                        }
                    }
                    _ => {}
                }
            }
            return;
        }

        if x < SIDEBAR_W && y < win::client_rect(self.hwnd).bottom - STATUS_H {
            let index = ((y - TOOLBAR_H - 8) / 30).max(0) as usize;
            if y >= TOOLBAR_H + 8 && index < self.places.len() {
                self.pill.retarget(sidebar_row_y(index) as f32, 180);
                self.pill.set_easing(Easing::OutCubic);
                self.kick();
                let path = self.places[index].1.clone();
                self.navigate(path);
            }
            return;
        }

        if y < self.list_top() {
            let width = win::client_rect(self.hwnd).right;
            let key = if x < width - 260 {
                SortKey::Name
            } else if x < width - 160 {
                SortKey::Size
            } else {
                SortKey::Modified
            };
            self.order.toggle(key);
            sort_entries(&mut self.entries, self.order);
        } else if y < win::client_rect(self.hwnd).bottom - STATUS_H {
            let offset = self.scroll_px() + (y - self.list_top());
            if offset >= 0 {
                self.select((offset / ROW_H) as usize);
                if double {
                    self.open_selected();
                }
            }
        }
    }

    fn on_key(&mut self, key: u32) {
        let alt = unsafe { GetKeyState(VK_MENU as i32) } < 0;
        let count = self.entries.len();
        match key as u16 {
            k if k == VK_DOWN => {
                let next = self.selected.map_or(0, |i| i + 1).min(count.saturating_sub(1));
                self.select(next);
            }
            k if k == VK_UP => {
                let next = self.selected.map_or(0, |i| i.saturating_sub(1));
                self.select(next);
            }
            k if k == VK_HOME => self.select(0),
            k if k == VK_END => self.select(count.saturating_sub(1)),
            k if k == VK_PRIOR => {
                let page = (self.list_height() / ROW_H).max(1);
                let next = self.selected.map_or(0, |i| i.saturating_sub(page as usize));
                self.select(next);
            }
            k if k == VK_NEXT => {
                let page = (self.list_height() / ROW_H).max(1) as usize;
                let next = self.selected.map_or(0, |i| (i + page).min(count.saturating_sub(1)));
                self.select(next);
            }
            k if k == VK_RETURN => self.open_selected(),
            k if k == VK_BACK => {
                if self.history.go_up().is_some() {
                    self.reload();
                }
            }
            k if k == VK_F5 => self.reload(),
            k if k == VK_DELETE => self.delete_selected(),
            k if k == VK_LEFT && alt => {
                if self.history.go_back().is_some() {
                    self.reload();
                }
            }
            k if k == VK_RIGHT && alt => {
                if self.history.go_forward().is_some() {
                    self.reload();
                }
            }
            _ => {}
        }
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn on_context_menu(&mut self, x: i32, y: i32) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            AppendMenuW(menu, 0, CMD_NEW_FOLDER, wide("New folder").as_ptr());
            AppendMenuW(menu, 0, CMD_REFRESH, wide("Refresh").as_ptr());
            if self.selected.is_some() {
                AppendMenuW(menu, 0, CMD_DUPLICATE, wide("Duplicate").as_ptr());
                AppendMenuW(menu, 0, CMD_DELETE, wide("Delete").as_ptr());
            }
            let mut pt = POINT { x, y };
            ClientToScreen(self.hwnd, &mut pt);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                std::ptr::null(),
            ) as usize;
            DestroyMenu(menu);
            match cmd {
                CMD_NEW_FOLDER => self.new_folder(),
                CMD_REFRESH => self.reload(),
                CMD_DUPLICATE => self.duplicate_selected(),
                CMD_DELETE => self.delete_selected(),
                _ => {}
            }
        }
    }

    fn paint(&self, hdc: HDC) {
        let rect = win::client_rect(self.hwnd);
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;

        // Translucent base over the DWM acrylic backdrop.
        win::blend(hdc, &rect, BG, 185);
        win::vgradient(
            hdc,
            &rect,
            rgb(46, 52, 66),
            rgb(16, 18, 24),
        );
        win::blend(hdc, &rect, BG, 150);

        let text = DrawText { hdc, font: self.font };

        // Toolbar.
        let toolbar = RECT { left: 0, top: 0, right: width, bottom: TOOLBAR_H };
        win::blend(hdc, &toolbar, PANEL, 110);
        win::hline(hdc, 0, TOOLBAR_H - 1, width, DIVIDER);

        // Traffic lights.
        for (i, (cx, cy)) in light_centers().iter().enumerate() {
            let color = match i {
                0 => LIGHT_RED,
                1 => LIGHT_YELLOW,
                _ => LIGHT_GREEN,
            };
            win::circle(hdc, *cx, *cy, if self.hover_light == Some(i) { 7 } else { 6 }, color);
        }

        let buttons: [(&str, bool); 3] = [
            ("\u{2190}", self.history.can_back()),
            ("\u{2192}", self.history.can_forward()),
            ("\u{2191}", self.history.current().parent().is_some()),
        ];
        for (i, (label, active)) in buttons.iter().enumerate() {
            let r = RECT {
                left: 88 + i as i32 * BTN_W,
                top: 6,
                right: 88 + i as i32 * BTN_W + BTN_W - 4,
                bottom: 6 + BTN_H,
            };
            ui::toolbar_button(hdc, r, label, self.font, *active, self.hover_button == Some(i));
        }
        let addr = RECT {
            left: 88 + 3 * BTN_W + 8,
            top: 6,
            right: width - 8,
            bottom: 6 + BTN_H,
        };
        win::blend(hdc, &addr, rgb(10, 12, 16), 120);
        let mut inner = addr;
        inner.left += 10;
        let path = self.history.current().display().to_string();
        text.text(&path, &mut inner, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_PATH_ELLIPSIS);

        // Sidebar.
        let sidebar = RECT { left: 0, top: TOOLBAR_H, right: SIDEBAR_W, bottom: height - STATUS_H };
        win::blend(hdc, &sidebar, PANEL, 90);
        win::hline(hdc, SIDEBAR_W - 1, TOOLBAR_H, height - STATUS_H, DIVIDER);

        // Animated selection pill behind the active place.
        if !self.places.is_empty() {
            let y = self.pill.value().round() as i32;
            let pill = RECT { left: 8, top: y, right: SIDEBAR_W - 10, bottom: y + 28 };
            win::blend(hdc, &pill, rgb(0, 120, 170), 150);
        }
        for (i, (label, _)) in self.places.iter().enumerate() {
            let mut r = RECT {
                left: 20,
                top: sidebar_row_y(i),
                right: SIDEBAR_W - 16,
                bottom: sidebar_row_y(i) + 28,
            };
            let color = if self.active_place == Some(i) { rgb(255, 255, 255) } else { TEXT };
            text.text(label, &mut r, color, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }

        // Column header.
        let content_x = SIDEBAR_W;
        let header = RECT { left: content_x, top: TOOLBAR_H, right: width, bottom: TOOLBAR_H + HEADER_H };
        win::blend(hdc, &header, BG, 60);
        let name_end = width - 260;
        let size_end = width - 160;
        let arrow = |key: SortKey, order: SortOrder| -> &'static str {
            if order.key != key {
                ""
            } else if order.descending {
                " \u{25BE}"
            } else {
                " \u{25B4}"
            }
        };
        let mut name_r = RECT { left: content_x + 44, top: TOOLBAR_H, right: name_end, bottom: TOOLBAR_H + HEADER_H };
        text.text(
            &format!("Name{}", arrow(SortKey::Name, self.order)),
            &mut name_r,
            TEXT_DIM,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        let mut size_r = RECT { left: name_end, top: TOOLBAR_H, right: size_end - 12, bottom: TOOLBAR_H + HEADER_H };
        text.text(
            &format!("Size{}", arrow(SortKey::Size, self.order)),
            &mut size_r,
            TEXT_DIM,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
        let mut mod_r = RECT { left: size_end, top: TOOLBAR_H, right: width - 16, bottom: TOOLBAR_H + HEADER_H };
        text.text(
            &format!("Modified{}", arrow(SortKey::Modified, self.order)),
            &mut mod_r,
            TEXT_DIM,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        win::hline(hdc, content_x, TOOLBAR_H + HEADER_H - 1, width, DIVIDER);

        // Rows.
        let list_top = self.list_top();
        let list_bottom = height - STATUS_H;
        let scroll = self.scroll_px();
        let first = (scroll / ROW_H).max(0) as usize;
        let visible = (self.list_height() / ROW_H + 1) as usize;
        for (offset, entry) in self.entries.iter().skip(first).take(visible).enumerate() {
            let index = first + offset;
            let y = list_top + index as i32 * ROW_H - scroll;
            if y + ROW_H > list_bottom {
                break;
            }
            let row = RECT { left: content_x, top: y, right: width, bottom: y + ROW_H };
            if self.selected == Some(index) {
                win::blend(hdc, &row, rgb(0, 120, 170), 170);
            } else if self.hover_row == Some(index) {
                win::blend(hdc, &row, rgb(255, 255, 255), 22);
            } else if index % 2 == 1 {
                win::blend(hdc, &row, ROW_ALT, 120);
            }
            ui::draw_badge(hdc, content_x + 8, y + 4, 20, entry, self.font_bold);
            let mut name = RECT { left: content_x + 36, top: y, right: name_end, bottom: y + ROW_H };
            text.text(&entry.name, &mut name, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            let mut size = RECT { left: name_end, top: y, right: size_end - 12, bottom: y + ROW_H };
            let size_text = if entry.is_dir { "-".to_string() } else { human_size(entry.len) };
            text.text(&size_text, &mut size, TEXT_DIM, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            let mut modified = RECT { left: size_end, top: y, right: width - 16, bottom: y + ROW_H };
            text.text(&format_modified(entry.modified), &mut modified, TEXT_DIM, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        }

        if let Some(err) = &self.error {
            let mut r = RECT { left: content_x + 36, top: list_top + 8, right: width - 16, bottom: list_top + 40 };
            text.text(err, &mut r, rgb(235, 120, 120), DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
        }

        // Status bar.
        let status = RECT { left: 0, top: height - STATUS_H, right: width, bottom: height };
        win::blend(hdc, &status, PANEL, 110);
        win::hline(hdc, 0, height - STATUS_H, width, DIVIDER);
        let dirs = self.entries.iter().filter(|e| e.is_dir).count();
        let files = self.entries.len() - dirs;
        let total: u64 = self.entries.iter().filter(|e| !e.is_dir).map(|e| e.len).sum();
        let mut summary = format!("{} folders, {} files, {}", dirs, files, human_size(total));
        if let Some(i) = self.selected {
            if let Some(e) = self.entries.get(i) {
                summary.push_str("  |  ");
                summary.push_str(&e.name);
            }
        }
        let mut sr = status;
        sr.left = 12;
        text.text(&summary, &mut sr, TEXT_DIM, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
}

fn sidebar_row_y(index: usize) -> i32 {
    TOOLBAR_H + 8 + index as i32 * 30
}

impl Drop for Explorer {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DeleteObject(self.font);
            windows_sys::Win32::Graphics::Gdi::DeleteObject(self.font_bold);
            windows_sys::Win32::Graphics::Gdi::DeleteObject(self.font_small);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam as *const CREATESTRUCTW;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        return win::default_proc(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Explorer;
    if ptr.is_null() {
        return win::default_proc(hwnd, msg, wparam, lparam);
    }
    let ex = &mut *ptr;
    match msg {
        WM_CREATE => {
            ex.attach(hwnd);
            0
        }
        WM_NCCALCSIZE => {
            if wparam != 0 {
                // Keep the frame behaviors (resize, snap) but drop the caption.
                0
            } else {
                win::default_proc(hwnd, msg, wparam, lparam)
            }
        }
        WM_NCHITTEST => {
            let hit = win::default_proc(hwnd, msg, wparam, lparam);
            if hit == HTCLIENT as isize {
                let x = (lparam & 0xffff) as i16 as i32;
                let y = ((lparam >> 16) & 0xffff) as i16 as i32;
                let over_light = light_centers().iter().any(|(cx, cy)| {
                    let (dx, dy) = (x - cx, y - cy);
                    dx * dx + dy * dy <= 8 * 8
                });
                if y < TOOLBAR_H && !over_light && x > 76 {
                    return windows_sys::Win32::UI::WindowsAndMessaging::HTCAPTION as isize;
                }
            }
            hit
        }
        WM_PAINT => {
            win::paint(hwnd, |hdc| ex.paint(hdc));
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            ex.on_click(loword(lparam), hiword(lparam), msg == WM_LBUTTONDBLCLK);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let x = loword(lparam);
            let y = hiword(lparam);
            let light = light_centers()
                .iter()
                .position(|(cx, cy)| {
                    let (dx, dy) = (x - cx, y - cy);
                    dx * dx + dy * dy <= 8 * 8
                });
            let button = if y < TOOLBAR_H && x >= 88 && (x - 88) % BTN_W < BTN_W - 4 {
                let i = ((x - 88) / BTN_W) as usize;
                if i < 3 { Some(i) } else { None }
            } else {
                None
            };
            let row = if y >= ex.list_top() && y < win::client_rect(hwnd).bottom - STATUS_H {
                let offset = ex.scroll_px() + (y - ex.list_top());
                if offset >= 0 {
                    let i = (offset / ROW_H) as usize;
                    if i < ex.entries.len() { Some(i) } else { None }
                } else {
                    None
                }
            } else {
                None
            };
            if light != ex.hover_light || button != ex.hover_button || row != ex.hover_row {
                ex.hover_light = light;
                ex.hover_button = button;
                ex.hover_row = row;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xffff) as i16 as i32;
            let target = ex.scroll_px() - delta / 120 * 3 * ROW_H;
            ex.scroll_to(target);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_KEYDOWN => {
            ex.on_key(wparam as u32);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM {
                if ex.scroll.done() && ex.pill.done() {
                    windows_sys::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, TIMER_ANIM);
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_RBUTTONUP => {
            ex.on_context_menu(loword(lparam), hiword(lparam));
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_SIZE => {
            ex.scroll_to(ex.scroll_px());
            InvalidateRect(hwnd, std::ptr::null(), 0);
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
    let ex = Explorer::new();
    let hwnd = win::create_window(
        CLASS,
        "Explorer",
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        0,
        Place::new(80, 60, 1080, 680),
        std::ptr::null_mut(),
        Box::into_raw(ex) as *mut std::ffi::c_void,
    );
    if hwnd.is_null() {
        return;
    }
    win::message_loop();
}
