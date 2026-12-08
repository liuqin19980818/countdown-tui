//! 渲染层：四个模式的界面 + 底栏帮助 + 过小终端保护。
//!
//! 配色沿用蓝白航海系强调色（#289BA1 / #69B9BD），其余交给终端默认色。
//! 所有布局按 `Frame::area()` 实时计算，终端 resize 后下一次重绘即生效。

use crate::app::{App, Mode};
use crate::input::LABELS;
use crate::timer::format_hms;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Gauge, Paragraph};
use ratatui::Frame;

/// 蓝白航海系强调色（与 timelog-tui 同源）
const ACCENT: Color = Color::Rgb(40, 155, 161); // #289BA1
const ACCENT_LIGHT: Color = Color::Rgb(105, 185, 189); // #69B9BD
/// 错误/成功的语义色（低饱和，避免刺眼）
const ERR: Color = Color::Rgb(196, 82, 82);
const OK: Color = Color::Rgb(66, 148, 92);
/// 进度条轨道（深浅终端下都可见的中性灰）
const TRACK: Color = Color::Rgb(110, 110, 110);

/// 最小可用终端尺寸（设置页三输入框共需 34 列）
const MIN_WIDTH: u16 = 34;
const MIN_HEIGHT: u16 = 10;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let msg = Paragraph::new(format!(
            "终端太小（{}×{}），需要至少 {MIN_WIDTH}×{MIN_HEIGHT}，请放大窗口",
            area.width, area.height
        ))
        .style(Style::default().fg(ERR))
        .alignment(Alignment::Center);
        f.render_widget(msg, area);
        return;
    }

    let chunks = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(area);
    let main = chunks[0];
    let help = chunks[1];

    match app.mode {
        Mode::Setup => draw_setup(f, app, main),
        Mode::Running => draw_running(f, app, main),
        Mode::Finished => {
            draw_running(f, app, main); // 弹窗背后继续显示 00:00:00 与满进度
            draw_finished_popup(f, app, main);
        }
        Mode::Report => draw_report(f, app, main),
    }
    draw_help(f, app, help);
}

/// 以 area 中心为基准放置固定大小的矩形（超出部分收缩）。
fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

/// 设置页：标题 + 三个时长输入框 + 状态/提示行。
fn draw_setup(f: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(area);

    let title = Paragraph::new("countdown-tui · 设置倒计时")
        .style(
            Style::default()
                .fg(ACCENT_LIGHT)
                .add_modifier(Modifier::BOLD),
        )
        .alignment(Alignment::Center);
    f.render_widget(title, rows[0]);

    // 三个输入框（10 列 × 3，居中）
    let boxes = centered_rect(34, 3, rows[1]);
    let cells = Layout::horizontal([
        Constraint::Length(10),
        Constraint::Length(10),
        Constraint::Length(10),
    ])
    .spacing(2)
    .split(boxes);
    for (i, cell) in cells.iter().enumerate() {
        let focused = app.field == i;
        let border = if focused {
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let block = Block::bordered().border_style(border).title(Span::styled(
            LABELS[i],
            if focused {
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::DarkGray)
            },
        ));
        // 空字段显示暗色占位 0（解析时空与 0 等价）
        let (text, style) = if app.fields[i].is_empty() {
            ("0".to_string(), Style::default().fg(Color::DarkGray))
        } else if focused {
            (
                app.fields[i].clone(),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )
        } else {
            (app.fields[i].clone(), Style::default().fg(Color::Gray))
        };
        let para = Paragraph::new(text)
            .style(style)
            .alignment(Alignment::Center);
        f.render_widget(para.block(block), *cell);
    }

    // 状态行：错误红色，否则默认提示
    let status = match &app.status {
        Some(s) => Line::from(Span::styled(format!("⚠ {s}"), Style::default().fg(ERR))),
        None => Line::from(Span::styled(
            "输入时长后按 Enter 开始",
            Style::default().fg(Color::DarkGray),
        )),
    };
    f.render_widget(Paragraph::new(status).alignment(Alignment::Center), rows[2]);
}

