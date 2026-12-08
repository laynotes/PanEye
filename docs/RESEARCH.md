# 看盘助手技术调研：Rust + GPUI-kit + 免费行情源

调研时间：2026-12-08 14:38–14:42 Asia/Shanghai。行情接口均用 `curl` 实测；GPUI-kit 事实来自官网、官方仓库、crates.io、docs.rs。
注意：两个子任务的 `web_search` 均返回 HTTP 402（账户余额不足），故未做搜索引擎检索，改用直连端点与官方文档取证。

---

## 第一部分：GPUI-kit 可行性

### 结论
**适合本项目。** 看盘助手需要的「高频表格 + K 线/分时 + 多窗口 + 自定义绘制 + 主题」恰好是它的强项，并且有 Longbridge 自家商业桌面客户端背书。主要风险是 crate 年轻（2026-09 首次发布）、版本节奏快、破坏性变更频繁、Linux 需 Vulkan。

### 关键事实
- **不是 Zed 官方项目，也不是 GPUI 的 fork**：由 Longbridge（`github.com/longbridge/gpui-kit`，核心作者 @huacnlee）开发，构建在 Zed GPUI 之上，通过 `gpui-pre-*` 系列发布未修改的 Zed GPUI 快照。
- **许可**：框架 Apache-2.0（可商用、无 copyleft）；文档/插图 CC BY 4.0；打包字体需自带字体许可证。
- **版本**：crates.io 最新 `0.13.0`（2026-12-07），约每周一版；总下载约 77.7 万。GitHub 约 22k stars，非常活跃。官网文档落后于 crates.io（官网还显示 0.12.0），以 crates.io/docs.rs 为准。
- **成熟度标签**：桌面 macOS/Windows/Linux = Stable；WASM = Showcase only；Mobile = Experimental。
- **平台要求**：macOS 15+；Windows 10+ 仅 MSVC（不支持 GNU）；Linux 需一堆系统库 + 运行时 Vulkan 驱动；Rust ≥ 1.92。
- **技术栈**：保留状态 + 声明式渲染（类似 Elm/React，不是 egui 即时模式）；CSS 风格链式样式；`Entity<T>` + `Context` + `Task`；`use gpui_kit::*` 同时拿到 GPUI 本体。

### 与看盘直接相关的能力
- **图表**：内置 Candlestick（K 线）、Line、Bar、Area、Pie、Radar、Sankey；坐标轴、网格、参考线（可做昨收线）、tooltip、图例、自动主题。v0.12 专门优化过 K 线绘制性能。
- **自定义绘制**：`gpui_kit::base::plot`（ScaleLinear/ScaleBand、Bar/Line/Area/Pie/Arc、`#[derive(IntoPlot)]`、CrossLine/Dot）、底层 `Canvas` / `paint_quad` / `paint_path` / `PathBuilder`——分时图、五档深度、资金流都能画。
- **表格**：`DataTable` 虚拟滚动、列宽调整/移动/固定、排序筛选、自定义单元格，宣称十万级行；另有 `VirtualList` / `UniformList`。
- **CJK 字体**：桌面直接用系统字体按名引用（CoreText/DirectWrite/fontconfig），无需打包；也可打包子集。
- **多窗口**：共享 Entity + `cx.observe` 同步；`open_window` 在 0.13 已改为异步返回 `Task<Result<...>>`。
- **网络/异步**：`cx.spawn` / `background_spawn`，内置 `gpui_kit::http_client`（支持代理环境变量），REST 轮询可直接用。
- **测试**：内置 `gpui_kit::test` 无头 UI 集成测试。
- **生态**：75+ 组件、Dock（布局可序列化）、Editor、Markdown、WebView、38 套主题；官方提供 `npx skills add longbridge/gpui-kit` 辅助 AI 生成 UI 代码。

### 替代框架对比（简）
- **Tauri**：Web 前端，生态最成熟、跨平台最省心，但内存/体积与大表格性能不如纯 Rust。
- **egui**：最易上手，适合工具型面板，但 CJK 需自配字体、复杂状态和十万行表格更费力。
- **iced**：Elm 架构，组件较少。
- **原生 Zed GPUI**：无稳定 crate 发布、无组件库。
- GPUI-kit 的甜点区正是「Rust 原生 + 密集数据表格 + 图表 + 主题/多窗口 + 接受跟随上游节奏」。

### 落地建议
`gpui-kit = "=0.13.0"` 锁定精确版本 + 提交 `Cargo.lock`；先做 2 周 spike 验证：K 线图 + 万行虚拟表格 + CJK 字体回退 + 异步行情流。

