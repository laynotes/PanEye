[简体中文](README.md) | English

# PanEye — Developer & Architecture Index

macOS menu bar market monitor for A-shares and HK equities · Rust + GPUI Kit (`=0.13.0`) + `gpui-tray` · Apache-2.0

---

## 1. Documentation Map

- **Project Overview**: [English README](../README.en.md) · [中文 README](../README.md)
- **Feature Guide**: [English Feature Guide](FEATURES.en.md) · [中文功能说明](FEATURES.md)
- **Interactive Prototype**: [prototype.html](prototype.html) (zero-dependency static HTML prototype with mock data)
- **Requirements Spec**: [REQUIREMENTS.md](REQUIREMENTS.md) (Chinese — user stories, scope, milestones, v2 plan)
- **API & Framework Research**: [RESEARCH.md](RESEARCH.md) (Chinese — GPUI Kit evaluation & live endpoint benchmarks)

---

## 2. Product Architecture & Roadmap

| | v1 Menu Bar Edition (Implemented) | v2 Desktop Window (Reserved) |
|---|---|---|
| **Use Case** | High-frequency quick glance at watchlist prices, intraday trends, and K-lines | Deep multi-pane analysis, large charts, order-book views |
| **Status** | Delivered in [`crates/paneye-app`](../crates/paneye-app) | Core & store crates are UI-agnostic; placeholder entry in toolbar |

All domain models (`CoreState`), quote engine (`QuoteEngine`), trading calendar (`TradingCalendar`), and storage (`paneye-store`) are strictly decoupled from GPUI so future UI shells can share the exact same backend.

---

## 3. Key Design Decisions & Platform Notes

### 1. Status Dot + Directional Arrow in Menu Bar
`gpui-tray` updates the macOS status bar item via `NSStatusBarButton::setTitle()`, which does not accept `NSAttributedString` for colored text. PanEye works around this cleanly by:
- Rendering a 20×20 `@2x` non-template RGBA circle icon (`Icon::from_rgba`) colored `#f0454b` (up) / `#22b07d` (down) / `#8e8e93` (flat or offline)
- Appending `▲` / `▼` / `—` directional symbols in the status title

### 2. Popover Placement & Auto-Dismiss
- Because `gpui-tray` does not expose the native status item's screen frame, PanEye omits `.menu(...)` and handles left-clicks via `.on_activate_with(...)`, using `NSEvent::mouseLocation()` to position the `304pt`-wide transparent `WindowKind::PopUp` panel near the cursor.
- The panel closes automatically on window deactivation (`observe_window_activation`) or when pressing `Esc`.

### 3. Custom Canvas Charts for Compact Popovers
`gpui_kit::component::chart` is designed for full desktop windows with full axes and labels, which would overcrowd a `304pt` popover. Instead, `crates/paneye-app/src/views/chart_canvas.rs` uses low-level `gpui_kit::canvas`, `PathBuilder`, and `ScaleLinear` to render compact sparklines, intraday charts, candlesticks with MA5/MA10/MA20, volume bars, and hover crosshairs.

### 4. Build & Toolchain Caveats

- **Rust `1.100.1` pinned**: [rust-toolchain.toml](../rust-toolchain.toml) pins `1.100.1`. Older toolchains (e.g., 1.98.x) fail compiling `gpui-pre-macros` due to `E0658: trim_prefix_suffix`.
- **Exact `gpui-kit = "=0.13.0"` pin**: `open_window` became async in `0.13.0` (returns a `Task` that must be `.detach()`ed).
- **Closure context shadowing**: In `open_window(..., cx, |window, wcx| wcx.new(...))`, avoid reusing the outer `cx` identifier inside the closure.
- **First-build time**: Compiling the full GPUI dependency tree takes ~5–10 minutes on the first build and produces a multi-GB debug `target/` directory.

---

## 4. Free Market Data Endpoints Summary

See [RESEARCH.md](RESEARCH.md) for detailed field mappings. All three integrated public endpoints require no API keys:

| Provider | Format & Real-Time Notes | Role |
|---|---|---|
| **Tencent** `qt.gtimg.cn` | GBK text; HK quotes require the `r_hk` prefix (e.g. `r_hk00700`) for real-time data | Default primary quote source, batch snapshots, intraday/K-line, Smartbox search fallback |
| **Eastmoney** `82.push2.eastmoney.com` | UTF-8 JSON; `secid` uses `1.` (SH), `0.` (SZ/BJ), `116.` (HK) | JSON quotes, native 5-min K-lines, primary search suggest |
| **Sina** `hq.sinajs.cn` | GB18030; HK requires `rt_hk` prefix and mandatory `Referer: https://finance.sina.com.cn` | Default backup source / cross-check |

---

## 5. Repository Layout

```text
PanEye/
├── Cargo.toml                  # Workspace manifest & shared dependencies
├── Cargo.lock
├── rust-toolchain.toml         # Pinned Rust 1.100.1
├── LICENSE                     # Apache-2.0
├── README.md                   # Chinese README
├── README.en.md                # English README
├── assets/
│   └── icon/                   # App icon assets (PanEye.icns / PanEye.ico / paneye-icon-1024.png / svg)
├── scripts/
│   ├── generate-icon.py        # Generates 1024px PNG, Windows .ico, and macOS .icns
│   ├── macos/package.sh        # macOS .app & .dmg packager (outputs to dist/macos/)
│   └── windows/
│       ├── package.ps1         # Windows portable .zip & Inno Setup packager (outputs to dist/windows/)
│       └── installer.iss       # Inno Setup 6 installer script
├── crates/
│   ├── paneye-core/            # Models, symbol normalization, calendar, QuoteEngine, formatters
│   ├── paneye-providers/       # Tencent / Eastmoney / Sina providers & offline fixture tests
│   ├── paneye-store/           # Atomic JSON persistence, corrupt backups, cross-OS paths & autostart
│   └── paneye-app/             # GPUI Kit + gpui-tray desktop app
│       ├── build.rs            # Embeds PanEye.ico & VERSIONINFO on Windows builds
│       ├── resources/paneye.rc
│       └── src/
│           ├── macos/          # macOS AppKit status bar & cursor placement
│           ├── windows/        # Windows Win32 floating bar, DPI placement & tray menu
│           └── views/          # Shared watchlist, Canvas chart, search, settings & floating bar views
└── docs/
    ├── README.md               # Chinese developer index
    ├── README.en.md            # English developer index (this file)
    ├── FEATURES.md             # Chinese feature guide
    ├── FEATURES.en.md          # English feature guide
    ├── REQUIREMENTS.md         # Product requirements specification (Chinese)
    ├── RESEARCH.md             # GPUI Kit & market-data API research (Chinese)
    └── prototype.html          # Interactive v1 HTML prototype
```
