//! 时长输入解析：三个输入框（时 / 分 / 秒）→ 总时长。
//!
//! 输入层只允许 ASCII 数字（`field_accepts`），解析层再次整体校验，
//! 保证「无效输入」在两层都被拒绝；分/秒允许超过 59（自动进位）。

use std::time::Duration;

/// 三个输入框各自的最大字符数：[时, 分, 秒]
pub const MAX_LEN: [usize; 3] = [3, 2, 2];

/// 输入框标签（渲染层共用）
pub const LABELS: [&str; 3] = ["时", "分", "秒"];

/// 字段是否可接受把 `s` 作为其全部内容：仅 ASCII 数字 + 长度上限。
/// 空串允许（可以把字段删光）。
pub fn field_accepts(field: usize, s: &str) -> bool {
    let Some(&cap) = MAX_LEN.get(field) else {
        return false;
    };
    s.len() <= cap && s.chars().all(|c| c.is_ascii_digit())
}

/// 把三个输入框的文本解析为总时长。
///
/// - 每个字段先 `trim`，空视为 0；
/// - 只接受 ASCII 数字，且时 ≤3 位、分/秒 ≤2 位；
/// - 总时长为 0 时返回错误（零时长无法开始倒计时）。
///
/// 错误信息为中文，直接展示给用户。
pub fn parse_duration(h: &str, m: &str, s: &str) -> Result<Duration, String> {
    let fields = [h.trim(), m.trim(), s.trim()];
    for (i, value) in fields.iter().enumerate() {
        if !value.is_empty() && !value.chars().all(|c| c.is_ascii_digit()) {
            return Err(format!("「{}」只能包含数字", LABELS[i]));
        }
        if value.len() > MAX_LEN[i] {
            return Err(format!("「{}」最多 {} 位数字", LABELS[i], MAX_LEN[i]));
        }
    }
    let secs: u64 = fields[0].parse::<u64>().unwrap_or(0) * 3600
        + fields[1].parse::<u64>().unwrap_or(0) * 60
        + fields[2].parse::<u64>().unwrap_or(0);
    if secs == 0 {
        return Err("倒计时时长不能为 0".to_string());
    }
    Ok(Duration::from_secs(secs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn parses_hours_minutes_seconds() {
        assert_eq!(
            parse_duration("1", "30", "0").unwrap(),
            Duration::from_secs(5400)
        );
    }

    #[test]
    fn empty_fields_count_as_zero() {
        // 全空 = 总时长 0 → 拒绝
        assert_eq!(
            parse_duration("", "", "").unwrap_err(),
            "倒计时时长不能为 0"
        );
        // 空字段与 0 等价
        assert_eq!(
            parse_duration("", "5", "").unwrap(),
            Duration::from_secs(300)
        );
    }

    #[test]
    fn rejects_non_digits() {
        assert!(parse_duration("a", "0", "0").is_err());
        assert!(parse_duration("1", "2x", "0").is_err());
        assert!(parse_duration("-1", "0", "0").is_err());
        assert!(parse_duration("１", "0", "0").is_err()); // 全角数字同样拒绝
    }

    #[test]
    fn allows_minutes_seconds_above_59() {
        assert_eq!(
            parse_duration("0", "90", "0").unwrap(),
            Duration::from_secs(5400)
        );
        assert_eq!(
            parse_duration("0", "0", "75").unwrap(),
            Duration::from_secs(75)
        );
    }

    #[test]
    fn trims_surrounding_whitespace() {
        assert_eq!(
            parse_duration(" 2 ", " 5", "").unwrap(),
            Duration::from_secs(7500)
        );
    }

    #[test]
    fn rejects_overlong_input() {
        assert!(parse_duration("1234", "0", "0").is_err()); // 时最多 3 位
        assert!(parse_duration("0", "123", "0").is_err()); // 分/秒最多 2 位
        assert!(parse_duration("0", "0", "999999999").is_err());
    }

    #[test]
    fn zero_duration_is_rejected() {
        assert_eq!(
            parse_duration("0", "0", "0").unwrap_err(),
            "倒计时时长不能为 0"
        );
    }

    #[test]
    fn field_accepts_only_digits_within_cap() {
        assert!(field_accepts(0, "123"));
        assert!(!field_accepts(0, "1234")); // 时上限 3 位
        assert!(!field_accepts(1, "123")); // 分上限 2 位
        assert!(!field_accepts(2, "123")); // 秒上限 2 位
        assert!(!field_accepts(0, "a"));
        assert!(field_accepts(0, "")); // 空串允许（可删光）
    }
}