主要 URL：https://gpui-kit.com/ · https://gpui-kit.com/docs/faq · https://gpui-kit.com/docs/getting-started · https://gpui-kit.com/docs/comparison · https://gpui-kit.com/component/chart · https://gpui-kit.com/component/plot · https://gpui-kit.com/component/data-table · https://gpui-kit.com/docs/task · https://gpui-kit.com/docs/packaging · https://gpui-kit.com/releases/ · https://github.com/longbridge/gpui-kit · https://crates.io/crates/gpui-kit · https://docs.rs/gpui-kit/0.13.0/gpui_kit/

---

## 第二部分：免费实时行情接口（均已实测）

### 汇总对比

| 源 | 代码格式 | 编码 | 鉴权 | A股实时 | 港股实时 | 备注 |
|---|---|---|---|---|---|---|
| 腾讯 qt.gtimg.cn | `sh600519` / `r_hk00700` | GBK | 无 | ✅ | ✅（必须用 `r_` 前缀） | 批量最简单 |
| 东方财富 push2 | `secid=1.600519` / `116.00700` | UTF-8 JSON | 无 | ✅ | ✅（f86 与当前同步） | 字段规范，K线/分时齐全 |
| 新浪 hq.sinajs.cn | `sh600519` / `rt_hk00700` | GB18030 | **强制 Referer** | ✅ | ✅（必须用 `rt_` 前缀） | 不支持北交所，高频会封 IP |

**关键更正**：网上常见「港股免费源普遍延迟 15 分钟」的说法，实测是**用错了代码前缀**：
- 腾讯 `hk00700` → 14:27（延迟约 15 分钟）；`r_hk00700` → 14:42（实时，可与其他代码批量混用）
- 新浪 `hk00700` → 14:19（延迟）；`rt_hk00700` → 14:41:49（实时）
- 东方财富 `116.00700` → `f86` 时间戳与当前相差 2 秒（实时）

### 1. 腾讯财经（推荐作主源）
```
https://qt.gtimg.cn/q=sh600519,r_hk00700,r_hk09988,sz000001,bj920002
```
- 无 key / 无登录 / 无 Referer / 无 Cookie，桌面直连；实测 `access-control-allow-origin: *`。
- 返回 GBK 的 `v_代码="1~贵州茅台~600519~...";`，`~` 分隔，**多代码一次请求**。
- A股字段（1 起）：1=市场(1沪/0深)、2=名称、3=代码、4=现价、5=昨收、6=今开、7=成交量(手)、8/9=外盘/内盘、10–29=五档买卖、31=时间(`20261208144206`)、32=涨跌额、33=涨跌幅%、34=最高、35=最低、37=成交量(手)、38=成交额(万)、39=换手率、40=PE、42/43=最高/最低、44=振幅、45=流通市值(亿)、46=总市值(亿)、47=PB、48=涨停、49=跌停、50=量比、52=均价。
- 港股 `r_` 前缀字段：1=100、2=名称、3=代码、4=现价、5=昨收、6=今开、7=成交量、31=`2026/12/08 14:42:05`、32=涨跌额、33=涨跌幅、34=最高、35=最低、37=成交额、45/46=市值、47=英文名、49/50=52周高低。
- K线：`https://web.ifzq.gtimg.cn/appstock/app/fqkline/get?param=sh600519,day,,,10,qfq`
- 分时：`https://web.ifzq.gtimg.cn/appstock/app/minute/query?code=sh600519`

