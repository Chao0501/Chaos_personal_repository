use std::ffi::c_void;
use std::ptr::null_mut;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::logging;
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

// IAccessible derives from IDispatch. Vtable slots on Windows x64:
// IUnknown 0..2, IDispatch 3..6, get_accParent 7, get_accChildCount 8,
// ... accDoDefaultAction 25. Keep these in sync with oleacc.h.
const IACCESSIBLE_RELEASE: usize = 2;
const IACCESSIBLE_GET_ACC_CHILDCOUNT: usize = 8;
const IACCESSIBLE_ACC_DODEFAULTACTION: usize = 25;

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

/// Directly hide Daozai's main window (plus any visible layered display surface).
/// Used only when Island lyrics override the thin-line minimal layout.
pub unsafe fn hide_main_window_force() -> Result<(), String> {
    let main = find_main_window();
    if main.is_null() {
        return Err("没有找到岛仔主窗口".into());
    }
    if IsWindowVisible(main) == 0 {
        logging::log("window hide: main window was already not visible");
        return Ok(());
    }
    let pid = window_pid(main);
    let started = Instant::now();
    let _ = ShowWindow(main, SW_HIDE);

    // The layered presentation is normally hidden by the host when its owner is hidden.
    // Hide any visible surface ourselves as well so no stale frame remains during the gap.
    let mut search = LayerSearch {
        pid,
        visible: 0,
        hidden: 0,
    };
    let _ = EnumWindows(hide_layered_callback, &mut search as *mut _ as LPARAM);

    let deadline = Instant::now() + Duration::from_millis(500);
    while IsWindowVisible(main) != 0 && Instant::now() < deadline {
        sleep(Duration::from_millis(10));
    }
    let still_visible = IsWindowVisible(main) != 0;
    logging::log(&format!(
        "window hide: ShowWindow(SW_HIDE) main=0x{:X} visible_after={} layered_visible_before={} layered_hidden={} elapsed_ms={}",
        main as usize,
        still_visible,
        search.visible,
        search.hidden,
        started.elapsed().as_millis()
    ));
    if still_visible {
        return Err("调用 ShowWindow(SW_HIDE) 后岛仔主窗口仍然可见".into());
    }
    Ok(())
}

/// Show the main window without activating it. The host's layered display follows its
/// owner's visibility on the next frame.
pub unsafe fn show_main_window_force() -> Result<(), String> {
    let main = find_main_window();
    if main.is_null() {
        return Err("没有找到岛仔主窗口".into());
    }
    if IsWindowVisible(main) != 0 {
        return Ok(());
    }
    let started = Instant::now();
    let _ = ShowWindow(main, SW_SHOWNOACTIVATE);
    let deadline = Instant::now() + Duration::from_millis(500);
    while IsWindowVisible(main) == 0 && Instant::now() < deadline {
        sleep(Duration::from_millis(10));
    }
    let visible = IsWindowVisible(main) != 0;
    logging::log(&format!(
        "window show: ShowWindow(SW_SHOWNOACTIVATE) main=0x{:X} visible_after={} elapsed_ms={}",
        main as usize,
        visible,
        started.elapsed().as_millis()
    ));
    if !visible {
        return Err("恢复岛仔窗口后它仍然不可见".into());
    }
    Ok(())
}

struct LayerSearch {
    pid: u32,
    visible: usize,
    hidden: usize,
}

unsafe extern "system" fn hide_layered_callback(hwnd: HWND, lparam: LPARAM) -> i32 {
    let search = &mut *(lparam as *mut LayerSearch);
    if get_class_name(hwnd) == "DaozaiLayeredDisplay" && IsWindowVisible(hwnd) != 0 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == search.pid {
            search.visible += 1;
            let _ = ShowWindow(hwnd, SW_HIDE);
            search.hidden += 1;
        }
    }
    1
}

// The Windows x64 C ABI passes this 24-byte VARIANT by reference. Defining the tail as
// two 64-bit words keeps the layout identical to the Windows SDK VARIANT.
#[repr(C)]
#[derive(Clone, Copy)]
struct Variant {
    vt: u16,
    reserved1: u16,
    reserved2: u16,
    reserved3: u16,
    data: [u64; 2],
}

impl Variant {
    fn child(child_index: usize) -> Self {
        Self {
            vt: 3, // VT_I4
            reserved1: 0,
            reserved2: 0,
            reserved3: 0,
            data: [child_index as u64, 0],
        }
    }
}

struct AccessibleObject(*mut c_void);

