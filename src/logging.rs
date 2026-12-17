use std::fs::{self, OpenOptions};
use std::io::Write;

use crate::config;
use crate::win32::{GetLocalTime, SYSTEMTIME};

pub fn log(message: &str) {
    let path = config::log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 256 * 1024 {
            let _ = fs::remove_file(&path);
        }
    }
    let mut stamp = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut stamp) };
    let line = format!(
        "[{:04}-{:02}-{:02} {:02}:{:02}:{:02}] {}\n",
        stamp.w_year,
        stamp.w_month,
        stamp.w_day,
        stamp.w_hour,
        stamp.w_minute,
        stamp.w_second,
        message
    );
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}
