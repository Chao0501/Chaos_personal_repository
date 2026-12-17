use std::collections::VecDeque;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::config::{self, Config, SavedState};
use crate::daozai::{self, HostFlag, IslandState};
use crate::hotkey::Hotkey;
use crate::logging;
use crate::win32::*;

pub const MAIN_CLASS: &str = "DaozaiHideHelper.Window";
const SETTINGS_CLASS: &str = "DaozaiHideHelper.Settings";
const MAIN_TITLE: &str = "岛仔隐藏助手";
const SETTINGS_TITLE: &str = "岛仔隐藏助手 · 设置";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const TRAY_CALLBACK_MSG: u32 = WM_APP + 1;
const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 20;
const WM_APP_TOGGLE: u32 = WM_APP + 21;
const TIMER_ID: usize = 1;
const TRAY_UID: u32 = 1;
const HOTKEY_IDS: [i32; 2] = [0x4D48, 0x4D49];

const ID_HOTKEY_EDIT: i32 = 101;
const IDOK: u32 = 1;
const IDCANCEL: u32 = 2;

const MENU_TOGGLE: u32 = 1001;
const MENU_SETTINGS: u32 = 1002;
const MENU_ABOUT: u32 = 1003;
const MENU_EXIT: u32 = 1004;

const COLOR_WINDOW: i32 = 5;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiEvent {
    TrayClick,
    Timer,
    SettingsOk,
    SettingsCancel,
    SettingsClose,
    Quit,
    ShowSettings,
    Toggle,
    TaskbarCreated,
}

fn event_queue() -> &'static Mutex<VecDeque<UiEvent>> {
    static QUEUE: OnceLock<Mutex<VecDeque<UiEvent>>> = OnceLock::new();
    QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn push_event(event: UiEvent) {
    let mut queue = event_queue().lock().unwrap_or_else(|e| e.into_inner());
    if event == UiEvent::Timer && matches!(queue.back(), Some(UiEvent::Timer)) {
        return;
    }
    queue.push_back(event);
}

