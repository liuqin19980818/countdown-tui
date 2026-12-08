//! App 状态机：设置时长 → 倒计时 → 结束弹窗（自动正计时）→ 报告。
//!
//! 全部按键路由在 `on_key`（返回 `false` = 退出），时间推进在 `tick`；
//! 两者都接收注入的 `Instant`，测试无需真实等待。剪贴板通过 `copy_fn`
//! 注入：`None` 表示禁用（测试默认），生产环境注入 `clipboard::to_clipboard`。

use crate::input;
use crate::report::Report;
use crate::timer::Timer;
use chrono::{DateTime, Local};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::Instant;

/// 界面模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 设置倒计时时长
    Setup,
    /// 倒计时进行中
    Running,
    /// 已结束：弹窗 + 自动正计时（等待确认）
    Finished,
    /// 计时报告（含剪贴板状态）
    Report,
}

/// 剪贴板写入函数签名（`None` = 禁用）
pub type CopyFn = fn(&str) -> Result<(), String>;

pub struct App {
    pub mode: Mode,
    /// 时/分/秒 三个输入框的内容
    pub fields: [String; 3],
    /// 当前编辑的输入框
    pub field: usize,
    pub timer: Option<Timer>,
    /// 开始计时的墙钟时间（仅用于报告展示）
    pub started_wall: Option<DateTime<Local>>,
    pub report: Option<Report>,
    /// 设置页错误提示（如零时长）
    pub status: Option<String>,
    /// 剪贴板操作结果提示
    pub copy_status: Option<String>,
    /// 最近一次 `tick` 的时刻：按键处理用它推进计时（保证可测试、同帧一致）
    pub now: Instant,
    /// 注入的剪贴板写入函数；`None` = 禁用（测试不触碰真实剪贴板）
    pub copy_fn: Option<CopyFn>,
    bell_pending: bool,
}

impl App {
    /// 生产入口：启用真实剪贴板。
    pub fn new() -> Self {
        Self {
            mode: Mode::Setup,
            fields: [const { String::new() }; 3],
            field: 0,
            timer: None,
            started_wall: None,
            report: None,
            status: None,
            copy_status: None,
            now: Instant::now(),
            copy_fn: Some(crate::clipboard::to_clipboard),
            bell_pending: false,
        }
    }

    /// 测试入口：剪贴板禁用（`copy_fn = None`）。
    pub fn for_test() -> Self {
        Self {
            copy_fn: None,
            ..Self::new()
        }
    }

    /// 时间推进：更新 `now`；倒计时归零时切换到结束弹窗并请求响铃。
    pub fn tick(&mut self, now: Instant) {
        self.now = now;
        if self.mode == Mode::Running && self.timer.is_some_and(|t| t.is_finished(now)) {
            self.mode = Mode::Finished;
            self.bell_pending = true;
        }
    }

