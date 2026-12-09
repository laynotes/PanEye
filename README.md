简体中文 | [English](README.en.md)

# 盘眼 PanEye

A股 / 港股桌面看盘助手（支持 **macOS 菜单栏** 与 **Windows 系统托盘 + 置顶桌面悬浮条**），基于 **Rust + GPUI Kit (`=0.13.0`) + `gpui-tray`** 构建，点开即看自选行情、分时走势与 K 线图表。

> **合规与免责声明（使用前请阅读）**
> 1. 行情数据来自公开可访问的第三方网页接口（腾讯财经、东方财富、新浪财经），**非交易所授权行情**。
> 2. 数据可能存在延迟、错误或中断，仅供参考，**不构成任何投资建议**。
> 3. 本项目仅供个人学习与非商业研究使用；**商业用途需自行获取交易所或持牌机构授权行情源**。
> 4. 本项目不提供、存储或转售任何行情数据，仅提供本地客户端软件；数据源接口已抽象为可插拔 trait（`QuoteProvider` / `ChartProvider` / `SearchProvider`），支持自行接入授权源。

---

## 核心功能

- **常驻看盘入口（macOS / Windows 双平台原生适配）**
  - **macOS**：以 `Accessory` 模式运行，不占 Dock 图标；采用原生 AppKit `NSStatusItem` 状态栏，支持 20×20 `@2x` 彩色状态圆点与红涨绿跌实时文字，默认靠右停靠并支持 `⌘` 拖动调整与靠右复位。
  - **Windows**：系统托盘 32×32 PanEye 应用图标（左键打开或收起主看板，点看板外收起；悬停查看行情摘要，右键提供开关悬浮条/重置位置/设置/退出菜单）+ 默认停靠右下角的 **置顶桌面悬浮条（Floating Mini Bar）**（`WS_EX_TOOLWINDOW | WS_EX_TOPMOST`，不占任务栏，支持自由拖拽、跟随模式/极简省宽与透明度调节）。
  - 支持 **5 种可切换展示模式**：领涨股（默认）、单股锁定、轮播、大盘指数、自选均值。
- **304pt 轻量弹出面板**
  - 鼠标点击菜单栏项即在光标附近弹出面板，失焦或按 `Esc` 自动关闭。
  - **自选列表**：显示交易状态、当前活跃数据源、同步时间与手动刷新按钮；支持价格变动闪烁提示（450ms）、24 点迷你分时 Sparkline、按添加顺序或涨跌幅降序排序。
  - **个股详情与 Canvas 自绘图表**：展示今开、最高、最低、昨收、成交量与成交额；支持 **分时 / 5分 / 日K / 周K / 月K** 切换；日/周/月/5分 K 线内置 **MA5 / MA10 / MA20** 均线，分时图含均价线与昨收虚线，支持鼠标悬停十字光标与数据浮窗。
  - **搜索与自选管理**：主用东方财富联想接口并回退腾讯 Smartbox，支持中文名称及多种代码格式（如 `600519`、`sh600519`、`600519.SH`、`00700`、`00700.HK`、`HSI`），回车快速添加。
- **多数据源故障切换与智能轮询**
  - 支持 **腾讯财经**（港股实时 `r_hk` 前缀）、**东方财富**、**新浪财经**（港股实时 `rt_hk` 前缀，需 `Referer`）。
  - 连续失败 3 次自动切换至备用数据源，采用指数退避（1s → 2s → 4s → … → 上限 60s），支持主备价格偏差超过 `0.5%` 时标记 `suspect` 提醒。
  - 内置 A 股 / 港股交易时段与节假日日历（`holidays.json`）：盘中按设置间隔（2/3/5/10s）轮询，午休自动降频至 30s，收盘/休市降至 60s。
- **本地持久化与系统集成**
  - macOS 保存至 `~/Library/Application Support/PanEye/`，Windows 保存至 `%APPDATA%\PanEye\`，均采用 JSON 原子写入与损坏 `.bak` 自动回退。
  - 支持跟随系统 / 深色 / 浅色外观；开机自启在 macOS 下管理 `LaunchAgents`（`io.paneye.app.plist`），Windows 下写入注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`。

详细功能介绍见 [功能说明文档 (docs/FEATURES.md)](docs/FEATURES.md)。

---

## 架构概览

工作区按职责拆分为四个 crate（核心逻辑与 UI 彻底解耦，为后续 v2 三栏大图表主窗口保留复用基础）：