impl Drop for AccessibleObject {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    ia_vtable_fn(self.0, IACCESSIBLE_RELEASE);
                let _ = release(self.0);
            }
        }
    }
}

unsafe fn ia_vtable_fn<T: Copy>(this: *mut c_void, index: usize) -> T {
    let vtbl = *(this as *const *const *const c_void);
    let slot = *vtbl.add(index);
    std::mem::transmute_copy(&slot)
}

fn iid_iaccessible() -> GUID {
    GUID {
        data1: 0x618736E0,
        data2: 0x3C3D,
        data3: 0x11CF,
        data4: [0x81, 0x0C, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
    }
}

/// Ask the menu item's MSAA accessible object to perform its default action. This triggers
/// the same ToggleMinimal / TogglePet event as a mouse click without moving the cursor.
unsafe fn activate_menu_item_msaa(menu: HWND, child_index: usize) -> Result<(), String> {
    let mut acc: *mut c_void = null_mut();
    let iid = iid_iaccessible();
    let hr = AccessibleObjectFromWindow(menu, OBJID_CLIENT, &iid, &mut acc);
    if hr < 0 || acc.is_null() {
        return Err(format!("AccessibleObjectFromWindow hr=0x{:08X}", hr as u32));
    }
    let _guard = AccessibleObject(acc);

    let child_count_fn: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT =
        ia_vtable_fn(acc, IACCESSIBLE_GET_ACC_CHILDCOUNT);
    let mut child_count = 0i32;
    let hr = child_count_fn(acc, &mut child_count);
    if hr < 0 {
        return Err(format!(
            "IAccessible::get_accChildCount hr=0x{:08X}",
            hr as u32
        ));
    }
    logging::log(&format!(
        "msaa: child_count={} target_child={}",
        child_count, child_index
    ));
    if child_count < child_index as i32 {
        return Err(format!(
            "MSAA target child {child_index} out of range (childCount={child_count})"
        ));
    }

    let action: unsafe extern "system" fn(*mut c_void, *const Variant) -> HRESULT =
        ia_vtable_fn(acc, IACCESSIBLE_ACC_DODEFAULTACTION);
    let child = Variant::child(child_index);
    let started = Instant::now();
    let hr = action(acc, &child);
    logging::log(&format!(
        "msaa: accDoDefaultAction(child={}) hr=0x{:08X} elapsed_ms={}",
        child_index,
        hr as u32,
        started.elapsed().as_millis()
    ));
    drop(_guard);
    if hr < 0 {
        return Err(format!(
            "IAccessible::accDoDefaultAction hr=0x{:08X}",
            hr as u32
        ));
    }
    Ok(())
}

unsafe fn wait_for_menu_closed(host_pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if find_visible_menu(host_pid).is_none() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(10));
    }
}

// Fallback only: the original real-pointer click. Kept for machines where MSAA is unavailable.
unsafe fn click_menu_item_with_mouse(
    menu: HWND,
    hmenu: HMENU,
    index: usize,
    host_pid: u32,
    flag: HostFlag,
) -> Result<(), String> {
    let started = Instant::now();
    let mut item_rect = RECT::default();
    if GetMenuItemRect(menu, hmenu, index as u32, &mut item_rect) == 0 {
        cancel_menu(menu);
        return Err(format!("无法定位托盘菜单项「{}」", flag.name()));
    }
    let cx = (item_rect.left + item_rect.right) / 2;
    let cy = (item_rect.top + item_rect.bottom) / 2;
    let mut cursor_before = POINT::default();
    let had_cursor = GetCursorPos(&mut cursor_before) != 0;

    let mut result = if SetCursorPos(cx, cy) == 0 {
        cancel_menu(menu);
        Err("无法移动鼠标到托盘菜单项".into())
    } else {
        sleep(Duration::from_millis(120));
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        sleep(Duration::from_millis(90));
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        if wait_for_menu_closed(host_pid, Duration::from_millis(3000)) {
            Ok(())
        } else {
            if let Some(still) = find_visible_menu(host_pid) {
                cancel_menu(still);
            }
            Err(format!("点击托盘菜单项「{}」后菜单没有关闭", flag.name()))
        }
    };

    if had_cursor {
        let _ = SetCursorPos(cursor_before.x, cursor_before.y);
        sleep(Duration::from_millis(30));
    }
    logging::log(&format!(
        "mouse fallback: flag={} index={} center=({},{}) result_ok={} elapsed_ms={}",
        flag.name(),
        index,
        cx,
        cy,
        result.is_ok(),
        started.elapsed().as_millis()
    ));
    result = result.map_err(|error| format!("{error}（MSAA 不可用后的鼠标回退也失败）"));
    result
}

