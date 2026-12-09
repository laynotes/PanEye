[简体中文](README.md) | English

# PanEye (盘眼)

A lightweight desktop watchlist and market monitor for **China A-shares and Hong Kong equities** (**macOS menu bar** + **Windows system tray & always-on-top floating mini bar**), built with **Rust + GPUI Kit (`=0.13.0`) + `gpui-tray`**. Click to view live quotes, intraday trends, and candlestick charts.

> **Compliance & Disclaimer (Please Read Before Use)**
> 1. Market quotes are fetched from publicly accessible third-party web endpoints (Tencent Finance, Eastmoney, Sina Finance) and are **not exchange-licensed market data**.
> 2. Data may be delayed, inaccurate, or interrupted, is provided for informational purposes only, and **does not constitute investment advice**.
> 3. This project is intended strictly for personal learning and non-commercial research. **For commercial use, you must obtain licensed market data directly from exchanges or authorized vendors.**
> 4. PanEye does not host, store, or resell market data—it is solely local client software. Data access is abstracted behind pluggable traits (`QuoteProvider`, `ChartProvider`, `SearchProvider`) so you can integrate your own licensed feeds.

---

## Key Features

- **Persistent At-a-Glance Entry (Native macOS & Windows Support)**
  - **macOS**: Runs as an `Accessory` app without occupying the Dock; uses a native AppKit `NSStatusItem` with a 20×20 `@2x` status dot (`#f0454b` up / `#22b07d` down / gray flat or offline), colored `NSAttributedString` text, right-anchored autosave position, `⌘`-drag reordering, and one-click right reset.
  - **Windows**: Pairs a 32×32 PanEye app icon in the system tray (left-click toggles the 304pt popover, clicking outside dismisses it, hovering shows a quote summary, and right-click opens the existing menu) with an always-on-top **Desktop Floating Mini Bar** (`WS_EX_TOOLWINDOW | WS_EX_TOPMOST`, hidden from taskbar & `Alt+Tab`, draggable, customizable compact style & opacity).
  - Supports **5 switchable display modes**: Leader (default), Single-Stock Lock, Rotate, Market Index, and Watchlist Average.
- **304pt Popover Panel**
  - Opens near the cursor when clicking the menu bar item and dismisses automatically on focus loss or `Esc`.
  - **Watchlist View**: Displays trading state, active data source, last sync timestamp, and manual refresh (`⟳`); features 450ms price-flash highlights, 24-point mini sparklines, and sorting by manual order or percentage change.
  - **Stock Detail & Custom Canvas Charts**: Shows open, high, low, previous close, volume, and turnover; switches between **Intraday (`分时`) / 5m / Daily / Weekly / Monthly** charts; renders **MA5 / MA10 / MA20** overlays on K-line charts, average-price & previous-close reference lines on intraday charts, plus interactive crosshair tooltips.
  - **Search & Watchlist Management**: Queries Eastmoney Suggest with Tencent Smartbox fallback, normalizes flexible stock inputs (`600519`, `sh600519`, `600519.SH`, `00700`, `00700.HK`, `HSI`, etc.), and adds stocks on `Enter` or click.
- **Multi-Source Failover & Calendar-Aware Polling**
  - Integrates **Tencent Finance** (real-time HK via `r_hk` prefix), **Eastmoney**, and **Sina Finance** (real-time HK via `rt_hk` prefix with `Referer`).
  - Automatically fails over to the backup source after 3 consecutive failures with exponential backoff (`1s` → `2s` → `4s` → … → `60s`), and flags `suspect` quotes when primary/backup prices diverge by more than `0.5%`.
  - Built-in A-share / HK trading session & holiday calendar (`holidays.json`): polls at the configured interval (`2/3/5/10s`) during active sessions, slows to `30s` at lunch break, and drops to `60s` when closed or on holidays.
