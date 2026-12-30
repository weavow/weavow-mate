//! Tauri 2 IPC Command 适配层入口（严格薄适配，禁止堆砌核心业务逻辑）。

pub mod app;
pub mod connection;
pub mod db;
pub mod devtools;
pub mod es;
pub mod json;
pub mod kafka;
pub mod redis;
pub mod ssh;
pub mod workspace;
