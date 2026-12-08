# countdown-tui

Ratatui 终端倒计时 TUI：设置时/分/秒 → 倒计时 → 结束弹窗（超时自动正计时）→ 确认生成计时报告并复制到剪贴板。

## 功能

- **时长设置**：时 / 分 / 秒 三个输入框，`Tab` 切换、数字输入（时最多 3 位，分/秒最多 2 位，分/秒允许超过 59 自动进位）
- **倒计时**：大字剩余时间 + 进度条 + 预计结束时刻，按秒刷新
- **结束提示**：终端响铃（BEL）+ 居中弹窗显著提示「倒计时已结束」，显示**已超时多久**（不确认就一直正计时）
- **计时报告**：`Enter` 确认后生成，包含
  - 设定倒计时时长
  - 开始时间 / 倒计时结束时间（墙钟，仅作记录）
  - 超时持续时间（归零 → 确认）
  - 从开始计时到确认结束的总用时
  - 超时与总用时均来自**单调时钟**，系统时间（NTP/手动）调整不影响计时
- **剪贴板**：报告自动复制，界面提示成功/失败；失败时报告仍完整显示，可手动选中复制，`c` 可重试
- **健壮性**：终端尺寸变化随重绘自适应；过小终端（< 34×10）显示提示；零时长/非法输入被拒绝并提示；panic 时自动恢复终端（`ratatui::init` 内置 panic 钩子），退出必经 `ratatui::restore()`

## 构建与运行

```bash
cargo build --release
./target/release/countdown-tui
```

或从 [Releases](../../releases) 下载对应平台压缩包，校验 `SHA256SUMS` 后解压运行。应用完全本地运行，**不需要联网**。

## 按键操作

| 模式 | 按键 | 作用 |
| --- | --- | --- |
| 设置 | `Tab` / `←→` | 切换 时/分/秒 输入框（`Shift+Tab` 反向） |
| 设置 | `0-9` | 输入数字 |
| 设置 | `Backspace` | 删除一位 |
| 设置 | `Enter` | 开始倒计时（总时长为 0 时拒绝并提示） |
| 设置 | `Esc` | 清空输入 |
| 倒计时 | `Esc` | 取消倒计时，回到设置 |
| 结束弹窗 | `Enter` | **确认结束** → 生成报告 + 复制剪贴板 |
| 结束弹窗 | `q` | 退出（不生成报告） |
| 报告 | `Enter` / `Esc` | 再来一轮（保留已输入时长） |
| 报告 | `c` | 重新复制报告 |
| 任意 | `q` | 退出 |
| 任意 | `Ctrl+C` | 退出 |

## 支持平台

| 目标 | 构建方式 | 验证状态 |
| --- | --- | --- |
| Linux x86_64 | `cross`（Docker，旧 glibc，兼容老发行版） | ✅ 本地编译 + 运行 + e2e 冒烟（20/20） |
| Linux aarch64 | `cross`（同上） | 本地 `cargo check` 通过；链接由 CI 验证 |
| Windows x86_64 | `windows-latest` 原生 | 本地 `cargo check` 通过；链接由 CI 验证 |
| Windows aarch64 | `windows-11-arm` 原生 | 本地 `cargo check` 通过；链接由 CI 验证 |
| macOS x86_64 | `macos-15`（arm64 runner 交叉出 darwin 目标） | 本地 `cargo check` 通过；链接由 CI 验证 |
| macOS aarch64 | `macos-15` 原生 | 本地 `cargo check` 通过；链接由 CI 验证 |

- 依赖树为纯 Rust（ratatui/crossterm、arboard、chrono），交叉编译只缺目标链接器，无需 per-target C 库。
- `cargo check` 验证的是依赖图编译；**链接级与运行级验证以 CI 构建和 Release 产物为准**，未跑通 CI 前不声称上述目标「已发布可用」。
- Windows arm64 与 macOS x86_64 需要对应 GitHub-hosted runner（公共仓库免费）。

## 剪贴板行为

| 平台 | 路径 |
| --- | --- |
| Linux | 优先 `xclip`（其常驻进程在本程序退出后仍提供粘贴内容），不可用时回退 `arboard` |
| macOS / Windows | `arboard`（系统粘贴板本身持久） |

复制失败时界面显示红色提示（含原因），报告全文仍可手动选中复制，`c` 重试。

## 开发

```bash
cargo fmt --check        # 格式
cargo clippy --all-targets -- -D warnings   # lint
cargo test               # 39 个单元/渲染测试
uv run --with pyte python scripts/e2e_smoke.py   # pty 端到端冒烟（Linux/macOS）
```

模块结构：

```
src/
├── main.rs      # 终端初始化/恢复、事件循环、响铃
├── lib.rs       # 库目标（测试入口）
├── app.rs       # 状态机：设置 → 倒计时 → 结束弹窗 → 报告（on_key/tick 可注入时钟）
├── timer.rs     # 单调时钟计时核心（剩余/超时/总用时 + HH:MM:SS 格式化）
├── input.rs     # 时长解析与输入框校验
├── report.rs    # 报告结构与文本格式（同时用于展示与复制）
├── clipboard.rs # 跨平台剪贴板（xclip → arboard 分层）
└── ui.rs        # 四模式渲染 + 帮助栏 + 过小终端保护
```

## 发布（GitHub Actions）

- 普通 `push` / `PR`：格式、lint、测试检查 + 六目标编译检查（不上传产物）。
- 推送版本标签 `v*`（如 `v0.1.0`）：六目标构建 → 打包（`tar.gz` / `zip`，文件名 `countdown-tui-<target>.<ext>`）→ 生成 `SHA256SUMS` → 创建 GitHub Release。
- 任一目标或质量检查失败即**不发布**（不产生不完整 Release）；`fail-fast: false` 保证失败目标不会打断其余目标的构建，修复后重新打标签即可。
- 版本号遵循语义化版本，标签需手动创建推送（工作流不会自动打标签）。

## 许可证

MIT（见 [LICENSE](LICENSE)）。
