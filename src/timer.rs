//! 单调时钟计时核心。
//!
//! 全部基于 `std::time::Instant`（单调时钟）：系统时间（墙钟）被 NTP/手动调整
//! 不会影响倒计时剩余、超时统计与总用时。墙钟只在 `report` 模块里作为
//! 「结束时间」的记录值出现，不参与任何时长计算。

use std::time::{Duration, Instant};

/// 一次倒计时会话：设定时长 + 开始时刻（单调）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timer {
    duration: Duration,
    started: Instant,
}

impl Timer {
    /// 在 `started` 时刻开始一段 `duration` 的倒计时。
    pub fn new(duration: Duration, started: Instant) -> Self {
        Self { duration, started }
    }

    /// 设定的倒计时时长。
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// 开始时刻（单调时钟）。
    pub fn started(&self) -> Instant {
        self.started
    }

    /// 从开始到 `now` 的已耗时（单调，`saturating` 防时钟异常）。
    fn elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.started)
    }

    /// 剩余时长 = 设定时长 − 已耗时；归零后恒为 0。
    pub fn remaining(&self, now: Instant) -> Duration {
        self.duration.saturating_sub(self.elapsed(now))
    }

    /// 是否已到设定时长（含正好等于的边界）。
    pub fn is_finished(&self, now: Instant) -> bool {
        self.elapsed(now) >= self.duration
    }

    /// 超时时长：归零之后又经过的时间；未归零为 0。
    pub fn overtime(&self, now: Instant) -> Duration {
        self.elapsed(now).saturating_sub(self.duration)
    }

    /// 从开始计时到 `now` 的总用时。
    pub fn total(&self, now: Instant) -> Duration {
        self.elapsed(now)
    }
}

/// 时长 → `HH:MM:SS`（小时至少 2 位，超过 2 位自然变长）。
pub fn format_hms(d: Duration) -> String {
    let secs = d.as_secs();
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn base() -> Instant {
        Instant::now()
    }

    #[test]
    fn remaining_counts_down_to_zero() {
        let t0 = base();
        let timer = Timer::new(Duration::from_secs(10), t0);
        assert_eq!(timer.remaining(t0), Duration::from_secs(10));
        assert_eq!(
            timer.remaining(t0 + Duration::from_secs(4)),
            Duration::from_secs(6)
        );
        // 正好到点与之后都为 0
        assert_eq!(
            timer.remaining(t0 + Duration::from_secs(10)),
            Duration::ZERO
        );
        assert_eq!(
            timer.remaining(t0 + Duration::from_secs(15)),
            Duration::ZERO
        );
    }

    #[test]
    fn finishes_exactly_at_deadline() {
        let t0 = base();
        let timer = Timer::new(Duration::from_secs(10), t0);
        assert!(!timer.is_finished(t0 + Duration::from_secs(9)));
        assert!(timer.is_finished(t0 + Duration::from_secs(10))); // 边界：到点即结束
        assert!(timer.is_finished(t0 + Duration::from_secs(11)));
    }

    #[test]
    fn overtime_starts_after_deadline() {
        let t0 = base();
        let timer = Timer::new(Duration::from_secs(10), t0);
        // 未到点没有超时
        assert_eq!(timer.overtime(t0 + Duration::from_secs(9)), Duration::ZERO);
        assert_eq!(
            timer.overtime(t0 + Duration::from_secs(13)),
            Duration::from_secs(3)
        );
        assert_eq!(
            timer.overtime(t0 + Duration::from_secs(70)),
            Duration::from_secs(60)
        );
    }

    #[test]
    fn total_counts_from_start() {
        let t0 = base();
        let timer = Timer::new(Duration::from_secs(10), t0);
        assert_eq!(timer.total(t0), Duration::ZERO);
        assert_eq!(
            timer.total(t0 + Duration::from_secs(13)),
            Duration::from_secs(13)
        );
    }

    #[test]
    fn zero_duration_is_finished_immediately() {
        let t0 = base();
        let timer = Timer::new(Duration::ZERO, t0);
        assert!(timer.is_finished(t0));
        assert_eq!(timer.remaining(t0), Duration::ZERO);
        assert_eq!(
            timer.overtime(t0 + Duration::from_secs(5)),
            Duration::from_secs(5)
        );
    }

    #[test]
    fn format_hms_pads_fields() {
        assert_eq!(format_hms(Duration::ZERO), "00:00:00");
        assert_eq!(format_hms(Duration::from_secs(65)), "00:01:05");
        assert_eq!(format_hms(Duration::from_secs(3661)), "01:01:01");
        assert_eq!(format_hms(Duration::from_secs(100 * 3600)), "100:00:00");
    }
}