/// 倒计时进行中：大字剩余时间 + 信息行 + 进度条。
fn draw_running(f: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .split(area);

    let title = Paragraph::new("倒计时进行中")
        .style(Style::default().fg(ACCENT_LIGHT))
        .alignment(Alignment::Center);
    f.render_widget(title, rows[0]);

    let timer = app.timer;
    let duration = timer.map(|t| t.duration()).unwrap_or_default();
    let remaining = timer.map(|t| t.remaining(app.now)).unwrap_or_default();
    let elapsed = duration.saturating_sub(remaining);

    let big_time = Paragraph::new(format_hms(remaining))
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .alignment(Alignment::Center);
    f.render_widget(big_time, rows[1]);

    // 信息行：设定时长 · 已过 · 预计结束（墙钟，仅展示）
    let end_wall = app
        .started_wall
        .map(|s| s + chrono::Duration::from_std(duration).unwrap_or_default());
    let info = match end_wall {
        Some(end) => format!(
            "设定 {} · 已过 {} · 预计 {} 结束",
            format_hms(duration),
            format_hms(elapsed),
            end.format("%H:%M:%S")
        ),
        None => format!(
            "设定 {} · 已过 {}",
            format_hms(duration),
            format_hms(elapsed)
        ),
    };
    f.render_widget(
        Paragraph::new(info)
            .style(Style::default().fg(Color::DarkGray))
            .alignment(Alignment::Center),
        rows[2],
    );

    // 进度条（比例钳制到 0..=1，Gauge 越界会 panic）
    let ratio = if duration.is_zero() {
        0.0
    } else {
        (elapsed.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0)
    };
    let gauge = Gauge::default()
        .gauge_style(Style::default().fg(ACCENT).bg(TRACK))
        .ratio(ratio);
    f.render_widget(gauge, rows[3]);
}

