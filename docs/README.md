# 盘眼 PanEye — 项目索引

A股 / 港股 看盘助手 · Rust + GPUI Kit · 开源

---

## 一、先看这里

**你想看效果** → 双击 [prototype.html](prototype.html)（v1 菜单栏形态，打开即展开面板）

**你想看需求** → [REQUIREMENTS.md](REQUIREMENTS.md)（需求规格：用户故事、功能清单、优先级、里程碑、风险）

**你想看接口** → [RESEARCH.md](RESEARCH.md)（腾讯/东财/新浪 免费实时行情接口实测报告，含字段映射表）

**你想看代码** → [menubar-demo/](menubar-demo/)（GPUI Kit + gpui-tray 可运行验证 demo）

---

## 二、两种产品形态

这个项目有**两个界面形态**，不是二选一，是分工：

| | v1 菜单栏形态 | v2 三栏主窗口 |
|---|---|---|
| **用途** | 高频「瞄一眼」，一天几十次，每次 3 秒 | 低频「认真看」，大图表、盘口、多股对比 |
| **原型** | [prototype.html](prototype.html) | [prototype-desktop.html](prototype-desktop.html) |
| **需求** | [REQUIREMENTS.md](REQUIREMENTS.md) | — |
| **设计** | 见本文档下方 | [DESIGN-desktop.md](DESIGN-desktop.md) |
| **状态** | **v1 先做这个** | 保留，v1 代码结构里为它留好口子 |
| **截图** | ![v1](shots/v1-menubar-list.png) | ![v2](shots/v2-desktop.png) |

两者共享同一份 `paneye-core`（数据/provider/轮询/自选列表），只有 UI 壳不同。

> **为什么要两个都给**：只做三栏窗口，满足不了「瞄一眼」这个最高频场景（开软件的成本太高）；
> 只做菜单栏，满足不了「看走势」这个深度场景（300pt 面板画不了像样的 K 线）。
> 但 v1 阶段**只交付菜单栏** —— 把一件事做到位，比两个半成品都强。

---

## 三、v1 菜单栏形态

![菜单栏列表](shots/v1-menubar-list.png)

菜单栏右侧常驻一项，显示自选里涨跌最显著的股票；点击展开 304pt 面板查看全部自选；点某行进入个股详情（分时/K线）。

### 关键设计决策

**1. 为什么默认「领涨股」而不是「全部自选」**
菜单栏右侧可用宽度约 450–500pt（还要扣掉系统 WiFi、电池、时钟）。8 只股票并列需要 700pt+，会把系统图标挤走。所以一个位 + 领涨股，点开才看全部。6 种显示模式见 REQUIREMENTS.md §3.1。

**2. 为什么菜单栏文字用 ▲▼ 而不是红绿**
平台硬限制：`gpui-tray` 的 macOS 后端只调用 `NSStatusBarButton::setTitle()`，不接受 `NSAttributedString`，**无法给菜单栏文字上色**。
v1 用箭头符号（零成本、跨深浅色稳）。v1.1 可用 `Icon::from_rgba()` 把彩色文字渲染成宽位图贴上去——已实测 160×36 @2x 位图能正常显示。

**3. 为什么面板不能精确对齐到图标**
`gpui-tray` 没暴露状态项在屏幕上的坐标（无 `frame/position/rect` API）。实际做法：点击时用 `NSEvent::mouseLocation()` 取鼠标全局坐标定位面板。原型里那个小箭头是理想效果，真实版本会有偏差。

**4. 为什么小面板的图表要自绘 Canvas 而不是用 `gpui-kit::component::chart`**
`chart` 组件是为大窗口设计的（坐标轴 + 网格 + 刻度标签齐全），塞进 300×132pt 会拥挤重叠。小面板用底层 `Canvas` + `paint_path` 自绘（约 150 行），坐标映射复用 `base::plot` 的 `ScaleLinear`。大图表留给 v2，那里用 `chart` 正合适。

### 面板结构

```
┌──────────────────────────────┐
│ ● 实时  腾讯   15:23:52   ⟳  │  状态头 40pt
├──────────────────────────────┤
│ 贵州茅台                       │
│  SH600519   1680.21  +1.27%  │  每行 44pt
│ 腾讯控股                       │
│  HK00700     612.42  -0.84%  │
│ ⋮ 最多 6 行，超出滚动          │
├──────────────────────────────┤
│ 🔍 添加    ⚙ 设置    ⏻ 退出   │  工具条 36pt
└──────────────────────────────┘
```

点行 → 切到详情视图：大字现价 + 6 项指标 + 周期切换（分时/5分/日K/周K/月K）+ Canvas 图表 + 返回。

![个股详情](shots/v1-menubar-detail.png)
![K线](shots/v1-menubar-kline.png)
![多股极简模式](shots/v1-menubar-multi.png)

### 交互
- 点菜单栏项开/合面板
- 点面板外部 / 按 Esc → 关闭（模拟真实菜单栏应用的失焦关闭）
- 价格每 2s 跳动，变动的行闪一下
- 红涨绿跌 `#f0454b` / `#22b07d`（A股港股习惯，与美股相反）

---

## 四、技术可行性 —— 已验证

不是 PPT 可行性，是**实际编译并跑起来验证过**的。

