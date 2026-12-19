use std::fs;
use std::path::{Path, PathBuf};

use crate::hotkey::Hotkey;

pub const APP_DIR_NAME: &str = "quick-island-toggle";
const LEGACY_APP_DIR_NAME: &str = "DaozaiHideHelper";
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+H";

#[derive(Clone, Debug)]
pub struct Config {
    pub hotkey: Hotkey,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::parse(DEFAULT_HOTKEY).expect("default hotkey is valid"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SavedState {
    pub hidden: bool,
    pub saved_pet: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HostSettings {
    pub minimal: bool,
    pub pet: bool,
    pub island_hotkey_enabled: bool,
    pub island_lyrics: bool,
    pub music_page_visible: bool,
}

pub fn app_data_dir() -> PathBuf {
    base_dir("APPDATA")
}

pub fn local_app_data_dir() -> PathBuf {
    base_dir("LOCALAPPDATA")
}

/// One-time move of the `%APPDATA%` / `%LOCALAPPDATA%` folders left by the old
/// project name. Returns messages for the startup log; empty when there is nothing to do.
pub fn migrate_legacy_data_dirs() -> Vec<String> {
    let mut notes = Vec::new();
    for env_name in ["APPDATA", "LOCALAPPDATA"] {
        let Some(root) = std::env::var_os(env_name) else {
            continue;
        };
        if let Some(note) = migrate_legacy_root(Path::new(&root)) {
            notes.push(format!("{env_name}: {note}"));
        }
    }
    notes
}

fn migrate_legacy_root(root: &Path) -> Option<String> {
    let old = root.join(LEGACY_APP_DIR_NAME);
    let new = root.join(APP_DIR_NAME);
    if !old.is_dir() || new.exists() {
        return None;
    }
    match fs::rename(&old, &new) {
        Ok(()) => Some(format!("{} -> {}", old.display(), new.display())),
        Err(error) => Some(format!(
            "rename {} -> {} failed: {error}",
            old.display(),
            new.display()
        )),
    }
}

fn base_dir(env_name: &str) -> PathBuf {
    match std::env::var_os(env_name) {
        Some(root) => PathBuf::from(root).join(APP_DIR_NAME),
        None => PathBuf::from(".").join(APP_DIR_NAME),
    }
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.ini")
}

pub fn state_path() -> PathBuf {
    app_data_dir().join("state.ini")
}

pub fn log_path() -> PathBuf {
    local_app_data_dir().join("helper.log")
}

pub fn host_settings_path() -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(root) => PathBuf::from(root).join("Daozai").join("settings.txt"),
        None => PathBuf::from(".").join("Daozai").join("settings.txt"),
    }
}

fn ensure_parent(path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("创建目录失败 {}: {e}", parent.display()))?;
    }
    Ok(())
}

pub fn load_config() -> Config {
    let text = match fs::read_to_string(config_path()) {
        Ok(text) => text,
        Err(_) => return Config::default(),
    };
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "hotkey" {
            if let Some(hotkey) = Hotkey::parse(value.trim()) {
                return Config { hotkey };
            }
        }
    }
    Config::default()
}

pub fn save_config(config: &Config) -> Result<(), String> {
    let path = config_path();
    ensure_parent(&path)?;
    let body = format!("hotkey={}\n", config.hotkey.display());
    fs::write(&path, body).map_err(|e| format!("写入配置失败 {}: {e}", path.display()))
}

pub fn load_saved_state() -> Option<SavedState> {
    let text = fs::read_to_string(state_path()).ok()?;
    let mut state = SavedState::default();
    let mut any_hidden = false;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "hidden" => any_hidden = value.trim() == "1",
            "saved_pet" => state.saved_pet = value.trim() == "1",
            _ => {}
        }
    }
    if any_hidden {
        state.hidden = true;
        Some(state)
    } else {
        None
    }
}

pub fn save_saved_state(state: &SavedState) -> Result<(), String> {
    let path = state_path();
    ensure_parent(&path)?;
    let body = format!(
        "hidden={}\nsaved_pet={}\n",
        if state.hidden { 1 } else { 0 },
        if state.saved_pet { 1 } else { 0 }
    );
    fs::write(&path, body).map_err(|e| format!("写入状态失败 {}: {e}", path.display()))
}

pub fn clear_saved_state() {
    let _ = fs::remove_file(state_path());
}

