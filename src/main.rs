#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod categories;
mod indexer;
mod model;
mod pinyin_match;
mod platform;
mod win32_ui;

fn main() {
    #[cfg(windows)]
    {
        win32_ui::run();
    }
}
