//! 计时报告：确认结束后生成，含设定时长、结束时间、超时、总用时四类信息。
//!
//! 墙钟（`chrono::Local`）只用于记录「开始/结束时间」这两个展示值；
//! 所有时长（overtime / total）来自单调钟，`Report::new` 只负责搬运与展示。
//! 所有标签统一 4 个汉字（显示宽度 8），冒号后数值天然对齐，无需补格。

use crate::timer::format_hms;
use chrono::{DateTime, Duration as ChronoDuration, Local};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// 设定的倒计时时长
    pub duration: Duration,
    /// 开始计时（墙钟，仅记录）
    pub started: DateTime<Local>,
    /// 倒计时结束时间 = 开始时间 + 设定时长（墙钟，仅记录）
    pub ended: DateTime<Local>,
    /// 超时持续时间（归零 → 确认结束，来自单调钟）
    pub overtime: Duration,
    /// 从开始计时到确认结束的总用时（来自单调钟）
    pub total: Duration,
}

impl Report {
    /// 用单调钟算出的时长 + 开始墙钟，组装报告；结束墙钟由开始时间推得。
    pub fn new(
        duration: Duration,
        started: DateTime<Local>,
        overtime: Duration,
        total: Duration,
    ) -> Self {
        let ended =
            started + ChronoDuration::from_std(duration).unwrap_or_else(|_| ChronoDuration::zero());
        Self {
            duration,
            started,
            ended,
            overtime,
            total,
        }
    }

    /// 报告全文（同时用于界面展示与复制到剪贴板）。
    pub fn format(&self) -> String {
        let ts = |t: DateTime<Local>| t.format("%Y-%m-%d %H:%M:%S").to_string();
        let sep = "─".repeat("本次计时报告".chars().count() * 2); // 全角字宽 2
        format!(
            "本次计时报告\n{sep}\n\
             设定时长: {}\n\
             开始时间: {}\n\
             结束时间: {}\n\
             超时持续: {}\n\
             总用时长: {}",
            format_hms(self.duration),
            ts(self.started),
            ts(self.ended),
            format_hms(self.overtime),
            format_hms(self.total),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::time::Duration;

    fn started() -> DateTime<Local> {
        // 固定时间戳（与本机时区无关的确定性瞬间）
        Local.timestamp_opt(1_765_000_000, 0).unwrap()
    }

    #[test]
    fn new_computes_end_time_from_start_plus_duration() {
        let rep = Report::new(
            Duration::from_secs(300),
            started(),
            Duration::ZERO,
            Duration::ZERO,
        );
        assert_eq!(rep.ended, rep.started + ChronoDuration::seconds(300));
    }

    #[test]
    fn format_contains_every_required_field() {
        let rep = Report::new(
            Duration::from_secs(300),
            started(),
            Duration::from_secs(151),
            Duration::from_secs(451),
        );
        let text = rep.format();
        assert!(text.contains("本次计时报告"));
        assert!(text.contains("设定时长: 00:05:00"));
        assert!(text.contains(&format!(
            "结束时间: {}",
            rep.ended.format("%Y-%m-%d %H:%M:%S")
        )));
        assert!(text.contains("超时持续: 00:02:31"));
        assert!(text.contains("总用时长: 00:07:31"));
        assert!(text.contains(&format!(
            "开始时间: {}",
            rep.started.format("%Y-%m-%d %H:%M:%S")
        )));
    }

    #[test]
    fn format_aligns_all_values_at_same_column() {
        let rep = Report::new(
            Duration::from_secs(300),
            started(),
            Duration::from_secs(151),
            Duration::from_secs(451),
        );
        // 每个「标签: 」行的前缀显示宽度必须一致（标签都是 4 个全角字 → 8 列 + ": "）
        for line in rep.format().lines().skip(2) {
            let (prefix, _) = line.split_once(": ").expect("每行都应有「: 」");
            assert_eq!(prefix.chars().count(), 4, "标签应为 4 字: {line}");
        }
    }

    #[test]
    fn format_is_plain_utf8_text_for_clipboard() {
        let rep = Report::new(
            Duration::from_secs(61),
            started(),
            Duration::ZERO,
            Duration::from_secs(61),
        );
        let text = rep.format();
        assert!(text.ends_with("总用时长: 00:01:01"));
        assert_eq!(text.lines().count(), 7); // 标题 + 分隔线 + 5 行字段
    }
}
