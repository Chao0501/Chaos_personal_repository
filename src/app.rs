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
use crate::shortcut_capture::{self, ShortcutCapture};
use crate::win32::*;

pub const MAIN_CLASS: &str = "quick-island-toggle.Window";
const SETTINGS_CLASS: &str = "quick-island-toggle.Settings";
const MAIN_TITLE: &str = "快捷显隐";
const SETTINGS_TITLE: &str = "快捷显隐 · 设置";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const TRAY_CALLBACK_MSG: u32 = WM_APP + 1;
const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 20;
const WM_APP_TOGGLE: u32 = WM_APP + 21;
const TIMER_ID: usize = 1;
const TRAY_UID: u32 = 1;
const HOTKEY_IDS: [i32; 2] = [0x4D48, 0x4D49];
const APP_ICON_RESOURCE_ID: usize = 1;

const ID_HOTKEY_EDIT: i32 = 101;
const ID_HOTKEY_HINT: i32 = 102;
const IDOK: u32 = 1;
const IDCANCEL: u32 = 2;

const MENU_TOGGLE: u32 = 1001;
const MENU_SETTINGS: u32 = 1002;
const MENU_ABOUT: u32 = 1003;
const MENU_EXIT: u32 = 1004;
const MENU_OPEN_LOG: u32 = 1005;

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

struct ComApartment {
    initialized: bool,
}

impl ComApartment {
    fn init() -> Self {
        let hr = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED) };
        let initialized = hr >= 0;
        logging::log(&format!(
            "CoInitializeEx: hr=0x{:08X} initialized={}",
            hr as u32, initialized
        ));
        Self { initialized }
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

enum AcquireError {
    AlreadyRunning,
    Failed(String),
}

