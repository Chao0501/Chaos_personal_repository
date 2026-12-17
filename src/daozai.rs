use std::ptr::null_mut;
use std::thread::sleep;
use std::time::Duration;

use crate::win32::*;

pub const WM_TRAY_MENU: u32 = WM_APP + 3;
pub const ISLAND_HOTKEY_IDS: [i32; 2] = [0x4440, 0x4441];

// 0.6.77 托盘菜单的前三项：开机启动=2，吉祥物=3，极简刘海=5。
const MENU_CMD_START: u32 = 2;
const MENU_CMD_MASCOT: u32 = 3;
const MENU_CMD_MINIMAL: u32 = 5;

const EXPANDED_MIN_HEIGHT: i32 = 80;
const MINIMAL_MAX_HEIGHT: i32 = 30;

const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;

#[link(name = "user32")]
extern "system" {
    fn mouse_event(dwFlags: u32, dx: u32, dy: u32, dwData: u32, dwExtraInfo: usize);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandState {
    Unknown,
    Normal,
    Expanded,
    Minimal,
}

impl IslandState {
    pub fn describe(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Normal => "normal",
            Self::Expanded => "expanded",
            Self::Minimal => "minimal",
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct RegionInfo {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[allow(dead_code)]
impl RegionInfo {
    pub fn width(&self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    pub fn height(&self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    pub fn state(&self) -> IslandState {
        let h = self.height();
        if h >= EXPANDED_MIN_HEIGHT {
            IslandState::Expanded
        } else if h <= MINIMAL_MAX_HEIGHT {
            IslandState::Minimal
        } else {
            IslandState::Normal
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostFlag {
    Minimal,
    Mascot,
}

impl HostFlag {
    fn index(self) -> usize {
        match self {
            Self::Minimal => 2,
            Self::Mascot => 1,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Minimal => "极简刘海",
            Self::Mascot => "吉祥物",
        }
    }
}

pub unsafe fn find_main_window() -> HWND {
    let class = wide("Window Class");
    let title = wide("岛仔");
    FindWindowW(class.as_ptr(), title.as_ptr())
}

pub unsafe fn find_tray_window() -> HWND {
    let class = wide("DaozaiTray");
    FindWindowW(class.as_ptr(), null_mut())
}

pub unsafe fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    pid
}

pub unsafe fn read_region(hwnd: HWND) -> Option<RegionInfo> {
    if hwnd.is_null() {
        return None;
    }
    let rgn = CreateRectRgn(0, 0, 0, 0);
    if rgn.is_null() {
        return None;
    }
    let got = GetWindowRgn(hwnd, rgn);
    let mut box_rect = RECT::default();
    let code = GetRgnBox(rgn, &mut box_rect);
    let _ = DeleteObject(rgn);
    if got == 0 || code == 0 || box_rect.width() <= 0 || box_rect.height() < 0 {
        return None;
    }
    Some(RegionInfo {
        left: box_rect.left,
        top: box_rect.top,
        right: box_rect.right,
        bottom: box_rect.bottom,
    })
}

pub fn current_state() -> IslandState {
    unsafe {
        let hwnd = find_main_window();
        if hwnd.is_null() {
            return IslandState::Unknown;
        }
        read_region(hwnd)
            .map(|r| r.state())
            .unwrap_or(IslandState::Unknown)
    }
}

pub fn wait_for_state<F: Fn(IslandState) -> bool>(predicate: F, timeout_ms: u64) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if predicate(current_state()) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(50));
    }
}

struct MenuSearch {
    pid: u32,
    hwnd: HWND,
}

unsafe extern "system" fn find_menu_callback(hwnd: HWND, lparam: LPARAM) -> i32 {
    let search = &mut *(lparam as *mut MenuSearch);
    if IsWindowVisible(hwnd) != 0 && get_class_name(hwnd) == "#32768" {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if search.pid == 0 || pid == search.pid {
            search.hwnd = hwnd;
            return 0;
        }
    }
    1
}

pub unsafe fn find_visible_menu(pid: u32) -> Option<HWND> {
    let mut search = MenuSearch {
        pid,
        hwnd: null_mut(),
    };
    let _ = EnumWindows(find_menu_callback, &mut search as *mut _ as LPARAM);
    if search.hwnd.is_null() {
        None
    } else {
        Some(search.hwnd)
    }
}

unsafe fn post_menu_key(menu: HWND, vk: u32) {
    let _ = PostMessageW(menu, WM_KEYDOWN, vk as WPARAM, 1);
    sleep(Duration::from_millis(60));
    let _ = PostMessageW(menu, WM_KEYUP, vk as WPARAM, 0xC0000001u32 as isize);
}

unsafe fn cancel_menu(menu: HWND) {
    if !menu.is_null() {
        let _ = post_menu_key(menu, VK_ESCAPE);
        sleep(Duration::from_millis(150));
    }
}

pub unsafe fn restore_foreground(target: HWND) -> bool {
    if target.is_null() {
        return false;
    }
    if SetForegroundWindow(target) != 0 && GetForegroundWindow() == target {
        return true;
    }
    let fg = GetForegroundWindow();
    let mut dummy = 0u32;
    let cur = GetCurrentThreadId();
    let tf = GetWindowThreadProcessId(fg, &mut dummy);
    let th = GetWindowThreadProcessId(target, &mut dummy);
    let _ = AttachThreadInput(cur, tf, 1);
    if th != tf {
        let _ = AttachThreadInput(cur, th, 1);
    }
    let _ = SetForegroundWindow(target);
    if th != tf {
        let _ = AttachThreadInput(cur, th, 0);
    }
    let _ = AttachThreadInput(cur, tf, 0);
    if GetForegroundWindow() == target {
        return true;
    }
    SwitchToThisWindow(target, 1);
    sleep(Duration::from_millis(150));
    GetForegroundWindow() == target
}

/// Send the same WM_HOTKEY that the host's own registered "呼出岛仔" shortcut posts.
/// The host keeps one of two ids in a static; posting both is safe: only the active id is handled.
pub unsafe fn post_island_hotkey_toggle(hwnd: HWND) {
    for id in ISLAND_HOTKEY_IDS {
        let _ = PostMessageW(hwnd, WM_HOTKEY, id as WPARAM, 0);
    }
}

/// Select "极简刘海" or "吉祥物" from Daozai's own tray menu.
/// The host's menu is a native popup menu (TrackPopupMenu with TPM_RETURNCMD), so a menu
/// item is chosen by a real mouse click after moving the pointer to its item rectangle.
/// Pointer and foreground window are restored afterwards on every path.
pub unsafe fn toggle_host_flag(flag: HostFlag) -> Result<(), String> {
    let main = find_main_window();
    if main.is_null() {
        return Err("没有找到岛仔主窗口".into());
    }
    let host_pid = window_pid(main);

    let mut cursor_before = POINT::default();
    let _ = GetCursorPos(&mut cursor_before);
    let previous_foreground = GetForegroundWindow();

    let result = toggle_host_flag_inner(host_pid, flag);

    let _ = SetCursorPos(cursor_before.x, cursor_before.y);
    sleep(Duration::from_millis(60));
    let _ = restore_foreground(previous_foreground);
    sleep(Duration::from_millis(80));
    result
}

unsafe fn toggle_host_flag_inner(host_pid: u32, flag: HostFlag) -> Result<(), String> {
    if find_visible_menu(host_pid).is_some() {
        return Err("岛仔的托盘菜单当前正打开，请先关闭它再按快捷键".into());
    }

    let tray = find_tray_window();
    if tray.is_null() {
        return Err("没有找到岛仔托盘窗口".into());
    }

    let mut menu = null_mut();
    for attempt in 1..=3 {
        if PostMessageW(tray, WM_TRAY_MENU, 200usize as WPARAM, 500isize as LPARAM) == 0 {
            return Err("无法向岛仔托盘发送菜单请求".into());
        }
        let deadline = std::time::Instant::now() + Duration::from_millis(3000);
        while std::time::Instant::now() < deadline {
            if let Some(found) = find_visible_menu(host_pid) {
                menu = found;
                break;
            }
            sleep(Duration::from_millis(50));
        }
        if !menu.is_null() {
            break;
        }
        if attempt < 3 {
            sleep(Duration::from_millis(400));
        }
    }
    if menu.is_null() {
        return Err(format!("无法打开岛仔托盘菜单（{} 未出现）", flag.name()));
    }

    // From here on, always try to close the menu if something goes wrong.
    let hmenu = SendMessageW(menu, MN_GETHMENU, 0, 0) as HMENU;
    if hmenu.is_null() {
        cancel_menu(menu);
        return Err("无法读取岛仔托盘菜单句柄".into());
    }
    let count = GetMenuItemCount(hmenu);
    let ids = if count >= 3 {
        [
            GetMenuItemID(hmenu, 0),
            GetMenuItemID(hmenu, 1),
            GetMenuItemID(hmenu, 2),
        ]
    } else {
        [0, 0, 0]
    };
    if count < 3 || ids != [MENU_CMD_START, MENU_CMD_MASCOT, MENU_CMD_MINIMAL] {
        cancel_menu(menu);
        return Err(format!(
            "岛仔托盘菜单与本工具适配的 0.6.77 不一致（数量 {count}，前三项 ID {ids:?}），已取消操作"
        ));
    }

    let index = flag.index();
    let mut item_rect = RECT::default();
    if GetMenuItemRect(menu, hmenu, index as u32, &mut item_rect) == 0 {
        cancel_menu(menu);
        return Err(format!("无法定位托盘菜单项「{}」", flag.name()));
    }
    let cx = (item_rect.left + item_rect.right) / 2;
    let cy = (item_rect.top + item_rect.bottom) / 2;

    // Move to the item, click, then wait for TrackPopupMenu to return.
    if SetCursorPos(cx, cy) == 0 {
        cancel_menu(menu);
        return Err("无法移动鼠标到托盘菜单项".into());
    }
    sleep(Duration::from_millis(120));
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    sleep(Duration::from_millis(90));
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);

    let deadline = std::time::Instant::now() + Duration::from_millis(3000);
    while std::time::Instant::now() < deadline {
        if find_visible_menu(host_pid).is_none() {
            sleep(Duration::from_millis(100));
            return Ok(());
        }
        sleep(Duration::from_millis(50));
    }
    if let Some(still) = find_visible_menu(host_pid) {
        cancel_menu(still);
    }
    Err(format!("点击托盘菜单项「{}」后菜单没有关闭", flag.name()))
}