- **Atomic Local Persistence & OS Integration**
  - Atomically writes `watchlist.json` and `settings.json` under `~/Library/Application Support/PanEye/` on macOS or `%APPDATA%\PanEye\` on Windows, automatically backing up corrupt JSON files (`.bak`) and falling back to defaults.
  - Supports System / Dark / Light theme preferences and login autostart via macOS `LaunchAgents` (`io.paneye.app.plist`) or Windows Registry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).

See [docs/FEATURES.en.md](docs/FEATURES.en.md) for the complete feature guide.

---

## Architecture Overview

The workspace is split into four crates with zero UI dependencies in the core and provider layers, preserving a clean foundation for a planned v2 three-column desktop window:

| Crate | Responsibility |
|---|---|
| [`crates/paneye-core`](crates/paneye-core) | UI-agnostic domain models (`Quote`, `Candle`, `MinutePoint`, `CoreState`, `AppSettings`), symbol normalization, CN/HK trading calendar, failover & backoff engine (`QuoteEngine`), and 6 menu bar formatters |
| [`crates/paneye-providers`](crates/paneye-providers) | Pluggable market data providers (Tencent, Eastmoney, Sina) with GBK/GB18030 decoding, real-time HK prefix mapping, search fallback, and offline fixture tests |
| [`crates/paneye-store`](crates/paneye-store) | Atomic local JSON persistence (`watchlist.json`, `settings.json`), corrupt-file backup recovery, cross-platform paths, and login autostart (macOS `LaunchAgents` / Windows Registry) |
| [`crates/paneye-app`](crates/paneye-app) | Desktop app built on `gpui-kit = "=0.13.0"` and `gpui-tray = "0.3.0"` with isolated [`src/macos/`](crates/paneye-app/src/macos) and [`src/windows/`](crates/paneye-app/src/windows) platform backends sharing all popover/floating views and Canvas charts |

---

## Requirements

- **OS**: macOS 15+ or Windows 10/11 (Windows requires the **MSVC** toolchain + Windows SDK; GNU is not supported by GPUI Kit)
- **Rust Toolchain**: `1.100.1` (pinned in [rust-toolchain.toml](rust-toolchain.toml))

> Note: Building `gpui-pre-macros` requires recent standard library features such as `trim_prefix_suffix`. Ensure `rustup` activates the pinned `1.100.1` toolchain.

---

## Quick Start

```bash
# 1. Run all unit tests and offline provider fixture tests
cargo test --workspace

# 2. Run end-to-end CLI smoke check for live quotes, 6 menu bar modes, charts, and search (requires internet)
cargo run -p paneye-app -- --check-quotes

# 3. Launch the desktop application (first build of GPUI dependencies takes ~5-10 minutes)
cargo run -p paneye-app

# 4. Package macOS .app bundle and .dmg installer (outputs under dist/macos/)
./scripts/macos/package.sh
# Optional: build a universal binary with Developer ID signing & notarization
# ./scripts/macos/package.sh --arch universal --sign "Developer ID Application: ..." --notarize-profile paneye-notary
```

```powershell
# 5. Package Windows portable .zip and optional Inno Setup installer (PowerShell + MSVC, outputs under dist\windows\)
.\scripts\windows\package.ps1
# Skip installer if Inno Setup 6 is not installed:
# .\scripts\windows\package.ps1 -NoInstaller
```

### Local Data & Log Locations

- **macOS**:
  - Watchlist & Settings: `~/Library/Application Support/PanEye/` (`watchlist.json`, `settings.json`)
  - Panic Logs: `~/Library/Logs/PanEye/panic.log`
  - LaunchAgent Plist: `~/Library/LaunchAgents/io.paneye.app.plist`
- **Windows**:
  - Watchlist & Settings: `%APPDATA%\PanEye\` (`watchlist.json`, `settings.json`)
  - Panic Logs: `%LOCALAPPDATA%\PanEye\Logs\panic.log`
  - Login Autostart: `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` (`PanEye`)

---

## Documentation

| Document | Language | Description |
|---|---|---|
| [README.md](README.md) / [README.en.md](README.en.md) | 中文 / English | Project overview, quick start, and workspace layout |
| [docs/FEATURES.md](docs/FEATURES.md) / [docs/FEATURES.en.md](docs/FEATURES.en.md) | 中文 / English | Complete feature guide: UI interactions, symbol formats, providers, and settings |
| [docs/README.md](docs/README.md) / [docs/README.en.md](docs/README.en.md) | 中文 / English | Developer index, architectural decisions, and GPUI/macOS platform notes |
| [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) | 中文 | v1 product requirements specification and milestones |
| [docs/RESEARCH.md](docs/RESEARCH.md) | 中文 | GPUI Kit evaluation and live free-quote API benchmark notes |
| [docs/prototype.html](docs/prototype.html) | 中文 | Interactive single-file HTML prototype for the v1 menu bar panel |

---

## License

Licensed under the [Apache-2.0 License](LICENSE).