/// Select "极简刘海" or "吉祥物" from Daozai's own tray menu.
/// The menu still opens through WM_TRAY_MENU, but the item is invoked through its MSAA
/// default action (accDoDefaultAction), so the real cursor is never moved. The old
/// pointer-click path remains as a fallback if accessibility is unavailable.
pub unsafe fn toggle_host_flag(flag: HostFlag) -> Result<(), String> {
    let main = find_main_window();
    if main.is_null() {
        return Err("没有找到岛仔主窗口".into());
    }
    let host_pid = window_pid(main);
    let previous_foreground = GetForegroundWindow();
    let mut cursor_before = POINT::default();
    let had_cursor = GetCursorPos(&mut cursor_before) != 0;
    logging::log(&format!(
        "menu toggle begin: flag={} prev_fg=0x{:X} cursor=({},{})",
        flag.name(),
        previous_foreground as usize,
        cursor_before.x,
        cursor_before.y
    ));
    let started = Instant::now();

    let result = toggle_host_flag_inner(host_pid, flag);

    // Opening the popup temporarily makes the hidden tray window foreground. Give the
    // host a moment to finish, then put the user's previous foreground window back.
    if !previous_foreground.is_null() {
        let settle = Instant::now();
        while GetForegroundWindow() == previous_foreground
            && settle.elapsed() < Duration::from_millis(20)
        {
            sleep(Duration::from_millis(5));
        }
        let foreground_at_end = GetForegroundWindow();
        if foreground_at_end != previous_foreground {
            let restore_started = Instant::now();
            let restored = restore_foreground(previous_foreground);
            logging::log(&format!(
                "menu toggle foreground: changed_to=0x{:X}; restore_ok={} took_ms={} now=0x{:X}",
                foreground_at_end as usize,
                restored,
                restore_started.elapsed().as_millis(),
                GetForegroundWindow() as usize
            ));
        } else {
            logging::log("menu toggle foreground: unchanged");
        }
    }

    let mut cursor_after = POINT::default();
    let _ = GetCursorPos(&mut cursor_after);
    logging::log(&format!(
        "menu toggle end: flag={} ok={} elapsed_ms={} cursor=({},{}) cursor_unchanged={}",
        flag.name(),
        result.is_ok(),
        started.elapsed().as_millis(),
        cursor_after.x,
        cursor_after.y,
        !had_cursor || (cursor_after.x == cursor_before.x && cursor_after.y == cursor_before.y)
    ));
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
    let opened_at = Instant::now();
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
            sleep(Duration::from_millis(10));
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
    logging::log(&format!(
        "menu opened: flag={} hwnd=0x{:X} wait_ms={}",
        flag.name(),
        menu as usize,
        opened_at.elapsed().as_millis()
    ));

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
    logging::log(&format!("menu validated: count={count} ids={ids:?}"));
    if count < 3 || ids != [MENU_CMD_START, MENU_CMD_MASCOT, MENU_CMD_MINIMAL] {
        cancel_menu(menu);
        return Err(format!(
            "岛仔托盘菜单与本工具适配的 0.6.77 不一致（数量 {count}，前三项 ID {ids:?}），已取消操作"
        ));
    }

    let index = flag.index();
    let child_index = index + 1; // MSAA includes separators as children; menu position 2 is child 3.
    let action_started = Instant::now();
    match activate_menu_item_msaa(menu, child_index) {
        Ok(()) => {
            if !wait_for_menu_closed(host_pid, Duration::from_millis(1500)) {
                if let Some(still) = find_visible_menu(host_pid) {
                    cancel_menu(still);
                }
                return Err(format!(
                    "MSAA 已执行托盘菜单项「{}」，但菜单没有关闭",
                    flag.name()
                ));
            }
            logging::log(&format!(
                "menu action: msaa flag={} child={} ok elapsed_ms={}",
                flag.name(),
                child_index,
                action_started.elapsed().as_millis()
            ));
            Ok(())
        }
        Err(msaa_error) => {
            logging::log(&format!(
                "menu action: msaa failed flag={} reason={}; trying real-mouse fallback",
                flag.name(),
                msaa_error
            ));
            if find_visible_menu(host_pid).is_none() {
                return Err(format!("{msaa_error}；菜单已消失，无法使用鼠标回退"));
            }
            click_menu_item_with_mouse(menu, hmenu, index, host_pid, flag)
        }
    }
}
