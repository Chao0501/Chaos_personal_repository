#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod daozai;
mod hotkey;
mod logging;
mod win32;

fn main() {
    app::run();
}