/// 结束弹窗：显著提示 + 已超时（正计时）+ 明确按键说明。
fn draw_finished_popup(f: &mut Frame, app: &App, area: Rect) {
    let popup = centered_rect(44, 8, area);
    f.render_widget(Clear, popup);

    let overtime = app.timer.map(|t| t.overtime(app.now)).unwrap_or_default();
    let block = Block::bordered()
        .border_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .title(Span::styled(
            " 计时结束 ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    let lines = vec![
        Line::from(Span::styled(
            "倒计时已结束！",
            Style::default().fg(ERR).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::raw("已超时 "),
            Span::styled(
                format_hms(overtime),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::raw("（正计时中）"),
        ]),
        Line::from(""),
        Line::from("Enter 确认结束并生成报告"),
        Line::from(Span::styled(
            "q 退出（不生成报告）",
            Style::default().fg(Color::DarkGray),
        )),
    ];
    let para = Paragraph::new(lines)
        .block(block)
        .alignment(Alignment::Center);
    f.render_widget(para, popup);
}

/// 报告页：报告全文 + 剪贴板结果提示。
fn draw_report(f: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(area);

    let report_text = app.report.as_ref().map(|r| r.format()).unwrap_or_default();
    let block = Block::bordered()
        .border_style(Style::default().fg(ACCENT))
        .title(Span::styled(
            " 计时报告 ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    f.render_widget(Paragraph::new(report_text).block(block), rows[0]);

    // 剪贴板状态：成功绿色 / 失败红色；无状态（测试禁用）不渲染
    if let Some(status) = &app.copy_status {
        let color = if status.starts_with('✓') { OK } else { ERR };
        let line = Line::from(Span::styled(status.clone(), Style::default().fg(color)));
        f.render_widget(Paragraph::new(line).alignment(Alignment::Center), rows[1]);
    }
}

/// 底栏帮助：按键用强调色加粗，说明用暗色。
fn draw_help(f: &mut Frame, app: &App, area: Rect) {
    let items: &[(&str, &str)] = match app.mode {
        Mode::Setup => &[
            ("Tab/←→", "切换字段"),
            ("数字", "输入"),
            ("Backspace", "删除"),
            ("Enter", "开始"),
            ("Esc", "清空"),
            ("q", "退出"),
        ],
        Mode::Running => &[("Esc", "取消倒计时"), ("q", "退出")],
        Mode::Finished => &[("Enter", "确认结束并生成报告"), ("q", "退出（不生成报告）")],
        Mode::Report => &[
            ("Enter/Esc", "再来一次"),
            ("c", "重新复制报告"),
            ("q", "退出"),
        ],
    };

    let mut spans: Vec<Span> = Vec::new();
    for (i, (key, desc)) in items.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" · ", Style::default().fg(Color::DarkGray)));
        }
        spans.push(Span::styled(
            *key,
            Style::default()
                .fg(ACCENT_LIGHT)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {desc}"),
            Style::default().fg(Color::DarkGray),
        ));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

#[cfg(test)]
mod tests {
    use crate::app::{App, Mode};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::time::{Duration, Instant};

    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    /// 从 TestBackend 缓冲区提取整屏文本（按显示宽度跳过宽字符占位续格）。
    fn screen_text(backend: &TestBackend) -> String {
        use unicode_width::UnicodeWidthStr;
        let buf = backend.buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            let mut x: u16 = 0;
            while x < buf.area.width {
                let sym = buf[(x, y)].symbol();
                out.push_str(sym);
                // 宽字符占满的续格是占位空格，按宽度跳过
                x += UnicodeWidthStr::width(sym).max(1) as u16;
            }
            out.push('\n');
        }
        out
    }

    fn render(app: &App) -> String {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
        screen_text(terminal.backend())
    }

    fn render_sized(app: &App, w: u16, h: u16) -> String {
        let backend = TestBackend::new(w, h);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
        screen_text(terminal.backend())
    }

    /// 在秒字段输入 n 秒并启动（初始 field = 0）。
    fn start_seconds(app: &mut App, digits: &str) {
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Tab));
        for c in digits.chars() {
            app.on_key(key(KeyCode::Char(c)));
        }
        app.on_key(key(KeyCode::Enter));
    }

    #[test]
    fn setup_screen_shows_inputs_title_and_help() {
        let mut app = App::for_test();
        app.tick(Instant::now());
        app.on_key(key(KeyCode::Char('1')));
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Char('2')));
        let text = render(&app);
        assert!(text.contains("设置倒计时"), "应有标题:\n{text}");
        assert!(text.contains("时") && text.contains("分") && text.contains("秒"));
        assert!(text.contains("1") && text.contains("2"), "应显示输入值");
        assert!(text.contains("Enter 开始"), "帮助应说明开始键:\n{text}");
        assert!(text.contains("q 退出"));
    }

    #[test]
    fn setup_screen_shows_zero_duration_error() {
        let mut app = App::for_test();
        app.tick(Instant::now());
        app.on_key(key(KeyCode::Enter)); // 空时长 → 错误
        let text = render(&app);
        assert!(text.contains("倒计时时长不能为 0"), "应显示错误:\n{text}");
    }

    #[test]
    fn running_screen_shows_remaining_and_duration() {
        let mut app = App::for_test();
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5"); // 5 秒
        app.tick(t0 + Duration::from_secs(2));
        let text = render(&app);
        assert!(text.contains("00:00:03"), "应显示剩余 3 秒:\n{text}");
        assert!(text.contains("00:00:05"), "应显示设定时长 5 秒:\n{text}");
        assert!(text.contains("Esc 取消"), "帮助应说明取消键:\n{text}");
    }

    #[test]
    fn finished_screen_shows_popup_overtime_and_hints() {
        let mut app = App::for_test();
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5");
        app.tick(t0 + Duration::from_secs(8)); // 超时 3 秒
        assert_eq!(app.mode, Mode::Finished);
        let text = render(&app);
        assert!(text.contains("倒计时已结束"), "弹窗标题:\n{text}");
        assert!(text.contains("00:00:03"), "应显示已超时 3 秒:\n{text}");
        assert!(text.contains("Enter 确认"), "弹窗按键提示:\n{text}");
        assert!(text.contains("q 退出"));
    }

    #[test]
    fn report_screen_shows_report_and_success_status() {
        let mut app = App::for_test();
        app.copy_fn = Some(fake_ok);
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5");
        app.tick(t0 + Duration::from_secs(8));
        app.on_key(key(KeyCode::Enter));
        let text = render(&app);
        assert!(text.contains("本次计时报告"), "报告标题:\n{text}");
        assert!(text.contains("设定时长: 00:00:05"));
        assert!(text.contains("超时持续: 00:00:03"));
        assert!(text.contains("总用时长: 00:00:08"));
        assert!(text.contains("复制到剪贴板"), "成功提示:\n{text}");
        assert!(text.contains("c 重新复制"), "帮助应说明重复制键:\n{text}");
    }

    #[test]
    fn report_screen_shows_failure_status_but_still_renders_report() {
        let mut app = App::for_test();
        app.copy_fn = Some(fake_err);
        let t0 = Instant::now();
        app.tick(t0);
        start_seconds(&mut app, "5");
        app.tick(t0 + Duration::from_secs(5));
        app.on_key(key(KeyCode::Enter));
        let text = render(&app);
        assert!(text.contains("本次计时报告"), "报告仍要显示:\n{text}");
        assert!(text.contains("复制失败"), "失败提示:\n{text}");
        assert!(text.contains("手动"), "提示手动复制:\n{text}");
    }

    #[test]
    fn too_small_terminal_shows_message_without_panic() {
        let mut app = App::for_test();
        app.tick(Instant::now());
        let text = render_sized(&app, 20, 4);
        assert!(text.contains("太小"), "过小终端应提示:\n{text}");
        // 其他模式同样不 panic
        let mut app2 = App::for_test();
        app2.tick(Instant::now());
        start_seconds(&mut app2, "5");
        let text2 = render_sized(&app2, 10, 3);
        assert!(text2.contains("太小"));
    }

    fn fake_ok(_: &str) -> Result<(), String> {
        Ok(())
    }

    fn fake_err(_: &str) -> Result<(), String> {
        Err("模拟失败".to_string())
    }
}