### 2. 东方财富（推荐作 JSON 主源 / K线源）
```
实时: https://82.push2.eastmoney.com/api/qt/stock/get?secid=116.00700&fields=f43,f44,f45,f46,f47,f48,f57,f58,f59,f60,f86,f116,f117,f162,f167,f168,f169,f170
批量: https://push2.eastmoney.com/api/qt/ulist.np/get?secids=1.600519,116.00700,0.000001&fields=f12,f13,f14,f2,f3,f4,f6
列表: https://push2.eastmoney.com/api/qt/clist/get?pn=1&pz=5&po=1&fid=f3&fs=m:0&fields=f12,f13,f14,f2
K线: https://push2his.eastmoney.com/api/qt/stock/kline/get?secid=1.600519&klt=101&fqt=1&beg=20260101&end=20500101&fields1=f1,f2,f3,f4,f5,f6&fields2=f51,f52,f53,f54,f55,f56,f57,f58,f59,f60,f61
分时: https://push2his.eastmoney.com/api/qt/stock/trends2/get?secid=1.600519&fields1=f1,f2,f3,f4,f5,f6,f7,f8&fields2=f51,f52,f53,f54,f55,f56,f57,f58&iscr=0&ndays=1
```
- 无需 `ut`/`cb`/token，UTF-8 JSON，实测 `ACAO:*`。
- 价格统一除以 `10^f59`（A股 f59=2→/100；港股 f59=3→/1000）。
- 字段：f43 现价、f44 高、f45 低、f46 开、f47 量(手)、f48 额(元)、f57 代码、f58 名称、f59 小数位、f60 昨收、f86 epoch 秒、f116 总市值、f117 流通市值、f162 PE动、f167 PB、f168 换手率、f169 涨跌额、f170 涨跌幅。
- K线 `klt=101` 日线、`fqt=1` 前复权；klines 每项：日期,开,收,高,低,量,额,振幅,涨跌%,涨跌额,换手率。
- secid：沪 `1.`、深 `0.`、港 `116.`、北交所 `0.920xxx`（旧 `0.430047` 已切换代码）。
- 注意：`push2.eastmoney.com` 本机偶发空响应，建议配置数字子域 `82.push2.eastmoney.com` 等并重试。

### 3. 新浪财经（交叉校验 / 备选）
```
https://hq.sinajs.cn/list=sh600519,rt_hk00700
必须带: Referer: https://finance.sina.com.cn
```
- 无 Referer 实测返回 `Forbidden`（403）。
- A股 `var hq_str_sh600519="名称,今开,昨收,现价,最高,最低,买一,卖一,成交量(股),成交额(元),...,日期,时间,00,";`
- 港股 `rt_hk00700`：0=英文名、1=中文名、2=开、3=昨收、4=高、5=低、6=现价、7=涨跌额、8=涨跌幅、9=买、10=卖、11=成交额、12=成交量、15/16=52周高低、17=日期、18=时间。
- **不支持北交所**（`bj430047` 返回全 0）；重复请求会封 IP；无 CORS 头。

### 4. 其他来源（不推荐作主源）
- **Yahoo Finance**：`https://query1.finance.yahoo.com/v8/finance/chart/0700.HK?interval=1d&range=5d` 无需 key，可作港股备用，ToS 灰色。
- **雪球**：需 `xq_a_token` Cookie，实测 403 IP Blacklisted。
- **富途 OpenAPI**：需 OpenD 网关 + 牛牛号登录；A股 LV1 仅境内认证用户，**不是匿名免费方案**。
- **Tushare**：需 token + 积分；**AkShare**：代码 MIT 但数据声明「仅用于学术研究，不可商用」。
- **Alpha Vantage / Twelve Data**：需 key，免费额度有限。
- **HKEX 官方**：实时行情是授权付费服务，widget token 轮换，无免费无 key 方案。
- **WebSocket**：未找到可靠的公开免费 WS；东方财富 `ws.pushtoken.eastmoney.com` 探测无数据。**按 HTTP 轮询设计**。

### 法律与实践注意
- 国内接口均为**非官方抓取**，无 SLA、无授权，ToS 通常禁止商业再分发；README 必须声明风险并允许用户替换数据源。
- 编码：腾讯 GBK、新浪 GB18030（Rust 用 `encoding_rs` 解码）；东财 UTF-8。
- 限频：单进程 1–2 请求/秒，自选股合并批量请求，失败指数退避（1s→2s→4s→…上限 60s）。
- 交易时段 3–5 秒轮询，非交易时段 30–60 秒或停；K 线按日缓存本地；UI 显著标注「行情延迟/非官方源」。
- 统一数据结构：`Quote { symbol, name, price, prev_close, open, high, low, volume, amount, change, pct, ts, source, delayed_flag }`，每个源独立失败计数，连续失败切源。

---

## 建议的项目骨架
```
gpui-kit = "=0.13.0"
encoding_rs   # 腾讯 GBK / 新浪 GB18030
reqwest       # 或 gpui_kit::http_client
serde_json    # 东方财富
tokio         # 轮询调度
```
模块：`data/`（provider trait: Tencent / Eastmoney / Sina + 故障切换）、`models/`（Quote、Kline）、`ui/`（watchlist DataTable、分时/K线 Chart、多窗口）、`cache/`（本地 K 线落盘）。

**一句话结论**：GPUI-kit 可用且契合度高；免费实时行情有，A股和港股都能做到准实时，但全是非官方接口——腾讯用 `r_hk00700`、新浪用 `rt_hk00700` 是拿到港股实时数据的关键，东方财富适合做 JSON 主源和 K 线源。
