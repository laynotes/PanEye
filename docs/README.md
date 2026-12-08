简体中文 | [English](README.en.md)

# 盘眼 PanEye — 开发与架构文档索引

A股 / 港股 macOS 菜单栏看盘助手 · Rust + GPUI Kit (`=0.13.0`) + `gpui-tray` · Apache-2.0

---

## 一、文档导航

- **项目总览**：[中文 README](../README.md) · [English README](../README.en.md)
- **功能说明**：[中文功能说明](FEATURES.md) · [English Feature Guide](FEATURES.en.md)
- **交互原型**：[prototype.html](prototype.html)（单文件静态 HTML，纯模拟数据，双击即可在浏览器体验 v1 菜单栏面板）
- **需求规格**：[REQUIREMENTS.md](REQUIREMENTS.md)（用户故事、功能拆解、里程碑与 v2 三栏主窗口规划）
- **接口调研**：[RESEARCH.md](RESEARCH.md)（GPUI Kit 评估与腾讯/东财/新浪免费实时行情接口字段实测报告）

---

## 二、两种产品形态规划

| | v1 菜单栏形态（已实现） | v2 三栏主窗口（架构预留） |
|---|---|---|
| **定位** | 高频「瞄一眼」，点击即看自选涨跌、分时与 K 线 | 低频「深度看盘」，大图表、盘口、多股对比 |
| **实现状态** | 已在 [`crates/paneye-app`](../crates/paneye-app) 交付 | `paneye-core` / `paneye-store` 零 UI 耦合预留，工具条预留入口 |

核心领域状态（`CoreState`）、行情引擎（`QuoteEngine`）、交易日历（`TradingCalendar`）及持久化（`paneye-store`）均不依赖 GPUI，可直接复用于未来的 v2 主窗口壳层。

---

## 三、关键设计与技术约束

### 1. 为什么状态栏使用圆点图标 + 箭头文字
`gpui-tray` 的 macOS 后端仅调用 `NSStatusBarButton::setTitle()`，不接受 `NSAttributedString`，因此无法给菜单栏文字直接上色。PanEye 通过：
- `Icon::from_rgba` 绘制 20×20 `@2x` 非模板彩色状态圆点（红涨 `#f0454b` / 绿跌 `#22b07d` / 灰平或离线）
- 标题文字配合 `▲` / `▼` / `—` 箭头符号

### 2. 面板定位与失焦关闭
- `gpui-tray` 未暴露系统状态项屏幕矩形，因此左键点击不挂原生 `.menu()`，而是通过 `.on_activate_with(...)` 结合 `NSEvent::mouseLocation()` 获取光标位置，并在菜单栏下方弹出 `304pt` 宽的 `WindowKind::PopUp` 透明圆角窗口。
- 面板通过 `observe_window_activation` 监听失焦自动关闭，并绑定 `Esc` 键关闭。

### 3. 为什么小面板使用 `Canvas` 自绘图表
`gpui_kit::component::chart` 面向大窗口设计（带完整坐标轴与网格标签），在 `304pt` 宽的浮层中容易拥挤重叠。因此 `crates/paneye-app/src/views/chart_canvas.rs` 基于 `gpui_kit::canvas`、`PathBuilder` 与 `ScaleLinear` 自绘迷你 Sparkline、分时图与 K 线图（含 MA5/MA10/MA20 与悬停十字光标）。

### 4. 编译与开发注意事项

- **Rust 工具链锁定 `1.100.1`**：仓库根目录 [rust-toolchain.toml](../rust-toolchain.toml) 锁定了 `1.100.1`。旧版本（如 1.98.x）编译 `gpui-pre-macros` 会遇到 `E0658: trim_prefix_suffix` 未稳定错误。
- **锁定 `gpui-kit = "=0.13.0"`**：`0.13.0` 起 `open_window` 为异步 API（返回 `Task`，需 `.detach()`）。
- **`open_window` 闭包参数命名**：内层 window context 不能遮蔽外层 `cx`（需使用 `|window, wcx| wcx.new(...)`），避免生命周期借用冲突。
- **首次编译耗时**：首次编译 GPUI 全量依赖树预计需要 5–10 分钟，debug `target/` 体积约数 GB，属正常现象。

---

## 四、免费实时行情源要点

详见 [RESEARCH.md](RESEARCH.md)。当前集成的三家公开源均无需 API Key：

| 数据源 | 实时标识与格式 | 用途 |
|---|---|---|
| **腾讯财经** `qt.gtimg.cn` | GBK 纯文本；港股必须使用 `r_hk` 前缀（如 `r_hk00700`）才是实时 | 默认主源、批量快照、分时/K 线、Smartbox 搜索回退 |
| **东方财富** `82.push2.eastmoney.com` | UTF-8 JSON；`secid` 区分 `1.` 沪 / `0.` 深北 / `116.` 港 | 主 JSON / 5 分钟 K 线 / 名称搜索联想 |
| **新浪财经** `hq.sinajs.cn` | GB18030；港股需 `rt_hk` 前缀，且必须带 `Referer: https://finance.sina.com.cn` | 默认备源 / 交叉校验 |

---

## 五、仓库结构

```text
PanEye/
├── Cargo.toml                  # Workspace 定义与统一依赖版本
├── Cargo.lock
├── rust-toolchain.toml         # 锁定 Rust 1.100.1
├── LICENSE                     # Apache-2.0
├── README.md                   # 中文主说明
├── README.en.md                # 英文主说明
├── assets/
│   └── icon/                   # 应用图标资源（PanEye.icns / PanEye.ico / paneye-icon-1024.png / svg）
├── scripts/
│   ├── generate-icon.py        # 生成 1024px PNG、Windows .ico 与 macOS .icns
│   ├── macos/package.sh        # macOS .app 与 .dmg 打包脚本（输出 dist/macos/）
│   └── windows/
│       ├── package.ps1         # Windows 便携包 .zip 与 Inno Setup 打包脚本（输出 dist/windows/）
│       └── installer.iss       # Inno Setup 6 安装包配置模板
├── crates/
│   ├── paneye-core/            # 领域模型、代码规范化、交易日历、QuoteEngine、菜单栏格式化
│   ├── paneye-providers/       # 腾讯 / 东财 / 新浪实现与离线 fixture 单测
│   ├── paneye-store/           # 原子 JSON 持久化、损坏备份、跨平台路径与开机自启
│   └── paneye-app/             # GPUI Kit + gpui-tray 桌面应用
│       ├── build.rs            # Windows 构建时嵌入 PanEye.ico 与版本信息
│       ├── resources/paneye.rc
│       └── src/
│           ├── macos/          # macOS AppKit 状态栏与定位实现
│           ├── windows/        # Windows Win32 悬浮条样式、DPI 定位与托盘菜单
│           └── views/          # 共享自选列表、详情图表、搜索、设置与悬浮条视图
└── docs/
    ├── README.md               # 中文开发文档索引（本文件）
    ├── README.en.md            # 英文开发文档索引
    ├── FEATURES.md             # 中文功能说明文档
    ├── FEATURES.en.md          # 英文功能说明文档
    ├── REQUIREMENTS.md         # 产品需求规格说明
    ├── RESEARCH.md             # GPUI Kit 与免费行情接口调研报告
    └── prototype.html          # v1 菜单栏静态交互原型
```