| # | 验证项 | 结果 |
|---|---|---|
| 1 | gpui-kit 0.13.0 + gpui-tray 0.3 依赖树编译 | ✅ 809 个包，单一 gpui-pre 0.3.16，无版本分裂 |
| 2 | 菜单栏项创建、进程常驻 | ✅ |
| 3 | `set_title` 动态刷新涨跌幅 | ✅ 连续 5 次全 Ok |
| 4 | 多个 Tray 实例并存 | ✅ 3 个并存稳定 |
| 5 | 160×36 @2x 宽位图作彩色文字替代 | ✅ |
| 6 | `ActivationPolicy::Accessory` 隐藏 Dock 图标 | ✅ |
| 7 | `open_window(PopUp + Transparent + Client)` 弹面板 | ✅ |
| 8 | `on_activate` 替代原生 menu（点击直接弹自定义面板） | ✅ 关键：不设 `.menu()` |
| 9 | `NSEvent::mouseLocation()` 取屏幕坐标定位面板 | ✅ |
| 10 | `observe_window_activation` + `remove_window()` 失焦关闭 | ✅ |

**可运行 demo**：[menubar-demo/](menubar-demo/) —— 完整菜单栏看盘应用骨架（模拟数据），`cargo run` 可启动。

### 三个必须知道的坑

**① Rust 版本必须 ≥ 1.100.1**
本机 1.98.1 编译 `gpui-pre-macros` 会失败：
```
error[E0658]: use of unstable library feature 'trim_prefix_suffix'
  --> derive_inspector_reflection.rs:169
```
该 API 在 1.98 仍未稳定。gpui-kit 0.12 和 0.13 都有此问题，**升级 toolchain 是唯一解**。项目已带 `rust-toolchain.toml`。

**② 首次编译极重**
debug target 目录 **4.7G**，编译 5–10 分钟。这是 GPUI 的固有代价，不是配置问题。

**③ `open_window` 闭包参数不能与外层 `cx` 同名**
```rust
// ✗ E0521 / E0501
gpui_kit::open_window(opts, cx, |_w, _cx| cx.new(...))
// ✓
gpui_kit::open_window(opts, cx, |_w, wcx| wcx.new(|_| Panel))
```
0.13.0 起 `open_window` 是异步的，返回 `Task`，必须 `.detach()`。

---

## 五、免费实时行情接口

详见 [RESEARCH.md](RESEARCH.md)。三个源全部无 key、无登录、实测可用：

| 源 | 实测时效 | 格式 | 备注 |
|---|---|---|---|
| **腾讯** `qt.gtimg.cn` | A股实时 / **港股 `r_` 前缀实时** | GBK，纯文本 | 批量合并，首选 |
| **东财** `82.push2.eastmoney.com` | A股+港股均实时（差 1–2s） | UTF-8 JSON | 主 JSON 源、K线源 |
| **新浪** `hq.sinajs.cn` | **`rt_hk` 前缀实时** | GB18030 | 必须带 `Referer`，有封 IP 风险，作交叉校验 |

> **重要更正**：网上「港股免费源普遍延迟 15 分钟」的说法，是因为代码前缀写错了。
> 腾讯要 `r_hk00700`（不是 `hk00700`），新浪要 `rt_hk00700`（不是 `hk00700`），东财用 `secid=116.00700`。
> 加了前缀就是实时。实测腾讯 `r_hk00700` 时间戳与当前差 1 秒。

**无可靠免费 WebSocket** → 按 HTTP 轮询设计（交易时段 3–5s，非交易时段停或 60s）。

---

## 六、合规（不可省）

- 数据来自公开可访问的第三方网页接口，**非交易所授权行情**
- 可能延迟、出错、中断，**不构成投资建议**
- 仅供个人学习与非商业使用；商业使用需自行获取授权
- 本项目不提供任何数据，只提供软件
- 数据源做成可插拔 trait，用户可自行接入持牌行情源

面板状态栏常驻「非官方数据源」小字，README 首屏同样声明。

---

## 七、下一步

| 里程碑 | 内容 | 预估 |
|---|---|---|
| **M0 spike** | 菜单栏项 + 动态 title + 点击弹面板 + 失焦关闭 + 腾讯真实数据接一只股票 | 2–3 天 |
| **M1 MVP** | 自选读写（JSON）、批量轮询、列表视图、红涨绿跌、状态栏、免责声明 | 1.5 周 |
| **M2 可用** | 详情视图（自绘分时 + 日K）、周期切换、搜索添加、设置页、交易时段判断 | 2 周 |
| **M3 打磨** | sparkline、价格闪烁、多源切换、失败退避、开机自启、签名打包、README/GIF | 1.5 周 |
| **M4 扩展** | 通知提醒、五档盘口、分组、v2 三栏主窗口 | 选做 |

**v1 明确不做**：Windows/Linux、交易下单、全市场扫描、云同步、账号体系。

---

## 八、文件清单

```
FuckOldA/
├── README.md                     ← 本文件：项目索引
├── REQUIREMENTS.md               ← v1 菜单栏形态需求规格
├── RESEARCH.md                   ← 免费行情接口调研 + GPUI Kit 框架评估
├── DESIGN-desktop.md             ← v2 三栏主窗口设计说明
├── prototype.html                ← v1 菜单栏形态原型（可交互）
├── prototype-desktop.html        ← v2 三栏主窗口原型（可交互）
├── menubar-demo/                 ← GPUI Kit 可运行验证代码
│   ├── Cargo.toml
│   ├── rust-toolchain.toml       ← 锁定 1.100.1
│   └── src/main.rs
└── shots/                        ← 原型截图
    ├── v1-menubar-list.png
    ├── v1-menubar-detail.png
    ├── v1-menubar-kline.png
    ├── v1-menubar-multi.png
    └── v2-desktop.png
```

两个原型都是单文件 HTML、无外部依赖、纯模拟数据、不请求任何网络接口、双击即开。