| Crate | 职责 |
|---|---|
| [`crates/paneye-core`](crates/paneye-core) | 零 UI 依赖的核心领域模型（`Quote`、`Candle`、`MinutePoint`、`CoreState`、`AppSettings`）、代码规范化、A股/港股交易日历、多源故障切换与退避引擎（`QuoteEngine`）、6 种菜单栏格式化 |
| [`crates/paneye-providers`](crates/paneye-providers) | 可插拔数据源实现（腾讯财经、东方财富、新浪财经），含 GBK/GB18030 解码、港股实时前缀映射、搜索回退与离线 fixture 单测 |
| [`crates/paneye-store`](crates/paneye-store) | 本地 JSON 原子持久化（`watchlist.json`、`settings.json`）、损坏自动备份回退、跨平台数据路径与开机自启（macOS `LaunchAgents` / Windows 注册表） |
| [`crates/paneye-app`](crates/paneye-app) | 基于 `gpui-kit = "=0.13.0"` 与 `gpui-tray = "0.3.0"` 的桌面应用，平台层按 [`src/macos/`](crates/paneye-app/src/macos) 与 [`src/windows/`](crates/paneye-app/src/windows) 隔离，共享全部面板与 Canvas 图表视图 |

---

## 环境要求

- **操作系统**：macOS 15+ 或 Windows 10/11（Windows 需 **MSVC** 工具链与 Windows SDK，不支持 GNU）
- **Rust 工具链**：`1.100.1`（仓库根目录已通过 [rust-toolchain.toml](rust-toolchain.toml) 锁定）

> 说明：编译 `gpui-pre-macros` 依赖 `trim_prefix_suffix` 等较新标准库特性，请确保通过 `rustup` 使用 `rust-toolchain.toml` 指定的 `1.100.1` 工具链。

---

## 快速开始

```bash
# 1. 运行全部单元测试与离线接口 fixture 测试
cargo test --workspace

# 2. 命令行端到端校验实时行情、6 种菜单栏格式、分时、K线与搜索接口（需要联网）
cargo run -p paneye-app -- --check-quotes

# 3. 启动桌面应用（首次编译 GPUI 依赖约需 5-10 分钟）
cargo run -p paneye-app

# 4. 打包 macOS .app 与 .dmg 安装包（输出至 dist/macos/）
./scripts/macos/package.sh
# 可选：构建通用二进制并签名公证
# ./scripts/macos/package.sh --arch universal --sign "Developer ID Application: ..." --notarize-profile paneye-notary
```

```powershell
# 5. 在 Windows (PowerShell + MSVC) 上打包便携版 .zip 与可选 Inno Setup 安装包（输出至 dist\windows\）
.\scripts\windows\package.ps1
# 如未安装 Inno Setup 6，仅打包便携目录与 zip：
# .\scripts\windows\package.ps1 -NoInstaller
```

### 本地数据与日志路径

- **macOS**：
  - 配置与自选股：`~/Library/Application Support/PanEye/`（`watchlist.json`、`settings.json`）
  - 崩溃日志：`~/Library/Logs/PanEye/panic.log`
  - 开机自启配置：`~/Library/LaunchAgents/io.paneye.app.plist`
- **Windows**：
  - 配置与自选股：`%APPDATA%\PanEye\`（`watchlist.json`、`settings.json`）
  - 崩溃日志：`%LOCALAPPDATA%\PanEye\Logs\panic.log`
  - 开机自启配置：`HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`（键名 `PanEye`）

---

## 文档索引

| 文档 | 语言 | 说明 |
|---|---|---|
| [README.md](README.md) / [README.en.md](README.en.md) | 中文 / English | 项目概览、快速开始与目录说明 |
| [docs/FEATURES.md](docs/FEATURES.md) / [docs/FEATURES.en.md](docs/FEATURES.en.md) | 中文 / English | 完整功能说明、界面交互、代码格式、数据源与配置详解 |
| [docs/README.md](docs/README.md) / [docs/README.en.md](docs/README.en.md) | 中文 / English | 开发索引、架构设计决策与技术踩坑记录 |
| [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) | 中文 | v1 产品需求规格说明与里程碑规划 |
| [docs/RESEARCH.md](docs/RESEARCH.md) | 中文 | GPUI Kit 评估与免费实时行情接口实测报告 |
| [docs/prototype.html](docs/prototype.html) | 中文 | v1 菜单栏交互原型（纯静态单文件，可直接在浏览器打开） |

---

## 开源协议

本项目基于 [Apache-2.0](LICENSE) 协议开源。