fn pop_event() -> Option<UiEvent> {
    let mut queue = event_queue().lock().unwrap_or_else(|e| e.into_inner());
    queue.pop_front()
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == TRAY_CALLBACK_MSG {
        let mouse = (lparam as u32) & 0xffff;
        if mouse == WM_LBUTTONUP || mouse == WM_RBUTTONUP || mouse == WM_CONTEXTMENU {
            push_event(UiEvent::TrayClick);
        }
        return 0;
    }
    if msg == WM_APP_SHOW_SETTINGS {
        push_event(UiEvent::ShowSettings);
        return 0;
    }
    if msg == WM_APP_TOGGLE {
        push_event(UiEvent::Toggle);
        return 0;
    }
    if msg == WM_TIMER {
        if wparam == TIMER_ID {
            push_event(UiEvent::Timer);
        }
        return 0;
    }
    let taskbar = TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar != 0 && msg == taskbar {
        push_event(UiEvent::TaskbarCreated);
        return 0;
    }
    if msg == WM_QUERYENDSESSION {
        push_event(UiEvent::Quit);
        return 1;
    }
    if msg == WM_ENDSESSION {
        push_event(UiEvent::Quit);
        return 0;
    }
    match msg {
        WM_CLOSE => {
            push_event(UiEvent::Quit);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COMMAND {
        let id = (wparam & 0xffff) as u32;
        if id == IDOK {
            push_event(UiEvent::SettingsOk);
            return 0;
        }
        if id == IDCANCEL {
            push_event(UiEvent::SettingsCancel);
            return 0;
        }
    }
    if msg == WM_CLOSE {
        push_event(UiEvent::SettingsClose);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

struct InstanceGuard(*mut c_void);

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

enum AcquireError {
    AlreadyRunning,
    Failed(String),
}

fn acquire_instance() -> Result<InstanceGuard, AcquireError> {
    let name = wide("Local\\DaozaiHideHelper.SingleInstance");
    unsafe {
        SetLastError(0);
        let handle = CreateMutexW(null(), 0, name.as_ptr());
        if handle.is_null() {
            return Err(AcquireError::Failed(format!(
                "无法创建单实例标记（错误 {}）。",
                GetLastError()
            )));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return Err(AcquireError::AlreadyRunning);
        }
        Ok(InstanceGuard(handle))
    }
}

fn show_message(owner: HWND, title: &str, text: &str, flags: u32) -> i32 {
    let t = wide(text);
    let c = wide(title);
    unsafe { MessageBoxW(owner, t.as_ptr(), c.as_ptr(), flags) }
}

fn fatal(message: &str) {
    logging::log(&format!("FATAL: {message}"));
    let body = format!("{message}");
    show_message(
        null_mut(),
        "岛仔隐藏助手",
        &body,
        MB_OK | MB_ICONERROR | MB_TOPMOST,
    );
}

fn copy_wide(dst: &mut [u16], text: &str) {
    let src: Vec<u16> = text.encode_utf16().collect();
    let count = src.len().min(dst.len().saturating_sub(1));
    dst[..count].copy_from_slice(&src[..count]);
    dst[count] = 0;
}

fn register_classes(hinst: HINSTANCE, icon: HICON) -> Result<(), String> {
    unsafe {
        let cursor = LoadCursorW(null_mut(), IDC_ARROW as usize as *const u16);
        let background = GetSysColorBrush(COLOR_WINDOW);
        let main_class = wide(MAIN_CLASS);
        let main_wc = WNDCLASSEXW {
            cb_size: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(main_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: icon,
            h_cursor: cursor,
            hbr_background: background,
            lpsz_menu_name: null(),
            lpsz_class_name: main_class.as_ptr(),
            h_icon_sm: icon,
        };
        if RegisterClassExW(&main_wc) == 0 {
            return Err(format!("注册主窗口类失败（错误 {}）", GetLastError()));
        }
        let settings_class = wide(SETTINGS_CLASS);
        let settings_wc = WNDCLASSEXW {
            cb_size: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(settings_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: icon,
            h_cursor: cursor,
            hbr_background: background,
            lpsz_menu_name: null(),
            lpsz_class_name: settings_class.as_ptr(),
            h_icon_sm: icon,
        };
        if RegisterClassExW(&settings_wc) == 0 {
            return Err(format!("注册设置窗口类失败（错误 {}）", GetLastError()));
        }
    }
    Ok(())
}

struct App {
    hwnd: HWND,
    config: Config,
    hotkey_id: i32,
    hidden: bool,
    saved_pet: bool,
    host_hwnd: HWND,
    host_pid: u32,
    host_missing_ticks: u32,
    settings_hwnd: HWND,
    tray_added: bool,
    quit_requested: bool,
    icon: HICON,
}

impl App {
    fn new(hwnd: HWND, config: Config, saved: Option<SavedState>, icon: HICON) -> Self {
        let (hidden, saved_pet) = match saved {
            Some(s) => (s.hidden, s.saved_pet),
            None => (false, false),
        };
        Self {
            hwnd,
            config,
            hotkey_id: 0,
            hidden,
            saved_pet,
            host_hwnd: null_mut(),
            host_pid: 0,
            host_missing_ticks: 0,
            settings_hwnd: null_mut(),
            tray_added: false,
            quit_requested: false,
            icon,
        }
    }

    fn handle_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::TrayClick => self.show_tray_menu(),
            UiEvent::Timer => self.on_timer(),
            UiEvent::ShowSettings => self.open_settings(),
            UiEvent::Toggle => self.handle_hotkey(),
            UiEvent::TaskbarCreated => {
                logging::log("taskbar recreated; re-adding tray icon");
                self.tray_added = false;
                if !self.add_tray_icon() {
                    logging::log("tray icon re-add failed");
                }
            }
            UiEvent::SettingsOk => self.save_settings_from_dialog(),
            UiEvent::SettingsCancel | UiEvent::SettingsClose => self.close_settings(),
            UiEvent::Quit => self.quit_requested = true,
        }
    }

    fn drain_events(&mut self) {
        while let Some(event) = pop_event() {
            self.handle_event(event);
            if self.quit_requested {
                break;
            }
        }
    }

    fn update_tray_tip(&self) {
        if !self.tray_added {
            return;
        }
        let state = if self.hidden {
            "已隐藏 · 细线"
        } else {
            "显示中"
        };
        let tip = format!(
            "岛仔隐藏助手 · {} · {}",
            self.config.hotkey.display(),
            state
        );
        let mut data = NOTIFYICONDATAW::default();
        data.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
        data.h_wnd = self.hwnd;
        data.u_id = TRAY_UID;
        data.u_flags = NIF_TIP;
        copy_wide(&mut data.sz_tip, &tip);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    fn tray_notify(&self, title: &str, body: &str) {
        if !self.tray_added {
            return;
        }
        let mut data = NOTIFYICONDATAW::default();
        data.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
        data.h_wnd = self.hwnd;
        data.u_id = TRAY_UID;
        data.u_flags = NIF_INFO;
        copy_wide(&mut data.sz_info_title, title);
        copy_wide(&mut data.sz_info, body);
        data.dw_info_flags = NIIF_WARNING;
        data.u_timeout_or_version = 10000;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    fn add_tray_icon(&mut self) -> bool {
        let tip = format!("岛仔隐藏助手 · {}", self.config.hotkey.display());
        let mut data = NOTIFYICONDATAW::default();
        data.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
        data.h_wnd = self.hwnd;
        data.u_id = TRAY_UID;
        data.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.u_callback_message = TRAY_CALLBACK_MSG;
        data.h_icon = self.icon;
        copy_wide(&mut data.sz_tip, &tip);
        unsafe {
            let mut ok = Shell_NotifyIconW(NIM_ADD, &data) != 0;
            if !ok {
                ok = Shell_NotifyIconW(NIM_MODIFY, &data) != 0;
            }
            self.tray_added = ok;
            ok
        }
    }

    fn remove_tray_icon(&mut self) {
        if !self.tray_added {
            return;
        }
        let mut data = NOTIFYICONDATAW::default();
        data.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
        data.h_wnd = self.hwnd;
        data.u_id = TRAY_UID;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        }
        self.tray_added = false;
    }

    fn show_about(&self) {
        let text = format!(
            "岛仔隐藏助手 {APP_VERSION}\n\n用 {} 在「显示」和「细线隐藏」之间切换。\n\n它复用岛仔 0.6.77 自己的「极简刘海」细线显示和悬停逻辑；不是官方插件，不能投稿，也可能随岛仔更新失效。\n\n配置文件：\n{}\n\n日志文件：\n{}",
            self.config.hotkey.display(),
            config::config_path().display(),
            config::log_path().display()
        );
        show_message(
            self.hwnd,
            "关于岛仔隐藏助手",
            &text,
            MB_OK | MB_ICONINFORMATION,
        );
    }

    fn show_tray_menu(&mut self) {
        unsafe {
            let previous = GetForegroundWindow();
            let menu = CreatePopupMenu();
            if menu.is_null() {
                logging::log("CreatePopupMenu failed");
                return;
            }
            let toggle_text = if self.hidden {
                format!("显示岛仔\t{}", self.config.hotkey.display())
            } else {
                format!("隐藏为细线\t{}", self.config.hotkey.display())
            };
            append_menu_item(menu, MENU_TOGGLE, &toggle_text);
            append_menu_item(menu, MENU_SETTINGS, "设置快捷键…");
            append_menu_item(menu, MENU_ABOUT, "关于…");
            append_menu_separator(menu);
            append_menu_item(menu, MENU_EXIT, "退出");

            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            let _ = SetForegroundWindow(self.hwnd);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                point.x,
                point.y,
                0,
                self.hwnd,
                null(),
            );
            let _ = PostMessageW(self.hwnd, WM_NULL, 0, 0);
            let _ = DestroyMenu(menu);
            let _ = daozai::restore_foreground(previous);

            match command as u32 {
                MENU_TOGGLE => self.handle_hotkey(),
                MENU_SETTINGS => self.open_settings(),
                MENU_ABOUT => self.show_about(),
                MENU_EXIT => self.quit_requested = true,
                _ => {}
            }
        }
    }

    fn handle_hotkey(&mut self) {
        if self.hidden {
            logging::log("toggle requested: showing island");
            match self.show_island() {
                Ok(()) => {
                    logging::log("show ok");
                    self.update_tray_tip();
                }
                Err(error) => {
                    logging::log(&format!("show failed: {error}"));
                    self.tray_notify("岛仔隐藏助手：显示失败", &error);
                }
            }
        } else {
            logging::log("toggle requested: hiding island");
            match self.hide_island() {
                Ok(()) => {
                    logging::log("hide ok");
                    self.update_tray_tip();
                }
                Err(error) => {
                    logging::log(&format!("hide failed: {error}"));
                    self.tray_notify("岛仔隐藏助手：隐藏失败", &error);
                }
            }
        }
    }

    fn hide_island(&mut self) -> Result<(), String> {
        let main = unsafe { daozai::find_main_window() };
        if main.is_null() {
            return Err("没有找到岛仔主窗口；岛仔是否已经退出？".into());
        }
        if main != self.host_hwnd {
            self.host_hwnd = main;
            self.host_pid = unsafe { daozai::window_pid(main) };
            self.host_missing_ticks = 0;
        }
        let hs = config::read_host_settings().ok_or_else(|| "无法读取岛仔设置文件".to_string())?;
        if hs.minimal {
            return Err("岛仔当前已经开启「极简刘海」，显示和隐藏无法区分。请先在 岛仔 → 设置 → 外观 → 岛体显示 里关闭「极简刘海」，再按一次快捷键重试".into());
        }
        if !hs.island_hotkey_enabled {
            return Err("岛仔的「呼出岛仔」快捷键未开启。请先在 岛仔 → 设置 → 通用 → 快捷键 里开启它，再按一次快捷键重试".into());
        }
        let state = daozai::current_state();
        if state == IslandState::Unknown {
            return Err("无法读取岛仔窗口状态；岛仔是否已经退出？".into());
        }
        let saved_pet = hs.pet;
        config::save_saved_state(&SavedState {
            hidden: true,
            saved_pet,
        })?;
        self.saved_pet = saved_pet;
        self.hidden = true;

        if let Err(error) = self.hide_island_steps() {
            logging::log(&format!("hide step failed: {error}; rolling back"));
            match self.show_island() {
                Ok(()) => Err(error),
                Err(rollback) => Err(format!("{error}；恢复显示也失败：{rollback}")),
            }
        } else {
            Ok(())
        }
    }

    fn hide_island_steps(&mut self) -> Result<(), String> {
        let state = daozai::current_state();
        if state == IslandState::Unknown {
            return Err("读不到岛仔窗口状态".into());
        }
        if state == IslandState::Expanded {
            unsafe { daozai::post_island_hotkey_toggle(self.host_hwnd) };
            if !daozai::wait_for_state(|s| s != IslandState::Expanded, 2500) {
                return Err("已发送「呼出岛仔」信号，但面板还没有收起".into());
            }
        }
        set_host_flag(HostFlag::Minimal, true)?;

        // A pointer already hovering the island may have started an expansion while
        // the menu was operating. Close that once; the host's hotkey path sets its
        // hover lock, so the line stays put until the pointer leaves and re-enters.
        let mut closed_extra = false;
        let deadline = Instant::now() + Duration::from_millis(2500);
        loop {
            match daozai::current_state() {
                IslandState::Minimal => return Ok(()),
                IslandState::Expanded if !closed_extra => {
                    unsafe { daozai::post_island_hotkey_toggle(self.host_hwnd) };
                    closed_extra = true;
                    sleep(Duration::from_millis(180));
                }
                IslandState::Expanded => {
                    if Instant::now() >= deadline {
                        return Err("岛仔已切到极简细线，但面板没有收起".into());
                    }
                    sleep(Duration::from_millis(80));
                }
                _ => {
                    if Instant::now() >= deadline {
                        return Err(format!(
                            "等待岛仔收成细线超时（当前 {}）",
                            daozai::current_state().describe()
                        ));
                    }
                    sleep(Duration::from_millis(80));
                }
            }
        }
    }

    fn show_island(&mut self) -> Result<(), String> {
        if !self.hidden {
            return Ok(());
        }
        let state = daozai::current_state();
        if state == IslandState::Unknown {
            return Err("读不到岛仔窗口状态；岛仔是否已经退出？".into());
        }
        if state == IslandState::Expanded {
            unsafe { daozai::post_island_hotkey_toggle(self.host_hwnd) };
            if !daozai::wait_for_state(|s| s != IslandState::Expanded, 2500) {
                return Err("已发送「呼出岛仔」信号，但面板还没有收起".into());
            }
        }
        set_host_flag(HostFlag::Minimal, false)?;

        // If a hover started while the menu was open, close it once. Usually the host's
        // own hover lock from the hotkey already keeps it collapsed.
        if daozai::current_state() == IslandState::Expanded {
            unsafe { daozai::post_island_hotkey_toggle(self.host_hwnd) };
            let _ = daozai::wait_for_state(|s| s != IslandState::Expanded, 1500);
        }

        if self.saved_pet {
            let hs = config::read_host_settings()
                .ok_or_else(|| "无法读取岛仔设置文件（恢复吉祥物设置前）".to_string())?;
            if !hs.pet {
                set_host_flag(HostFlag::Mascot, true)?;
            }
        }

        // Restoring the foreground to another app can make the host clear its hover lock
        // (foreground_changed), so a hover may begin just after our menu operations finish.
        // Watch for that brief window; if an expansion starts, close it once more so the
        // host's own hotkey path re-arms the lock. This makes "show" stay collapsed while
        // the pointer is still resting on the island.
        for _ in 0..3 {
            let deadline = Instant::now() + Duration::from_millis(1200);
            let mut started_expanding = false;
            while Instant::now() < deadline {
                if daozai::current_state() == IslandState::Expanded {
                    started_expanding = true;
                    break;
                }
                sleep(Duration::from_millis(40));
            }
            if !started_expanding {
                break;
            }
            logging::log("show stabilization: closing a late expansion");
            unsafe { daozai::post_island_hotkey_toggle(self.host_hwnd) };
            let _ = daozai::wait_for_state(|s| s != IslandState::Expanded, 1500);
            sleep(Duration::from_millis(200));
        }

        config::clear_saved_state();
        self.hidden = false;
        self.saved_pet = false;
        Ok(())
    }

    fn on_timer(&mut self) {
        unsafe {
            let current = daozai::find_main_window();
            if current.is_null() {
                if !self.host_hwnd.is_null() {
                    self.host_missing_ticks = self.host_missing_ticks.saturating_add(1);
                    if self.host_missing_ticks < 2 {
                        return;
                    }
                    logging::log("host window disappeared");
                    self.host_missing_ticks = 0;
                    self.host_hwnd = null_mut();
                    self.host_pid = 0;
                    if self.hidden {
                        // Daozai is gone, so it can no longer hold its hidden in-memory state.
                        // Persist the visible defaults now so the next launch starts visible.
                        match config::persist_visible_host_settings(self.saved_pet) {
                            Ok(()) => {
                                logging::log(
                                    "wrote visible defaults to host settings after host exit",
                                );
                                config::clear_saved_state();
                                self.hidden = false;
                                self.saved_pet = false;
                                self.update_tray_tip();
                            }
                            Err(error) => {
                                logging::log(&format!(
                                    "persist visible host settings failed: {error}"
                                ));
                            }
                        }
                    }
                }
                return;
            }
            self.host_missing_ticks = 0;
            let pid = daozai::window_pid(current);
            if current != self.host_hwnd || pid != self.host_pid {
                logging::log("host window changed");
                if self.hidden {
                    logging::log("host restarted while hidden; restoring defaults");
                    match self.show_island() {
                        Ok(()) => {
                            logging::log("restored visible state after host restart");
                            self.host_hwnd = current;
                            self.host_pid = pid;
                            self.update_tray_tip();
                        }
                        Err(error) => {
                            logging::log(&format!("restore after host restart failed: {error}"));
                            // Keep the old/null host handle so the timer retries.
                        }
                    }
                } else {
                    self.host_hwnd = current;
                    self.host_pid = pid;
                }
            }
        }
    }

    fn open_settings(&mut self) {
        unsafe {
            if !self.settings_hwnd.is_null() {
                let _ = ShowWindow(self.settings_hwnd, SW_SHOW);
                let _ = daozai::restore_foreground(self.settings_hwnd);
                if let Some(edit) = non_null(GetDlgItem(self.settings_hwnd, ID_HOTKEY_EDIT)) {
                    let _ = SetFocus(edit);
                }
                return;
            }

            let instance = GetModuleHandleW(null_mut());
            let class = wide(SETTINGS_CLASS);
            let title = wide(SETTINGS_TITLE);
            let width = 468i32;
            let height = 272i32;
            let screen_w = GetSystemMetrics(SM_CXSCREEN).max(640);
            let screen_h = GetSystemMetrics(SM_CYSCREEN).max(480);
            let x = (screen_w - width) / 2;
            let y = (screen_h - height) / 2;

            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                x,
                y,
                width,
                height,
                self.hwnd,
                null_mut(),
                instance,
                null_mut(),
            );
            if hwnd.is_null() {
                logging::log(&format!(
                    "create settings window failed: {}",
                    GetLastError()
                ));
                return;
            }
            self.settings_hwnd = hwnd;

            let font = GetStockObject(DEFAULT_GUI_FONT);
            let client = client_rect(hwnd);
            let inner_w = client.width().max(300);
            let field_x = 20;
            let field_w = inner_w - 40;
            let bottom_y = client.height().saturating_sub(54);

            let label = create_child(
                hwnd,
                instance,
                "STATIC",
                "快捷键（至少包含 Ctrl / Alt / Shift 之一，再加一个键）",
                WS_CHILD | WS_VISIBLE,
                field_x,
                16,
                field_w,
                22,
                0,
                font,
            );
            let edit = create_child(
                hwnd,
                instance,
                "EDIT",
                "",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL,
                field_x,
                44,
                field_w,
                24,
                ID_HOTKEY_EDIT,
                font,
            );
            let hint = create_child(
                hwnd,
                instance,
                "STATIC",
                "格式示例：Ctrl+Alt+H。支持字母、数字、空格和 F1–F12。\r\n修改后立即生效；若组合键已被占用，会提示并保留原快捷键。",
                WS_CHILD | WS_VISIBLE,
                field_x,
                76,
                field_w,
                48,
                0,
                font,
            );
            let save = create_child(
                hwnd,
                instance,
                "BUTTON",
                "保存",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
                inner_w - 198,
                bottom_y,
                82,
                28,
                IDOK as i32,
                font,
            );
            let cancel = create_child(
                hwnd,
                instance,
                "BUTTON",
                "取消",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                inner_w - 106,
                bottom_y,
                82,
                28,
                IDCANCEL as i32,
                font,
            );
            let _ = (label, hint, save, cancel);

            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = UpdateWindow(hwnd);
            let hotkey = wide(&self.config.hotkey.display());
            let _ = SetWindowTextW(edit, hotkey.as_ptr());
            let _ = SendMessageW(edit, 0x00C5, 100, 0); // EM_SETLIMITTEXT
            let _ = daozai::restore_foreground(hwnd);
            let _ = SetFocus(edit);
            let _ = SendMessageW(edit, EM_SETSEL, 0, -1);
            logging::log("settings window opened");
        }
    }

    fn close_settings(&mut self) {
        if !self.settings_hwnd.is_null() {
            let hwnd = self.settings_hwnd;
            self.settings_hwnd = null_mut();
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            logging::log("settings window closed");
        }
    }

    fn save_settings_from_dialog(&mut self) {
        unsafe {
            let settings = self.settings_hwnd;
            if settings.is_null() {
                return;
            }
            let edit = GetDlgItem(settings, ID_HOTKEY_EDIT);
            if edit.is_null() {
                return;
            }
            let text = get_window_text(edit);
            let trimmed = text.trim();
            let Some(new_hotkey) = Hotkey::parse(trimmed) else {
                show_message(
                    settings,
                    "快捷键格式无效",
                    "请输入有效的组合键，例如 Ctrl+Alt+H。\n至少要有 Ctrl、Alt、Shift 之一，再加一个字母、数字、空格或 F1–F12。",
                    MB_OK | MB_ICONWARNING,
                );
                let _ = SetFocus(edit);
                let _ = SendMessageW(edit, EM_SETSEL, 0, -1);
                return;
            };

            if new_hotkey == self.config.hotkey {
                self.close_settings();
                return;
            }

            let old_id = self.hotkey_id;
            let new_id = if old_id == HOTKEY_IDS[0] {
                HOTKEY_IDS[1]
            } else {
                HOTKEY_IDS[0]
            };
            if RegisterHotKey(
                self.hwnd,
                new_id,
                new_hotkey.register_modifiers(),
                new_hotkey.vk(),
            ) == 0
            {
                let error = GetLastError();
                show_message(
                    settings,
                    "无法注册快捷键",
                    &format!(
                        "快捷键 {} 无法注册（错误 {}），可能已被其他程序占用。\n原快捷键 {} 仍然有效。",
                        new_hotkey.display(),
                        error,
                        self.config.hotkey.display()
                    ),
                    MB_OK | MB_ICONWARNING,
                );
                let _ = SetFocus(edit);
                let _ = SendMessageW(edit, EM_SETSEL, 0, -1);
                return;
            }
            if old_id != 0 && UnregisterHotKey(self.hwnd, old_id) == 0 {
                let error = GetLastError();
                let _ = UnregisterHotKey(self.hwnd, new_id);
                show_message(
                    settings,
                    "无法切换快捷键",
                    &format!("无法释放原快捷键（错误 {error}），原设置保持不变。"),
                    MB_OK | MB_ICONWARNING,
                );
                return;
            }
            self.hotkey_id = new_id;
            self.config.hotkey = new_hotkey;
            logging::log(&format!("hotkey changed to {}", new_hotkey.display()));
            if let Err(error) = config::save_config(&self.config) {
                logging::log(&format!("save config failed: {error}"));
                show_message(
                    settings,
                    "配置没有保存",
                    &format!(
                        "新快捷键 {} 已在本次运行中生效，但无法保存配置：\n{error}",
                        new_hotkey.display()
                    ),
                    MB_OK | MB_ICONWARNING,
                );
            }
            self.close_settings();
            self.update_tray_tip();
        }
    }

    fn shutdown(&mut self) {
        logging::log("shutdown begin");
        self.close_settings();
        if self.hidden {
            logging::log("shutdown while hidden: restoring visible state");
            match self.show_island() {
                Ok(()) => logging::log("shutdown restored visible state"),
                Err(error) => {
                    logging::log(&format!("shutdown restore failed: {error}"));
                    if unsafe { daozai::find_main_window() }.is_null() {
                        match config::persist_visible_host_settings(self.saved_pet) {
                            Ok(()) => {
                                logging::log("wrote visible defaults to host settings on shutdown");
                                config::clear_saved_state();
                                self.hidden = false;
                                self.saved_pet = false;
                            }
                            Err(write_error) => logging::log(&format!(
                                "shutdown persist visible host settings failed: {write_error}"
                            )),
                        }
                    }
                }
            }
        }
        unsafe {
            if self.hotkey_id != 0 {
                let _ = UnregisterHotKey(self.hwnd, self.hotkey_id);
                self.hotkey_id = 0;
            }
            let _ = KillTimer(self.hwnd, TIMER_ID);
        }
        self.remove_tray_icon();
        logging::log("shutdown end");
    }
}

fn non_null(hwnd: HWND) -> Option<HWND> {
    if hwnd.is_null() {
        None
    } else {
        Some(hwnd)
    }
}

unsafe fn append_menu_item(menu: HMENU, id: u32, text: &str) {
    let wide_text = wide(text);
    let _ = AppendMenuW(menu, MF_STRING, id as usize, wide_text.as_ptr());
}

unsafe fn append_menu_separator(menu: HMENU) {
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
}

fn client_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    rect
}

unsafe fn create_child(
    parent: HWND,
    instance: HINSTANCE,
    class: &str,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    id: i32,
    font: HGDIOBJ,
) -> HWND {
    let class_w = wide(class);
    let text_w = wide(text);
    let hwnd = CreateWindowExW(
        0,
        class_w.as_ptr(),
        text_w.as_ptr(),
        style,
        x,
        y,
        width,
        height,
        parent,
        id as usize as HMENU,
        instance,
        null_mut(),
    );
    if !hwnd.is_null() && !font.is_null() {
        let _ = SendMessageW(hwnd, WM_SETFONT, font as usize as WPARAM, 1);
    }
    hwnd
}

fn wait_for_host_flag(flag: HostFlag, expected: bool, timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if let Some(settings) = config::read_host_settings() {
            let actual = match flag {
                HostFlag::Minimal => settings.minimal,
                HostFlag::Mascot => settings.pet,
            };
            if actual == expected {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(40));
    }
}

fn set_host_flag(flag: HostFlag, expected: bool) -> Result<(), String> {
    let hs = config::read_host_settings().ok_or_else(|| "无法读取岛仔设置文件".to_string())?;
    let actual = match flag {
        HostFlag::Minimal => hs.minimal,
        HostFlag::Mascot => hs.pet,
    };
    if actual == expected {
        return Ok(());
    }
    unsafe {
        daozai::toggle_host_flag(flag)?;
    }
    if wait_for_host_flag(flag, expected, 2500) {
        Ok(())
    } else {
        let now = config::read_host_settings();
        Err(format!(
            "点击岛仔托盘的「{}」后设置没有变成预期值（现在 {:?}）",
            match flag {
                HostFlag::Minimal => "极简刘海",
                HostFlag::Mascot => "吉祥物",
            },
            now
        ))
    }
}

fn startup_checks(app: &mut App) -> bool {
    unsafe {
        let main = daozai::find_main_window();
        if main.is_null() {
            fatal("请先启动岛仔 0.6.77，再启动本助手。");
            return false;
        }
        app.host_hwnd = main;
        app.host_pid = daozai::window_pid(main);

        if app.hidden {
            logging::log("found leftover hidden state; restoring visible state");
            if let Err(error) = app.show_island() {
                fatal(&format!(
                    "上次运行留下的隐藏状态恢复失败：\n{error}\n\n请确认岛仔 0.6.77 正在运行后再启动本助手。"
                ));
                return false;
            }
        }

        let Some(hs) = config::read_host_settings() else {
            fatal("无法读取岛仔设置文件。请确认岛仔已经正常启动过。");
            return false;
        };
        if hs.minimal {
            fatal("岛仔现在的「极简刘海」是开启的。\n本工具把它当作隐藏态；它开着的时候，“显示”和“隐藏”就没有区别了。\n\n请先在 岛仔 → 设置 → 外观 → 岛体显示 里关闭「极简刘海」，然后重新启动本助手。");
            return false;
        }
        if !hs.island_hotkey_enabled {
            fatal("请先在 岛仔 → 设置 → 通用 → 快捷键 里开启「呼出岛仔」。\n本工具需要用它把正在展开的面板收回去；保持默认的 Ctrl+Shift+F11 即可。\n设置好后重新启动本助手。");
            return false;
        }

        let id = HOTKEY_IDS[0];
        let registered = RegisterHotKey(
            app.hwnd,
            id,
            app.config.hotkey.register_modifiers(),
            app.config.hotkey.vk(),
        );
        if registered == 0 {
            let error = GetLastError();
            fatal(&format!(
                "无法注册全局快捷键 {}（错误 {error}）。\n可能已被其他程序占用。\n\n请把下面文件里的 hotkey= 改成别的组合键，再重新启动本助手：\n{}",
                app.config.hotkey.display(),
                config::config_path().display()
            ));
            return false;
        }
        app.hotkey_id = id;

        if !app.add_tray_icon() {
            fatal("无法添加托盘图标，本助手无法继续。\n请确认 Windows 任务栏/资源管理器正常运行后重试。");
            return false;
        }
        let _ = SetTimer(app.hwnd, TIMER_ID, 500, null());
        logging::log(&format!(
            "startup ok: hotkey={} state={}",
            app.config.hotkey.display(),
            daozai::current_state().describe()
        ));
        true
    }
}

fn message_loop(app: &mut App) {
    let mut msg = MSG::default();
    loop {
        let got = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if got <= 0 {
            break;
        }
        if msg.message == WM_HOTKEY {
            if msg.w_param == app.hotkey_id as usize {
                app.handle_hotkey();
            }
            app.drain_events();
            if app.quit_requested {
                break;
            }
            continue;
        }
        if !app.settings_hwnd.is_null() {
            let handled = unsafe { IsDialogMessageW(app.settings_hwnd, &mut msg) };
            if handled != 0 {
                app.drain_events();
                if app.quit_requested {
                    break;
                }
                continue;
            }
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        app.drain_events();
        if app.quit_requested {
            break;
        }
    }
}

pub fn run() {
    logging::log(&format!(
        "=== island-hide-helper {APP_VERSION} starting ==="
    ));
    let config = config::load_config();
    let saved = config::load_saved_state();
    logging::log(&format!(
        "config: hotkey={} saved_state={:?}",
        config.hotkey.display(),
        saved
    ));

    let _instance = match acquire_instance() {
        Ok(guard) => guard,
        Err(AcquireError::AlreadyRunning) => {
            let class = wide(MAIN_CLASS);
            let existing = unsafe { FindWindowW(class.as_ptr(), null()) };
            if !existing.is_null() {
                unsafe {
                    let _ = PostMessageW(existing, WM_APP_SHOW_SETTINGS, 0, 0);
                }
            }
            return;
        }
        Err(AcquireError::Failed(error)) => {
            fatal(&error);
            return;
        }
    };

    let hinst = unsafe { GetModuleHandleW(null_mut()) };
    let icon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION as usize as *const u16) };
    if let Err(error) = register_classes(hinst, icon) {
        fatal(&error);
        return;
    }
    TASKBAR_CREATED.store(
        unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
        Ordering::Relaxed,
    );

    let class = wide(MAIN_CLASS);
    let title = wide(MAIN_TITLE);
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        fatal(&format!("创建主窗口失败（错误 {}）。", unsafe {
            GetLastError()
        }));
        return;
    }

    let mut app = App::new(hwnd, config, saved, icon);
    if !startup_checks(&mut app) {
        app.shutdown();
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return;
    }
    message_loop(&mut app);
    app.shutdown();
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    logging::log("=== exit ===");
}
