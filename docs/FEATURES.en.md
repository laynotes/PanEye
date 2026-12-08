[简体中文](FEATURES.md) | English

# PanEye — Feature Guide

This document describes all implemented features, user interactions, symbol normalization rules, market data engines, and persistence behavior in **PanEye v1** (macOS menu bar edition).

---

## 1. First Launch & Compliance Prompt

On first launch (when `disclaimer_accepted` in `settings.json` is `false`), clicking the menu bar item opens the **Data Compliance & Disclaimer** view:

1. Quotes come from publicly accessible third-party web endpoints (Tencent Finance, Eastmoney, Sina Finance) and are **not exchange-licensed market data**.
2. Quotes may be delayed, inaccurate, or interrupted, are for reference only, and **do not constitute investment advice**.
3. PanEye is intended strictly for personal learning and non-commercial use; commercial usage requires obtaining licensed feeds directly from exchanges or authorized vendors.
4. PanEye does not provide, store, or resell market data.

Clicking **"我已了解并继续"** ("I Understand & Continue") saves `disclaimer_accepted = true` to `settings.json` and opens the watchlist view. You can revisit the disclaimer at any time under **Settings → About Data & Disclaimer**.

---

## 2. Menu Bar Resident Item

PanEye runs with `ActivationPolicy::Accessory` on macOS—it **does not appear in the Dock** and occupies a single compact status item in the menu bar.

### Status Dot & Directional Arrows

Because `gpui-tray` updates the macOS status item via `NSStatusBarButton::setTitle()` (which does not support `NSAttributedString` text coloring), PanEye conveys price direction with two cues:
- **Left Status Dot**: A 20×20 `@2x` non-template RGBA icon following CN/HK market color convention (red up, green down):
  - Up: `#f0454b` (red)
  - Down: `#22b07d` (green)
  - Flat / Offline: `#8e8e93` (gray)
- **Directional Arrow**: `▲` for up, `▼` for down, `—` for flat.
- **Offline Suffix**: Appends `[离线]` when the network or providers are unavailable.

### Six Menu Bar Display Modes

Switchable on the fly in **Settings**:

| Mode | Behavior | Example |
|---|---|---|
| **Leader (`领涨股`, default)** | Shows the watchlist stock with the largest absolute `%` move | `贵州茅台 +1.27% ▲` |
| **Single (`单股锁定`)** | Locks to a user-selected watchlist symbol (falls back to the first item) | `腾讯 -0.82% ▼` |
| **Rotate (`轮播`)** | Cycles through all watchlist stocks every `3s` / `5s` / `10s` | `宁德时代 +1.45% ▲` |
| **Index (`大盘指数`)** | Shows SSE Composite (`sh000001`) if present, otherwise the first index in the watchlist | `上证 3412.35 +0.42% ▲` |
| **Average (`自选均值`)** | Shows the equal-weighted average percentage change of the watchlist | `自选 +0.87% ▲` |
| **Multi (`多股极简`)** | Shows the first 3 symbols in compact form (first character + `%` change) | `贵+1.3 腾-0.8 宁+1.5` |

Hovering over the status item reveals a tooltip with the full name, code, latest price, and percentage change.

---

## 3. Popover Panel & Navigation

- **Opening & Positioning**: Clicking the menu bar item queries `NSEvent::mouseLocation()` and opens a borderless, transparent-backed **304pt-wide** popover near the cursor, automatically sizing its height to fit the active route and watchlist length.
- **Dismissing**:
  - Click the menu bar item again
  - Click anywhere outside the popover (automatic window deactivation observer)
  - Press `Esc`

---

## 4. Watchlist View (`List`)

### Status Header & Compliance Micro-Bar

- **Status Dot & Market State**: Shows the aggregated market state (`盘前` Pre-open / `实时` Live / `午休` Lunch / `已收盘` Closed / `休市` Holiday) or `离线` (Offline).
- **Active Source**: Displays the active quote source (`腾讯` / `东财` / `新浪`), plus a yellow `suspect` indicator dot if cross-check detects a `> 0.5%` divergence.
- **Timestamp & Refresh**: Shows the last successful sync time (`HH:MM:SS` in `+08:00`) and a manual refresh button (`⟳`).
- **Compliance Micro-Bar**: Permanently displays a discreet non-official data source notice and notes low-frequency polling during non-trading hours.