    /// 取走响铃请求（主循环消费后向终端写 BEL）。
    pub fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.bell_pending)
    }

    /// 按键路由；返回 `false` 表示退出程序。
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        // Ctrl+C 随时退出（原始模式下不会产生 SIGINT）
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return false;
        }
        // Shift+Tab 与 Tab 归一化处理
        let code = match key.code {
            KeyCode::Tab if key.modifiers.contains(KeyModifiers::SHIFT) => KeyCode::BackTab,
            c => c,
        };
        match self.mode {
            Mode::Setup => self.on_key_setup(code),
            Mode::Running => self.on_key_running(code),
            Mode::Finished => self.on_key_finished(code),
            Mode::Report => self.on_key_report(code),
        }
    }

    fn on_key_setup(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Char('q') | KeyCode::Char('Q') => return false,
            KeyCode::Char(c) if c.is_ascii_digit() => {
                let idx = self.field;
                let candidate = format!("{}{c}", self.fields[idx]);
                if input::field_accepts(idx, &candidate) {
                    self.fields[idx] = candidate;
                }
            }
            KeyCode::Backspace => {
                self.fields[self.field].pop();
            }
            KeyCode::Tab | KeyCode::Right => self.field = (self.field + 1) % 3,
            KeyCode::BackTab | KeyCode::Left => self.field = (self.field + 2) % 3,
            KeyCode::Enter => self.start(),
            KeyCode::Esc => {
                self.fields = [const { String::new() }; 3];
                self.field = 0;
                self.status = None;
            }
            _ => {}
        }
        true
    }

    fn on_key_running(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Char('q') | KeyCode::Char('Q') => return false,
            KeyCode::Esc => {
                // 取消倒计时，回到设置页
                self.timer = None;
                self.started_wall = None;
                self.mode = Mode::Setup;
                self.status = Some("已取消倒计时".to_string());
            }
            _ => {}
        }
        true
    }

    fn on_key_finished(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Char('q') | KeyCode::Char('Q') => return false,
            KeyCode::Enter => self.confirm(),
            _ => {} // 其余按键忽略：弹窗必须显式确认或退出
        }
        true
    }

    fn on_key_report(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Char('q') | KeyCode::Char('Q') => return false,
            KeyCode::Char('c') | KeyCode::Char('C') => self.copy_report(),
            KeyCode::Enter | KeyCode::Esc => {
                // 再来一轮：保留已输入的时长，清空计时状态
                self.mode = Mode::Setup;
                self.timer = None;
                self.started_wall = None;
                self.report = None;
                self.status = None;
                self.copy_status = None;
                self.field = 0;
            }
            _ => {}
        }
        true
    }

    /// 解析输入框并开始倒计时；零时长等错误写入 `status`（留在设置页）。
    fn start(&mut self) {
        match input::parse_duration(&self.fields[0], &self.fields[1], &self.fields[2]) {
            Ok(duration) => {
                self.timer = Some(Timer::new(duration, self.now));
                self.started_wall = Some(Local::now());
                self.mode = Mode::Running;
                self.status = None;
                self.copy_status = None;
            }
            Err(e) => self.status = Some(e),
        }
    }

    /// 确认结束：按单调钟生成报告 → 进入报告页 → 尝试复制到剪贴板。
    fn confirm(&mut self) {
        let (Some(timer), Some(started_wall)) = (self.timer, self.started_wall) else {
            return; // Finished 模式下不可达（防御）
        };
        self.report = Some(Report::new(
            timer.duration(),
            started_wall,
            timer.overtime(self.now),
            timer.total(self.now),
        ));
        self.mode = Mode::Report;
        self.copy_report();
    }

    /// 复制报告文本并记录结果提示；`copy_fn = None` 时静默跳过（测试）。
    fn copy_report(&mut self) {
        let Some(copy) = self.copy_fn else { return };
        let Some(report) = &self.report else { return };
        let text = report.format();
        self.copy_status = Some(match copy(&text) {
            Ok(()) => "✓ 报告已复制到剪贴板".to_string(),
            Err(e) => format!("✗ 复制失败（{e}）：请手动选中上方报告文本复制"),
        });
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn setup_app() -> App {
        App::for_test()
    }

    /// 在秒字段输入 `digits` 并回车启动（需先 `tick(t0)`；初始 field = 0）。
    fn start_seconds(app: &mut App, digits: &str) {
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Tab)); // 时 → 分 → 秒
        for c in digits.chars() {
            app.on_key(key(KeyCode::Char(c)));
        }
        app.on_key(key(KeyCode::Enter));
    }

    #[test]
    fn setup_types_digits_and_navigates_fields() {
        let mut app = setup_app();
        app.tick(Instant::now());
        // field 0 = 时：输入 1
        app.on_key(key(KeyCode::Char('1')));
        assert_eq!(app.fields[0], "1");
        // Tab → 分，输入 30
        app.on_key(key(KeyCode::Tab));
        assert_eq!(app.field, 1);
        app.on_key(key(KeyCode::Char('3')));
        app.on_key(key(KeyCode::Char('0')));
        assert_eq!(app.fields[1], "30");
        // Shift+Tab (BackTab) → 回到时
        app.on_key(key(KeyCode::BackTab));
        assert_eq!(app.field, 0);
        // Backspace 删一位
        app.on_key(key(KeyCode::Backspace));
        assert_eq!(app.fields[0], "");
    }

    #[test]
    fn setup_ignores_nondigit_and_enforces_cap() {
        let mut app = setup_app();
        app.tick(Instant::now());
        app.on_key(key(KeyCode::Char('a')));
        app.on_key(key(KeyCode::Char('全')));
        assert_eq!(app.fields[0], "");
        // 时字段上限 3 位
        for c in ['1', '2', '3', '4'] {
            app.on_key(key(KeyCode::Char(c)));
        }
        assert_eq!(app.fields[0], "123");
    }

    #[test]
    fn setup_enter_with_zero_duration_shows_error() {
        let mut app = setup_app();
        app.tick(Instant::now());
        app.on_key(key(KeyCode::Enter));
        assert_eq!(app.mode, Mode::Setup);
        assert!(app.timer.is_none());
        assert_eq!(app.status.as_deref(), Some("倒计时时长不能为 0"));
    }

    #[test]
    fn setup_enter_starts_countdown_at_tick_time() {
        let mut app = setup_app();
        let t0 = Instant::now();
        app.tick(t0);
        // 时=0 分=5 秒=0 → 300 秒
        app.on_key(key(KeyCode::Char('0')));
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Char('5')));
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Char('0')));
        app.on_key(key(KeyCode::Enter));
        assert_eq!(app.mode, Mode::Running);
        let timer = app.timer.expect("应已开始计时");
        assert_eq!(timer.duration(), Duration::from_secs(300));
        assert_eq!(timer.started(), t0); // 起点 = tick 注入的时刻
        assert!(app.started_wall.is_some());
        assert!(app.status.is_none());
    }

    #[test]
    fn running_tick_finishes_and_rings_bell_once() {
        let mut app = setup_app();
        let t0 = Instant::now();
        app.tick(t0);
        app.on_key(key(KeyCode::Char('0')));
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Char('5')));
        app.on_key(key(KeyCode::Enter)); // 5 分钟
        app.tick(t0 + Duration::from_secs(299));
        assert_eq!(app.mode, Mode::Running);
        assert!(!app.take_bell());
        app.tick(t0 + Duration::from_secs(300));
        assert_eq!(app.mode, Mode::Finished);
        assert!(app.take_bell());
        assert!(!app.take_bell()); // 只响一次
    }

    #[test]
    fn running_esc_cancels_back_to_setup() {
        let mut app = setup_app();
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5"); // 5 秒
        assert_eq!(app.mode, Mode::Running);
        app.on_key(key(KeyCode::Esc));
        assert_eq!(app.mode, Mode::Setup);
        assert!(app.timer.is_none());
        assert!(app.started_wall.is_none());
        assert!(app.status.as_deref().unwrap_or("").contains("取消"));
    }

    #[test]
    fn finished_confirm_builds_report_with_overtime_and_total() {
        let mut app = setup_app();
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5"); // 5 秒
        app.tick(t0 + Duration::from_secs(8)); // 超时 3 秒
        assert_eq!(app.mode, Mode::Finished);
        app.on_key(key(KeyCode::Enter));
        assert_eq!(app.mode, Mode::Report);
        let report = app.report.as_ref().expect("应生成报告");
        assert_eq!(report.duration, Duration::from_secs(5));
        assert_eq!(report.overtime, Duration::from_secs(3));
        assert_eq!(report.total, Duration::from_secs(8));
        // 结束墙钟 = 开始墙钟 + 设定时长
        let expected_end = report.started + chrono::Duration::seconds(5);
        assert_eq!(report.ended, expected_end);
    }

    #[test]
    fn finished_other_keys_are_ignored() {
        let mut app = setup_app();
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5");
        app.tick(t0 + Duration::from_secs(5));
        assert_eq!(app.mode, Mode::Finished);
        // Esc/数字都不退出也不确认
        assert!(app.on_key(key(KeyCode::Esc)));
        assert!(app.on_key(key(KeyCode::Char('7'))));
        assert_eq!(app.mode, Mode::Finished);
        assert!(app.report.is_none());
    }

    #[test]
    fn finished_q_quits_without_report() {
        let mut app = setup_app();
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5");
        app.tick(t0 + Duration::from_secs(5));
        assert!(!app.on_key(key(KeyCode::Char('q'))));
        assert!(app.report.is_none());
    }

    #[test]
    fn report_enter_returns_to_setup_keeping_fields() {
        let mut app = setup_app();
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5");
        app.tick(t0 + Duration::from_secs(5));
        app.on_key(key(KeyCode::Enter)); // 确认 → 报告
        assert_eq!(app.mode, Mode::Report);
        app.on_key(key(KeyCode::Enter)); // 再来一轮
        assert_eq!(app.mode, Mode::Setup);
        assert!(app.timer.is_none());
        assert!(app.report.is_none());
        // 保留上次输入的时长，方便再来一次
        assert_eq!(app.fields, [String::new(), String::new(), "5".to_string()]);
    }

    static COPIES: AtomicUsize = AtomicUsize::new(0);

    fn fake_ok(_: &str) -> Result<(), String> {
        COPIES.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn fake_err(_: &str) -> Result<(), String> {
        Err("模拟失败".to_string())
    }

    #[test]
    fn confirm_copies_report_and_shows_success() {
        COPIES.store(0, Ordering::SeqCst);
        let mut app = App {
            copy_fn: Some(fake_ok),
            ..App::for_test()
        };
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5");
        app.tick(t0 + Duration::from_secs(5));
        app.on_key(key(KeyCode::Enter));
        assert_eq!(app.mode, Mode::Report);
        assert!(app.report.is_some());
        assert!(app
            .copy_status
            .as_deref()
            .unwrap_or("")
            .contains("复制到剪贴板"));
        assert_eq!(COPIES.load(Ordering::SeqCst), 1);
        // c 重新复制
        app.on_key(key(KeyCode::Char('c')));
        assert_eq!(COPIES.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn clipboard_failure_still_shows_report() {
        let mut app = App {
            copy_fn: Some(fake_err),
            ..App::for_test()
        };
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5");
        app.tick(t0 + Duration::from_secs(5));
        app.on_key(key(KeyCode::Enter));
        // 报告照常展示，状态行说明失败原因
        assert_eq!(app.mode, Mode::Report);
        assert!(app.report.is_some());
        let status = app.copy_status.as_deref().unwrap_or("");
        assert!(status.contains("复制失败"), "状态应提示失败: {status}");
        assert!(status.contains("模拟失败"));
    }

    #[test]
    fn control_c_quits_in_any_mode() {
        let mut app = setup_app();
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(!app.on_key(ctrl_c));
    }

    #[test]
    fn setup_q_quits() {
        let mut app = setup_app();
        assert!(!app.on_key(key(KeyCode::Char('q'))));
        assert!(!app.on_key(key(KeyCode::Char('Q'))));
    }
}