/// Rewrite the two settings that our hidden mode changes back to their visible defaults.
/// Only call this while Daozai is not running (or is shutting down): a running Daozai keeps
/// its own in-memory copy and would write it again.
pub fn persist_visible_host_settings(saved_pet: bool) -> Result<(), String> {
    let path = host_settings_path();
    let bytes = fs::read(&path).map_err(|e| format!("读取岛仔设置失败 {}: {e}", path.display()))?;
    let text =
        String::from_utf8(bytes).map_err(|_| "岛仔设置文件不是 UTF-8，未改动".to_string())?;
    let out = rewrite_host_settings_text(&text, saved_pet);
    let tmp = path.with_extension("txt.tmp");
    fs::write(&tmp, &out).map_err(|e| format!("写入临时设置失败 {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("替换岛仔设置失败 {}: {e}", path.display())
    })
}

fn rewrite_host_settings_text(text: &str, saved_pet: bool) -> String {
    let had_trailing_newline = text.ends_with('\n');
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    if had_trailing_newline {
        lines.pop();
    }
    let mut saw_minimal = false;
    let mut saw_pet = false;
    for line in lines.iter_mut() {
        let had_cr = line.ends_with('\r');
        let body = if had_cr {
            &line[..line.len() - 1]
        } else {
            line.as_str()
        };
        let suffix = if had_cr { "\r" } else { "" };
        if body.starts_with("minimal=") {
            *line = format!("minimal=0{suffix}");
            saw_minimal = true;
        } else if body.starts_with("pet=") {
            *line = format!("pet={}{suffix}", if saved_pet { 1 } else { 0 });
            saw_pet = true;
        }
    }
    if !saw_minimal {
        lines.push("minimal=0".into());
    }
    if !saw_pet {
        lines.push(format!("pet={}", if saved_pet { 1 } else { 0 }));
    }
    let mut out = lines.join("\n");
    if had_trailing_newline {
        out.push('\n');
    }
    out
}

pub fn read_host_settings() -> Option<HostSettings> {
    let bytes = fs::read(host_settings_path()).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(parse_host_settings(&text))
}

fn parse_host_settings(text: &str) -> HostSettings {
    let mut settings = HostSettings::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let on = value.trim() == "1";
        match key.trim() {
            "minimal" => settings.minimal = on,
            "pet" => settings.pet = on,
            "island_hotkey_enabled" => settings.island_hotkey_enabled = on,
            "island_lyrics" => settings.island_lyrics = on,
            "visible_pages" => {
                settings.music_page_visible = value.trim().chars().next() == Some('1')
            }
            _ => {}
        }
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_hidden_host_settings_without_disturbing_other_lines() {
        let text = "dock=top\nminimal=1\npet=0\nisland_hotkey_enabled=1\nquiet=hello\n";
        let out = rewrite_host_settings_text(text, true);
        assert_eq!(
            out,
            "dock=top\nminimal=0\npet=1\nisland_hotkey_enabled=1\nquiet=hello\n"
        );
        let out2 = rewrite_host_settings_text(text, false);
        assert!(out2.contains("minimal=0\npet=0\n"));
        assert!(out2.ends_with('\n'));
    }

    #[test]
    fn rewrites_appends_missing_keys() {
        let out = rewrite_host_settings_text("island_shape=notch\n", true);
        assert!(out.contains("minimal=0"));
        assert!(out.contains("pet=1"));
        assert!(out.starts_with("island_shape=notch\n"));
    }

    #[test]
    fn host_settings_parser_reads_only_relevant_keys() {
        let text = "island_shape=notch\nminimal=0\npet=1\nisland_hotkey_enabled=1\nisland_lyrics=1\nvisible_pages=100101111111\nprivate=secret\n";
        let s = parse_host_settings(text);
        assert!(!s.minimal);
        assert!(s.pet);
        assert!(s.island_hotkey_enabled);
        assert!(s.island_lyrics);
        assert!(s.music_page_visible);
        assert!(!parse_host_settings("visible_pages=0001\n").music_page_visible);
    }

    #[test]
    fn migrates_legacy_data_root_once() {
        let root = std::env::temp_dir().join(format!("qit-migrate-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let old = root.join(LEGACY_APP_DIR_NAME);
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("config.ini"), "hotkey=Alt+Q\n").unwrap();

        let note = migrate_legacy_root(&root).expect("legacy dir should be migrated");
        assert!(note.contains("quick-island-toggle"));
        assert!(!old.exists());
        assert_eq!(
            fs::read_to_string(root.join(APP_DIR_NAME).join("config.ini")).unwrap(),
            "hotkey=Alt+Q\n"
        );
        assert!(migrate_legacy_root(&root).is_none());
        let _ = fs::remove_dir_all(&root);
    }
}