### Watchlist Rows & Visual Feedback

- Displays up to **6 rows** before scrolling.
- Each row shows: **Name**, **Display Code + Market Badge** (`港` for HK, `指` for Index), **24-point mini sparkline**, **Latest Price**, and **Change % pill** (tabular digits, CN/HK red-up / green-down).
- **Price Flash**: When a poll detects a price change, the row flashes softly for **450ms** (red for up, green for down).
- **Row Actions**:
  - Click a row → open the **Detail** view (also preloads intraday data to populate the sparkline).
  - Hover a row and click `×` to remove it from the watchlist.

### Bottom Toolbar

- `＋ 添加` (Add): Opens the **Search** view.
- `⚙ 设置` (Settings): Opens the **Settings** view.
- `⬚ 主窗口` (Main Window): Placeholder entry for the planned v2 three-column desktop window (displays a notice banner for now).
- `⏻ 退出` (Quit): Closes the tray item and exits the app.

### Default Watchlist

When no `watchlist.json` exists yet (or if it is empty), PanEye loads 8 representative defaults:
- `sh600519` Kweichow Moutai (A-share)
- `hk00700` Tencent Holdings (HK)
- `sz300750` CATL (A-share)
- `hk09988` Alibaba-W (HK)
- `sh000001` SSE Composite Index (Index)
- `sz399001` SZSE Component Index (Index)
- `hkHSI` Hang Seng Index (Index)
- `sh601318` Ping An Insurance (A-share)

---

## 5. Stock Detail & Canvas Charts (`Detail`)

Clicking any row in the watchlist or search results opens the detail view:

### Header & Key Metrics

- Back button (`‹`), stock name, display code, quick **Add / In Watchlist** toggle button, and current market state badge.
- Large current price, change amount, and percentage change.
- **6 Key Metrics**: Open, High, Low, Previous Close, Volume (formatted in lots `手` for A-shares/CN indices and shares `股` for HK, with `万`/`亿` scaling), and Turnover (`成交额`).

### Five Chart Periods & Custom Canvas Rendering

Switchable across **Intraday (`分时`) / 5m (`5分`) / Daily (`日K`) / Weekly (`周K`) / Monthly (`月K`)**:

- **Intraday Chart (`Minute`)**: Price line, average-price line, dashed previous-close baseline, and bottom volume bars.
- **Candlestick Charts (`5m / Day / Week / Month`)**: Solid up/down candlesticks, wicks, **MA5 / MA10 / MA20** moving average lines, and bottom volume bars.
  - Note: For Tencent when 5-minute K-lines are unavailable (e.g., certain HK tickers), PanEye falls back to aggregating intraday minute points into 5-minute candles.
- **Crosshair & Cache**:
  - Hovering over the chart draws a live **crosshair** and tooltip displaying the timestamp/date and price/OHLC details.
  - Charts are cached in memory per `(symbol, period)`, with a Retry button if a network fetch fails.

---

## 6. Search & Symbol Normalization (`Search`)

Typing into the search box queries **Eastmoney Suggest** first and automatically falls back to **Tencent Smartbox**:

- Supports searching by **Chinese company name**, **pinyin/abbreviation**, or **ticker digits**.
- Pressing `Enter` adds the top search result, or directly normalizes and adds valid ticker codes.
- `paneye-core` normalizes common input formats into canonical PanEye symbols:

| Input Examples | Canonical Symbol | Notes |
|---|---|---|
| `600519` / `600519.SH` / `SH600519` | `sh600519` | 6-digit codes starting with `6` → Shanghai (`sh`) |
| `300750` / `000001.SZ` / `sz300750` | `sz300750` / `sz000001` | 6-digit codes starting with `0` or `3` → Shenzhen (`sz`) |
| `920002` / `430047.BJ` | `bj920002` / `bj430047` | 6-digit codes starting with `4`, `8`, or `9` → Beijing (`bj`) |
| `00700` / `700.HK` / `r_hk00700` / `rt_hk00700` | `hk00700` | HK tickers zero-padded to 5 digits; provider real-time prefixes stripped |
| `HSI` / `HSCEI` / `HSTECH` | `hkHSI` / `hkHSCEI` / `hkHSTECH` | Major HK indices |

---

## 7. Settings & Local Persistence (`Settings` & `Store`)

### Available Settings

| Setting | Options | Default |
|---|---|---|
| Menu Bar Display Mode | Leader / Single / Rotate / Index / Average / Multi | Leader |
| Locked Symbol | Any symbol in watchlist (shown in Single mode) | First item |
| Rotate Interval | `3s` / `5s` / `10s` | `5s` |
| Trading Poll Interval | `2s` / `3s` / `5s` / `10s` | `3s` |
| Watchlist Sort Mode | Manual Order / Pct Desc | Manual Order |
| Primary Source | Tencent / Eastmoney / Sina | Tencent |
| Backup Source | Tencent / Eastmoney / Sina | Sina |
| Theme Preference | System / Dark / Light | System |
| Launch at Login | Enabled / Disabled (manages `LaunchAgents` plist) | Disabled |

### Atomic Persistence & Recovery

- Both `watchlist.json` and `settings.json` are stored under `~/Library/Application Support/PanEye/` using temporary-file writes + `sync_all()` + atomic `rename()`.
- If either JSON file becomes corrupted, PanEye renames it to `*.corrupt.<timestamp>.bak` and cleanly falls back to defaults.

---

## 8. Multi-Source Engine & Trading Calendar

### Three Public Providers

| Provider | Real-Time Quotes | Charts | Search | Notes |
|---|---|---|---|---|
| **Tencent Finance** | `qt.gtimg.cn` (batch; real-time HK via `r_hk` prefix) | `web.ifzq.gtimg.cn` | Smartbox | GBK encoded, no auth, reliable batching |
| **Eastmoney** | `82.push2.eastmoney.com` (real-time A-shares & `116.` HK) | `push2his.eastmoney.com` | `searchapi.eastmoney.com` | UTF-8 JSON, native 5m K-lines & search suggest |
| **Sina Finance** | `hq.sinajs.cn` (real-time HK via `rt_hk`, requires `Referer`) | Falls back to Tencent charts | — | GB18030 encoded; limited BSE support and strict rate limits |

### Failover, Backoff & Cross-Check

- **Failover**: `QuoteEngine` tracks per-source failure streaks and switches to the backup source after **3 consecutive failures**.
- **Exponential Backoff**: Retries back off exponentially (`1s` → `2s` → `4s` → `8s` → `16s` → `32s` → `60s` max).
- **Cross-Check**: When a cross-check provider is configured and primary vs. reference prices diverge by more than `0.5%`, quotes are flagged `suspect = true` and highlighted in the status header.

### Trading Calendar & Smart Polling

`TradingCalendar` evaluates `+08:00` trading sessions and [`crates/paneye-core/src/holidays.json`](../crates/paneye-core/src/holidays.json):
- **A-shares / CN Indices**: `09:15–09:30` Pre-open, `09:30–11:30` & `13:00–15:00` Trading, `11:30–13:00` Lunch, otherwise Closed/Holiday.
- **Hong Kong**: `09:00–09:30` Pre-open, `09:30–12:00` & `13:00–16:00` Trading, `12:00–13:00` Lunch, otherwise Closed/Holiday.
- **Adaptive Cadence**: Configured interval (`≥ 2s`) during Pre-open/Trading, `30s` during Lunch, and `60s` when Closed or on Holidays.

---

## 9. CLI Smoke Check

`paneye-app` ships with a `--check-quotes` CLI mode to verify batch quotes, all 6 menu bar display formats, intraday points, daily & 5-minute K-lines, and search from the terminal:

```bash
cargo run -p paneye-app -- --check-quotes
```
