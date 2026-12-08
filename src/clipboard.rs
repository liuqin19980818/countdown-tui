//! 跨平台剪贴板写入。
//!
//! Linux：优先 xclip —— 它 fork 出的常驻进程在本程序退出后仍提供选区内容；
//! xclip 不可用时回退 arboard（arboard 的选区由本进程线程提供，进程退出即失效，
//! 故不作为 Linux 首选）。macOS/Windows：直接 arboard（系统粘贴板本身持久）。
//!
//! 所有失败只返回错误串，绝不 panic；由界面提示用户手动复制。

/// 把文本写入系统剪贴板。
pub fn to_clipboard(s: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        to_clipboard_xclip(s).or_else(|xclip_err| {
            to_clipboard_arboard(s).map_err(|ar_err| format!("{xclip_err} | arboard: {ar_err}"))
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        to_clipboard_arboard(s)
    }
}

/// Linux 专用：走 xclip。失败只返回错误串（xclip 不存在 / 非零退出），绝不 panic。
#[cfg(target_os = "linux")]
fn to_clipboard_xclip(s: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("xclip")
        .args(["-selection", "clipboard"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "xclip not found".to_string()
            } else {
                format!("xclip: {e}")
            }
        })?;
    {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "xclip: no stdin".to_string())?;
        stdin
            .write_all(s.as_bytes())
            .map_err(|e| format!("xclip: {e}"))?;
    } // drop(stdin) 关闭管道；xclip 读完后 fork 常驻提供选区
    let status = child.wait().map_err(|e| format!("xclip: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("xclip exited with {status}"))
    }
}

/// arboard：跨平台写文本剪贴板。失败只返回错误串，绝不 panic。
fn to_clipboard_arboard(s: &str) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.set_text(s).map_err(|e| e.to_string())
}
