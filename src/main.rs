//! countdown-tui 二进制入口：终端初始化、事件循环、响铃与恢复。
//!
//! `ratatui::init()` 负责进入原始模式 + 备用屏幕，并安装「panic 时恢复终端」
//! 的钩子；`main` 无论正常/异常退出都经 `ratatui::restore()` 还原终端状态，
//! 避免程序崩溃后终端停留在不可用状态。

use countdown_tui::{app::App, ui};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;
use std::io::{IsTerminal, Write};
use std::time::Duration;

/// 事件轮询间隔：倒计时按秒刷新，250ms 足够跟手且不空转 CPU
const POLL: Duration = Duration::from_millis(250);

fn main() -> std::io::Result<()> {
    // 无 TTY（被启动器/脚本以非交互方式拉起、输出被重定向）时干净退出：
    // ratatui::init() 对初始化失败是 panic，这里提前拦截成可读错误。
    if !std::io::stdout().is_terminal() {
        eprintln!("countdown-tui: 需要在交互式终端中运行（stdout 不是 TTY）");
        std::process::exit(1);
    }
    let mut terminal = ratatui::init();
    let result = run(&mut terminal);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal) -> std::io::Result<()> {
    let mut app = App::new();
    loop {
        app.tick(std::time::Instant::now());

        // 结束响铃：显著提示（部分终端可能静音，界面弹窗仍然显示）
        if app.take_bell() {
            let _ = std::io::stdout().write_all(b"\x07");
            let _ = std::io::stdout().flush();
        }

        terminal.draw(|f| ui::draw(f, &app))?;

        if event::poll(POLL)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if !app.on_key(key) {
                        return Ok(());
                    }
                }
                // 终端尺寸变化：下一轮重绘按新尺寸布局
                Event::Resize(..) => {}
                _ => {}
            }
        }
    }
}
