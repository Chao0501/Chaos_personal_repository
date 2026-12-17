use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::config;
use crate::win32::{GetLocalTime, SYSTEMTIME};

const MAX_LOG_BYTES: u64 = 1_000_000;
const MAX_LOG_ARCHIVES: usize = 2;

fn archive_path(path: &Path, index: usize) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{index}"));
    PathBuf::from(name)
}

/// Rotate `path` when it grows beyond `limit`, keeping a few numbered archives.
fn rotate_if_needed(path: &Path, limit: u64) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.len() <= limit {
        return;
    }

    let oldest = archive_path(path, MAX_LOG_ARCHIVES);
    let _ = fs::remove_file(&oldest);
    for index in (1..MAX_LOG_ARCHIVES).rev() {
        let from = archive_path(path, index);
        let to = archive_path(path, index + 1);
        if from.exists() {
            let _ = fs::rename(from, to);
        }
    }
    if path.exists() {
        let _ = fs::rename(path, archive_path(path, 1));
    }
}

pub fn log(message: &str) {
    let path = config::log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    rotate_if_needed(&path, MAX_LOG_BYTES);
    let mut stamp = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut stamp) };
    let line = format!(
        "[{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}] {}\n",
        stamp.w_year,
        stamp.w_month,
        stamp.w_day,
        stamp.w_hour,
        stamp.w_minute,
        stamp.w_second,
        stamp.w_milliseconds,
        message
    );
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}

/// Record Rust panics before the release profile aborts.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_owned();
        log(&format!("PANIC thread={name}: {info}"));
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_log_and_keeps_two_archives() {
        let dir = std::env::temp_dir().join(format!("dhh-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("helper.log");
        fs::write(&path, b"current-log").unwrap();
        fs::write(archive_path(&path, 1), b"older-log").unwrap();

        rotate_if_needed(&path, 5);
        assert!(!path.exists());
        assert_eq!(fs::read(archive_path(&path, 1)).unwrap(), b"current-log");
        assert_eq!(fs::read(archive_path(&path, 2)).unwrap(), b"older-log");

        fs::write(&path, b"new-log").unwrap();
        rotate_if_needed(&path, 5);
        assert_eq!(fs::read(archive_path(&path, 1)).unwrap(), b"new-log");
        assert_eq!(fs::read(archive_path(&path, 2)).unwrap(), b"current-log");
        let _ = fs::remove_dir_all(&dir);
    }
}
