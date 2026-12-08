# 盘眼 PanEye

A股 / 港股 macOS 菜单栏看盘助手（Rust + GPUI Kit + `gpui-tray`）。

> **合规与免责声明（使用前请阅读）**
> 1. 行情数据来自公开可访问的第三方网页接口（腾讯、东方财富、新浪），**非交易所授权行情**。
> 2. 数据可能存在延迟、错误、中断，**不构成任何投资建议**。
> 3. 本项目仅供个人学习与非商业研究使用；**商业用途需自行获取交易所或持牌机构授权行情源**。
> 4. 本项目不提供、存储或转售任何行情数据，仅提供本地客户端软件，数据源接口已抽象为可插拔 trait，支持自行接入授权源。

---

## 架构概览

工作区按职责拆分为四个 crate（核心与 UI 彻底解耦，为后续 v2 三栏主窗口保留复用基础）：

- `crates/paneye-core`：零 UI 依赖的核心领域模型（`Quote`、`Candle`、`CoreState`）、代码规范化、A股/港股交易日历、多源故障切换与退避调度器（`QuoteEngine`）、6 种菜单栏展示格式化。
- `crates/paneye-providers`：可插拔行情数据源实现（腾讯财经、东方财富、新浪财经），含 GBK/GB18030 解码、港股实时前缀（`r_hk...` / `rt_hk...`）与离线 fixture 单测。
- `crates/paneye-store`：本地 JSON 原子持久化（`~/Library/Application Support/PanEye/`）、损坏自动备份与默认回退、macOS `LaunchAgents` 开机自启配置。
- `crates/paneye-app`：基于 `gpui-kit = "=0.13.0"` 与 `gpui-tray = "0.3.0"` 的 macOS 菜单栏应用，含自选列表、实时闪烁、Sparkline、Canvas 自绘分时/5分/日/周/月 K 线与均线十字光标、搜索添加、设置与免责声明页。

更多设计与调研细节见 [docs/README.md](docs/README.md)、[docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) 与 [docs/RESEARCH.md](docs/RESEARCH.md)。

---

## 环境要求

- **操作系统**：macOS（Menu Bar 常驻）
- **Rust 工具链**：`1.100.1`（仓库根目录已通过 `rust-toolchain.toml` 锁定）

---

## 常用命令

```bash
# 运行全部单元测试与离线接口 fixture 测试
cargo test --workspace

# 命令行端到端校验实时行情、分时、K线与搜索接口
cargo run -p paneye-app -- --check-quotes

# 启动菜单栏应用（首次编译 GPUI 依赖耗时约 5-10 分钟）
cargo run -p paneye-app
```
