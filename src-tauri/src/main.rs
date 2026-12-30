// macOS / 桌面端发布包隐藏控制台窗口。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    weavow_mate_lib::run();
}
