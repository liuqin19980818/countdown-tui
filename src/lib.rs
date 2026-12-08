//! countdown-tui —— 跨平台终端倒计时 TUI（Ratatui）。
//!
//! 库目标承载全部可测试逻辑（时长解析、单调钟计时、报告、状态机、渲染），
//! `src/main.rs` 二进制只负责终端初始化与事件循环。

pub mod app;
pub mod clipboard;
pub mod input;
pub mod report;
pub mod timer;
pub mod ui;