fn acquire_instance() -> Result<InstanceGuard, AcquireError> {
    let name = wide("Local\\quick-island-toggle.SingleInstance");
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

const PROJECT_URL: &str = env!("CARGO_PKG_REPOSITORY");

// Keep the About box silent: Windows plays the SystemAsterisk sound whenever a
// message box is created with an icon (MB_ICONINFORMATION / MB_ICONASTERISK).
const ABOUT_MESSAGE_FLAGS: u32 = MB_YESNO | MB_DEFBUTTON2;

fn about_text(hotkey: &str) -> String {
    format!(
        "快捷显隐 {APP_VERSION}\n\n作者：Chao0501\n版权归 Chao0501 所有（Copyright © 2026 Chao0501，保留所有权利）。\n许可证：MIT License\n\nGitHub 仓库：\n{PROJECT_URL}\n\n点「是」在浏览器中打开 GitHub 仓库，点「否」只关闭本窗口。\n\n它用 {hotkey} 在「显示」和「隐藏」之间切换。一般状态复用岛仔 0.6.77 的「极简刘海」细线显示和悬停逻辑；播放音乐且岛上歌词覆盖极简时，会直接隐藏岛仔窗口。它不是官方插件，不能投稿，也可能随岛仔更新失效。\n\n配置文件：\n{}\n\n日志文件：\n{}（自动轮转，菜单里可打开日志文件夹）",
        config::config_path().display(),
        config::log_path().display()
    )
}

fn fatal(message: &str) {
    logging::log(&format!("FATAL: {message}"));
    let body = format!("{message}");
    show_message(
        null_mut(),
        "快捷显隐",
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

#[derive(Clone, Copy)]
struct AppIcons {
    large: HICON,
    small: HICON,
}

/// Loads the embedded multi-size application icon at the pixel sizes selected by the
/// system DPI. The thread-scoped context is restored before returning so the rest of
/// the process keeps its original (DPI-unaware) layout behaviour.
fn load_app_icons(hinst: HINSTANCE) -> AppIcons {
    unsafe {
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let large_cx = GetSystemMetrics(SM_CXICON);
        let large_cy = GetSystemMetrics(SM_CYICON);
        let small_cx = GetSystemMetrics(SM_CXSMICON);
        let small_cy = GetSystemMetrics(SM_CYSMICON);
        let icon_name = APP_ICON_RESOURCE_ID as *const u16;
        let large = LoadImageW(
            hinst,
            icon_name,
            IMAGE_ICON,
            large_cx,
            large_cy,
            LR_DEFAULTCOLOR,
        );
        let small = LoadImageW(
            hinst,
            icon_name,
            IMAGE_ICON,
            small_cx,
            small_cy,
            LR_DEFAULTCOLOR,
        );
        if !previous.is_null() {
            let _ = SetThreadDpiAwarenessContext(previous);
        }
        if large.is_null() || small.is_null() {
            logging::log(&format!(
                "app icon resource load failed (large={large:?}, small={small:?}); using system fallback"
            ));
            if !large.is_null() {
                let _ = DestroyIcon(large);
            }
            if !small.is_null() {
                let _ = DestroyIcon(small);
            }
            let fallback = LoadIconW(null_mut(), IDI_APPLICATION as usize as *const u16);
            return AppIcons {
                large: fallback,
                small: fallback,
            };
        }
        logging::log(&format!(
            "app icons loaded from resource: large={large_cx}x{large_cy}, small={small_cx}x{small_cy}"
        ));
        AppIcons { large, small }
    }
}

fn register_classes(hinst: HINSTANCE, icons: AppIcons) -> Result<(), String> {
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
            h_icon: icons.large,
            h_cursor: cursor,
            hbr_background: background,
            lpsz_menu_name: null(),
            lpsz_class_name: main_class.as_ptr(),
            h_icon_sm: icons.small,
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
            h_icon: icons.large,
            h_cursor: cursor,
            hbr_background: background,
            lpsz_menu_name: null(),
            lpsz_class_name: settings_class.as_ptr(),
            h_icon_sm: icons.small,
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
    settings_active_last: bool,
    settings_hotkey_suspended: bool,
    shortcut_capture: Option<ShortcutCapture>,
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
            settings_active_last: false,
            settings_hotkey_suspended: false,
            shortcut_capture: None,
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
            "已隐藏"
        } else {
            "显示中"
        };
        let tip = format!("快捷显隐 · {} · {}", self.config.hotkey.display(), state);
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
        let tip = format!("快捷显隐 · {}", self.config.hotkey.display());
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
        let text = about_text(&self.config.hotkey.display());
        let answer = show_message(self.hwnd, "关于快捷显隐", &text, ABOUT_MESSAGE_FLAGS);
        if answer == IDYES {
            unsafe {
                let operation = wide("open");
                let url = wide(PROJECT_URL);
                let result = ShellExecuteW(
                    self.hwnd,
                    operation.as_ptr(),
                    url.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
                let ok = result as isize > 32;
                logging::log(&format!("open project URL: {} ok={}", PROJECT_URL, ok));
                if !ok {
                    show_message(
                        self.hwnd,
                        "打开 GitHub 仓库失败",
                        &format!("无法打开：\n{PROJECT_URL}"),
                        MB_OK | MB_ICONWARNING,
                    );
                }
            }
        }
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
                format!("隐藏岛仔\t{}", self.config.hotkey.display())
            };
            append_menu_item(menu, MENU_TOGGLE, &toggle_text);
            append_menu_item(menu, MENU_SETTINGS, "设置快捷键…");
            append_menu_item(menu, MENU_ABOUT, "关于…");
            append_menu_item(menu, MENU_OPEN_LOG, "打开日志文件夹");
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
                MENU_OPEN_LOG => self.open_log_folder(),
                MENU_EXIT => self.quit_requested = true,
                _ => {}
            }
        }
    }

    fn open_log_folder(&self) {
        let path = config::log_path();
        let Some(parent) = path.parent() else {
            logging::log("open log folder: no log parent path");
            return;
        };
        if let Err(error) = std::fs::create_dir_all(parent) {
            logging::log(&format!(
                "open log folder failed to create directory: {error}"
            ));
            return;
        }
        unsafe {
            let operation = wide("open");
            let directory = wide(&parent.to_string_lossy());
            let result = ShellExecuteW(
                self.hwnd,
                operation.as_ptr(),
                directory.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
            let ok = result as isize > 32;
            logging::log(&format!(
                "open log folder: path={} ok={}",
                parent.display(),
                ok
            ));
            if !ok {
                show_message(
                    self.hwnd,
                    "打开日志文件夹失败",
                    &format!("无法打开：\n{}", parent.display()),
                    MB_OK | MB_ICONWARNING,
                );
            }
        }
    }

    fn handle_hotkey(&mut self) {
        let started = Instant::now();
        let was_hidden = self.hidden;
        logging::log(&format!(
            "toggle requested: {} snapshot {{ {} }} cursor={} foreground=0x{:X}",
            if was_hidden {
                "showing island"
            } else {
                "hiding island"
            },
            host_snapshot(),
            cursor_text(),
            unsafe { GetForegroundWindow() as usize }
        ));
        if was_hidden {
            match self.show_island() {
                Ok(()) => {
                    logging::log(&format!(
                        "show ok; elapsed_ms={} after {{ {} }}",
                        started.elapsed().as_millis(),
                        host_snapshot()
                    ));
                    self.update_tray_tip();
                }
                Err(error) => {
                    logging::log(&format!(
                        "show failed: {error}; elapsed_ms={} after {{ {} }}",
                        started.elapsed().as_millis(),
                        host_snapshot()
                    ));
                    self.tray_notify("快捷显隐：显示失败", &error);
                }
            }
        } else {
            match self.hide_island() {
                Ok(()) => {
                    logging::log(&format!(
                        "hide ok; elapsed_ms={} after {{ {} }}",
                        started.elapsed().as_millis(),
                        host_snapshot()
                    ));
                    self.update_tray_tip();
                }
                Err(error) => {
                    logging::log(&format!(
                        "hide failed: {error}; elapsed_ms={} after {{ {} }}",
                        started.elapsed().as_millis(),
                        host_snapshot()
                    ));
                    self.tray_notify("快捷显隐：隐藏失败", &error);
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

        // Island lyrics take precedence over the minimal line in Daozai 0.6.77. When
        // that override is likely, use a short settle wait and then hide the window
        // itself instead of treating the lyric strip as a timeout.
        let hs_after = config::read_host_settings();
        let lyrics_likely = hs_after
            .as_ref()
            .is_some_and(|s| s.island_lyrics && s.music_page_visible);
        let wait_ms = if lyrics_likely { 350 } else { 2500 };
        let wait_started = Instant::now();
        let deadline = wait_started + Duration::from_millis(wait_ms);
        // Setting minimal makes the host briefly show its panel-sized transition
        // before settling. Do not mistake that for a hover expansion and send the
        // island hotkey (which would toggle the panel back open).
        let transient_until = wait_started + Duration::from_millis(300);
        let mut closed_extra = false;
        loop {
            let state = daozai::current_state();
            if state == IslandState::Minimal {
                logging::log(&format!(
                    "hide: minimal line confirmed after {}ms",
                    wait_started.elapsed().as_millis()
                ));
                return Ok(());
            }
            if state == IslandState::Expanded && !closed_extra && Instant::now() >= transient_until
            {
                logging::log(
                    "hide: still expanded after setting minimal; sending island hotkey once",
                );
                unsafe { daozai::post_island_hotkey_toggle(self.host_hwnd) };
                closed_extra = true;
                sleep(Duration::from_millis(180));
                continue;
            }
            if Instant::now() >= deadline {
                if lyrics_likely {
                    logging::log(&format!(
                        "hide: state={} after {}ms with minimal=1 and island_lyrics=1; using window hide fallback",
                        state.describe(),
                        wait_started.elapsed().as_millis()
                    ));
                    unsafe { daozai::hide_main_window_force()? };
                    logging::log("hide: window hide fallback complete");
                    return Ok(());
                }
                return Err(format!("等待岛仔收成细线超时（当前 {}）", state.describe()));
            }
            sleep(Duration::from_millis(30));
        }
    }

    fn show_island(&mut self) -> Result<(), String> {
        if !self.hidden {
            return Ok(());
        }
        let main = unsafe { daozai::find_main_window() };
        if main.is_null() {
            return Err("没有找到岛仔主窗口；岛仔是否已经退出？".into());
        }
        if self.host_hwnd != main {
            logging::log(&format!(
                "show: host handle changed old=0x{:X} new=0x{:X}",
                self.host_hwnd as usize, main as usize
            ));
            self.host_hwnd = main;
            self.host_pid = unsafe { daozai::window_pid(main) };
        }

        // A lyrics-override hide is done with ShowWindow. Bring the window back without
        // activating it before restoring Daozai flags through its tray menu.
        if unsafe { IsWindowVisible(main) } == 0 {
            logging::log("show: host window is hidden; restoring visibility");
            unsafe { daozai::show_main_window_force()? };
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

        let hs = config::read_host_settings()
            .ok_or_else(|| "无法读取岛仔设置文件（恢复显示设置前）".to_string())?;
        logging::log(&format!(
            "show: flags before restore saved_pet={} minimal={} pet={}",
            self.saved_pet, hs.minimal, hs.pet
        ));

        // set_pet(true) also clears minimal=false in Daozai 0.6.77. When the user had a
        // mascot before hiding, one click on "吉祥物" restores both flags in one menu round.
        if self.saved_pet && !hs.pet {
            set_host_flag(HostFlag::Mascot, true)?;
            logging::log("show: one mascot click restored pet and cleared minimal");
        } else if hs.minimal {
            set_host_flag(HostFlag::Minimal, false)?;
        }

        if let Some(after) = config::read_host_settings() {
            if after.minimal || (self.saved_pet && !after.pet) {
                logging::log(&format!(
                    "show: flags still not final minimal={} pet={}; correcting",
                    after.minimal, after.pet
                ));
                if self.saved_pet && !after.pet {
                    set_host_flag(HostFlag::Mascot, true)?;
                }
                if config::read_host_settings().map_or(true, |s| s.minimal) {
                    set_host_flag(HostFlag::Minimal, false)?;
                }
            }
        }

        // If a hover started while the menu was open, close it once. This is an immediate
        // state check only; the old fixed 1.2 s anti-hover observation loop was removed.
        if daozai::current_state() == IslandState::Expanded {
            logging::log("show: panel already expanded after menu restore; closing once");
            unsafe { daozai::post_island_hotkey_toggle(self.host_hwnd) };
            let _ = daozai::wait_for_state(|s| s != IslandState::Expanded, 1500);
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

    fn refresh_shortcut_capture_ui(&self) {
        let Some(capture) = self.shortcut_capture.as_ref() else {
            return;
        };
        if self.settings_hwnd.is_null() {
            return;
        }
        unsafe {
            if let Some(edit) = non_null(GetDlgItem(self.settings_hwnd, ID_HOTKEY_EDIT)) {
                let text = wide(capture.text());
                let _ = SetWindowTextW(edit, text.as_ptr());
            }
            if let Some(hint) = non_null(GetDlgItem(self.settings_hwnd, ID_HOTKEY_HINT)) {
                let text = wide(capture.hint());
                let _ = SetWindowTextW(hint, text.as_ptr());
            }
        }
    }

    /// Returns true when the key message was consumed by shortcut recording.
    fn handle_shortcut_capture_message(&mut self, msg: &MSG) -> bool {
        if self.settings_hwnd.is_null() || self.shortcut_capture.is_none() {
            return false;
        }
        let edit = unsafe { GetDlgItem(self.settings_hwnd, ID_HOTKEY_EDIT) };
        if edit.is_null() {
            return false;
        }
        let is_down = msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN;
        let is_up = msg.message == WM_KEYUP || msg.message == WM_SYSKEYUP;
        if msg.message == WM_CHAR {
            // The edit is read-only, but swallow characters as well so IME composition
            // cannot put literal text into the recorder field.
            return unsafe { GetFocus() == edit && GetForegroundWindow() == self.settings_hwnd };
        }
        if !is_down && !is_up {
            return false;
        }
        if unsafe { GetFocus() != edit || GetForegroundWindow() != self.settings_hwnd } {
            return false;
        }

        let vk = (msg.w_param & 0xffff) as u16;
        if is_down {
            if vk == VK_ESCAPE as u16 {
                let consumed = self.shortcut_capture.as_mut().unwrap().on_escape();
                if consumed {
                    self.refresh_shortcut_capture_ui();
                }
                return consumed;
            }
            if vk == VK_RETURN as u16 {
                if self.shortcut_capture.as_ref().unwrap().has_keys_down() {
                    self.shortcut_capture.as_mut().unwrap().note_release_first();
                    self.refresh_shortcut_capture_ui();
                    return true;
                }
                return false;
            }
            if vk == VK_TAB as u16 {
                // Tab leaves the edit for another dialog control. Keep a completed
                // combination, but discard an unfinished one just like a focus loss.
                if self.shortcut_capture.as_mut().unwrap().on_focus_lost() {
                    self.refresh_shortcut_capture_ui();
                }
                return false;
            }
            self.shortcut_capture.as_mut().unwrap().on_key_down(vk);
            self.refresh_shortcut_capture_ui();
            return true;
        }

        self.shortcut_capture.as_mut().unwrap().on_key_up(vk);
        self.refresh_shortcut_capture_ui();
        true
    }

    fn after_settings_capture_focus_check(&mut self) {
        if self.settings_hwnd.is_null() || self.shortcut_capture.is_none() {
            return;
        }
        let edit = unsafe { GetDlgItem(self.settings_hwnd, ID_HOTKEY_EDIT) };
        let active = unsafe { GetForegroundWindow() == self.settings_hwnd };
        let was_active = self.settings_active_last;
        self.settings_active_last = active;
        if !active {
            let changed = self.shortcut_capture.as_mut().unwrap().on_focus_lost();
            if changed {
                self.refresh_shortcut_capture_ui();
            }
            return;
        }
        if !was_active {
            // Coming back from another application: restore focus to the recorder so
            // the next key press starts a fresh round without an extra click.
            if !edit.is_null() {
                let _ = unsafe { SetFocus(edit) };
            }
        }
    }

    fn suspend_hotkey_for_settings(&mut self) -> bool {
        if self.settings_hotkey_suspended {
            return true;
        }
        if self.hotkey_id != 0 {
            let id = self.hotkey_id;
            let ok = unsafe { UnregisterHotKey(self.hwnd, id) };
            if ok == 0 {
                let error = unsafe { GetLastError() };
                logging::log(&format!(
                    "settings: failed to suspend global hotkey id={id}: error={error}"
                ));
                return false;
            }
            self.hotkey_id = 0;
            logging::log(&format!(
                "settings: suspended global hotkey id={id} while dialog is open"
            ));
        } else {
            logging::log("settings: no active global hotkey to suspend");
        }
        self.settings_hotkey_suspended = true;
        true
    }

    fn resume_hotkey_after_settings(&mut self) {
        if !self.settings_hotkey_suspended {
            return;
        }
        self.settings_hotkey_suspended = false;
        if self.hotkey_id != 0 {
            return;
        }
        let hotkey = self.config.hotkey;
        let mut last_error = 0u32;
        for id in HOTKEY_IDS {
            let ok =
                unsafe { RegisterHotKey(self.hwnd, id, hotkey.register_modifiers(), hotkey.vk()) };
            if ok != 0 {
                self.hotkey_id = id;
                logging::log(&format!(
                    "settings: restored global hotkey {} id={}",
                    hotkey.display(),
                    id
                ));
                return;
            }
            last_error = unsafe { GetLastError() };
        }
        logging::log(&format!(
            "settings: failed to restore original hotkey {}: error={last_error}",
            hotkey.display()
        ));
        show_message(
            self.hwnd,
            "恢复原快捷键失败",
            &format!(
                "关闭设置窗口时，原快捷键 {} 无法重新注册（错误 {last_error}），可能已被其他程序占用。\n\n请从托盘菜单重新打开「设置快捷键…」设置一个可用组合。",
                hotkey.display()
            ),
            MB_OK | MB_ICONWARNING,
        );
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
            let height = 288i32;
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
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL | ES_READONLY,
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
                shortcut_capture::HINT_READY,
                WS_CHILD | WS_VISIBLE,
                field_x,
                76,
                field_w,
                64,
                ID_HOTKEY_HINT,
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

            self.shortcut_capture = Some(ShortcutCapture::new(self.config.hotkey));
            self.suspend_hotkey_for_settings();
            self.refresh_shortcut_capture_ui();

            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = UpdateWindow(hwnd);
            let _ = SendMessageW(edit, 0x00C5, 100, 0); // EM_SETLIMITTEXT
            let _ = daozai::restore_foreground(hwnd);
            let _ = SetFocus(edit);
            logging::log("settings window opened");
        }
    }

    fn close_settings(&mut self) {
        if !self.settings_hwnd.is_null() {
            let hwnd = self.settings_hwnd;
            self.settings_hwnd = null_mut();
            self.settings_active_last = false;
            self.shortcut_capture = None;
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            logging::log("settings window closed");
        }
        if self.settings_hotkey_suspended {
            self.resume_hotkey_after_settings();
        }
    }

    fn save_settings_from_dialog(&mut self) {
        unsafe {
            let settings = self.settings_hwnd;
            if settings.is_null() {
                return;
            }
            if self
                .shortcut_capture
                .as_ref()
                .is_some_and(|capture| capture.has_keys_down())
            {
                if let Some(capture) = self.shortcut_capture.as_mut() {
                    capture.note_release_first();
                }
                self.refresh_shortcut_capture_ui();
                if let Some(edit) = non_null(GetDlgItem(settings, ID_HOTKEY_EDIT)) {
                    let _ = SetFocus(edit);
                }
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
                    "请先按住有效的组合键，再点「保存」。\n至少要有 Ctrl、Alt、Shift 之一，再加一个字母、数字、空格或 F1–F11。",
                    MB_OK | MB_ICONWARNING,
                );
                let _ = SetFocus(edit);
                return;
            };

            if new_hotkey == self.config.hotkey {
                self.close_settings();
                return;
            }

            if !self.settings_hotkey_suspended && !self.suspend_hotkey_for_settings() {
                show_message(
                    settings,
                    "无法切换快捷键",
                    "无法暂停当前全局快捷键，原设置保持不变，请稍后重试。",
                    MB_OK | MB_ICONWARNING,
                );
                return;
            }
            let new_id = HOTKEY_IDS[0];
            if RegisterHotKey(
                self.hwnd,
                new_id,
                new_hotkey.register_modifiers(),
                new_hotkey.vk(),
            ) == 0
            {
                let error = GetLastError();
                logging::log(&format!(
                    "settings: RegisterHotKey new hotkey {} failed: error={error}",
                    new_hotkey.display()
                ));
                show_message(
                    settings,
                    "无法注册快捷键",
                    &format!(
                        "快捷键 {} 无法注册（错误 {}），可能已被其他程序占用。\n原快捷键 {} 没有被替换；关闭或取消设置窗口后会恢复。",
                        new_hotkey.display(),
                        error,
                        self.config.hotkey.display()
                    ),
                    MB_OK | MB_ICONWARNING,
                );
                let _ = SetFocus(edit);
                return;
            }
            self.hotkey_id = new_id;
            self.settings_hotkey_suspended = false;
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

fn cursor_text() -> String {
    let mut point = POINT::default();
    if unsafe { GetCursorPos(&mut point) } == 0 {
        "unavailable".to_string()
    } else {
        format!("({},{})", point.x, point.y)
    }
}

/// Compact snapshot of the host state, used in the diagnostic log only.
fn host_snapshot() -> String {
    unsafe {
        let main = daozai::find_main_window();
        if main.is_null() {
            return "host=missing".to_string();
        }
        let visible = IsWindowVisible(main) != 0;
        let state = daozai::read_region(main)
            .map(|r| r.state())
            .unwrap_or(IslandState::Unknown);
        let mut out = format!(
            "hwnd=0x{:X} visible={} state={}",
            main as usize,
            visible,
            state.describe()
        );
        let mut rect = RECT::default();
        if GetWindowRect(main, &mut rect) != 0 {
            out.push_str(&format!(
                " rect=({},{})-({},{}) [{}x{}]",
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                rect.width(),
                rect.height()
            ));
        }
        if let Some(region) = daozai::read_region(main) {
            out.push_str(&format!(
                " rgn=({},{})-({},{}) [{}x{}]",
                region.left,
                region.top,
                region.right,
                region.bottom,
                region.width(),
                region.height()
            ));
        } else {
            out.push_str(" rgn=none");
        }
        if let Some(hs) = config::read_host_settings() {
            out.push_str(&format!(
                " minimal={} pet={} island_lyrics={} music_page={} host_hotkey={}",
                hs.minimal,
                hs.pet,
                hs.island_lyrics,
                hs.music_page_visible,
                hs.island_hotkey_enabled
            ));
        } else {
            out.push_str(" settings=unreadable");
        }
        out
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
        sleep(Duration::from_millis(20));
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
    logging::log(&format!(
        "set_host_flag begin: {:?} {} -> {} (minimal={} pet={})",
        flag, actual, expected, hs.minimal, hs.pet
    ));
    let started = Instant::now();
    unsafe {
        daozai::toggle_host_flag(flag)?;
    }
    if wait_for_host_flag(flag, expected, 2500) {
        let after = config::read_host_settings();
        logging::log(&format!(
            "set_host_flag ok: {:?} expected={} elapsed_ms={} now={:?}",
            flag,
            expected,
            started.elapsed().as_millis(),
            after
        ));
        Ok(())
    } else {
        let now = config::read_host_settings();
        logging::log(&format!(
            "set_host_flag failed: {:?} expected={} elapsed_ms={} now={:?}",
            flag,
            expected,
            started.elapsed().as_millis(),
            now
        ));
        Err(format!(
            "通过岛仔托盘菜单切换「{}」后设置没有变成预期值（现在 {:?}）",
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
            if app.handle_shortcut_capture_message(&msg) {
                app.drain_events();
                if app.quit_requested {
                    break;
                }
                continue;
            }
            let handled = unsafe { IsDialogMessageW(app.settings_hwnd, &mut msg) };
            if handled != 0 {
                app.drain_events();
                if app.quit_requested {
                    break;
                }
                app.after_settings_capture_focus_check();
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
        app.after_settings_capture_focus_check();
    }
}

pub fn run() {
    let migrated_dirs = config::migrate_legacy_data_dirs();
    logging::install_panic_hook();
    logging::log(&format!(
        "=== quick-island-toggle {APP_VERSION} starting ==="
    ));
    for note in migrated_dirs {
        logging::log(&format!("data dir migration: {note}"));
    }
    logging::log(&format!(
        "pid={} exe={:?} log={}",
        std::process::id(),
        std::env::current_exe().ok(),
        config::log_path().display()
    ));
    let _com = ComApartment::init();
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
    let icons = load_app_icons(hinst);
    if let Err(error) = register_classes(hinst, icons) {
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

    let mut app = App::new(hwnd, config, saved, icons.small);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_app_icon_resource_supports_all_ico_sizes() {
        let hinst = unsafe { GetModuleHandleW(null_mut()) };
        for (cx, cy) in [
            (16, 16),
            (24, 24),
            (32, 32),
            (48, 48),
            (64, 64),
            (128, 128),
            (256, 256),
        ] {
            let icon = unsafe {
                LoadImageW(
                    hinst,
                    APP_ICON_RESOURCE_ID as *const u16,
                    IMAGE_ICON,
                    cx,
                    cy,
                    LR_DEFAULTCOLOR,
                )
            };
            assert!(!icon.is_null(), "missing embedded icon frame {cx}x{cy}");
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }

    #[test]
    fn about_text_has_author_copyright_and_repo_link() {
        let text = about_text("Ctrl+Alt+H");
        assert!(text.contains("作者：Chao0501"));
        assert!(text.contains("版权归 Chao0501 所有"));
        assert!(text.contains("Copyright © 2026 Chao0501"));
        assert!(text.contains("MIT License"));
        assert!(text.contains("https://github.com/Chao0501/quick-island-toggle"));
        assert!(text.contains("Ctrl+Alt+H"));
        assert!(text.contains("点「是」"));
    }

    #[test]
    fn about_message_does_not_request_an_icon_sound() {
        // Message-box icon flags occupy the low nibble of the second byte; any of
        // them makes Windows play a sound (MB_ICONINFORMATION -> SystemAsterisk).
        assert_eq!(ABOUT_MESSAGE_FLAGS & 0xF0, 0);
        assert_ne!(ABOUT_MESSAGE_FLAGS & MB_YESNO, 0);
        assert_ne!(ABOUT_MESSAGE_FLAGS & MB_DEFBUTTON2, 0);
    }
}
