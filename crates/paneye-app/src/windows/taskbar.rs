#![cfg(target_os = "windows")]

use std::{
    ffi::c_void,
    sync::{
        OnceLock,
        atomic::{AtomicIsize, Ordering},
    },
};

use paneye_core::{
    PriceDirection, TaskbarAlign, TaskbarColorStyle, TaskbarFontScale, TaskbarLayout,
    TaskbarRenderData, TaskbarSegment, TaskbarSegmentRole,
};
use tokio::sync::mpsc::UnboundedSender;
use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
            BLENDFUNCTION, BeginPaint, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection,
            CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_LEFT,
            DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, EndPaint,
            FW_NORMAL, FW_SEMIBOLD, GdiFlush, GetDC, GetTextExtentPoint32W, HBITMAP, HDC, HFONT,
            HGDIOBJ, OUT_DEFAULT_PRECIS, PAINTSTRUCT, ReleaseDC, SelectObject, SetBkMode,
            SetTextColor, TRANSPARENT,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{
                HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
                RegGetValueW,
            },
        },
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
            WindowsAndMessaging::{
                AppendMenuW, CREATESTRUCTW, CS_DBLCLKS, CreatePopupMenu, CreateWindowExW,
                DefWindowProcW, DestroyMenu, DestroyWindow, FindWindowExW, FindWindowW, GWL_STYLE,
                GWLP_USERDATA, GetCursorPos, GetParent, GetWindowLongPtrW, GetWindowRect, HWND_TOP,
                HWND_TOPMOST, IDC_ARROW, IsWindow, KillTimer, LoadCursorW, MF_SEPARATOR, MF_STRING,
                RegisterClassW, RegisterWindowMessageW, SWP_FRAMECHANGED, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow, SetParent, SetTimer,
                SetWindowLongPtrW, SetWindowPos, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
                TrackPopupMenu, ULW_ALPHA, UpdateLayeredWindow, WM_CAPTURECHANGED, WM_CREATE,
                WM_ERASEBKGND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
                WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER,
                WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
            },
        },
    },
    core::{PCWSTR, w},
};

const TASKBAR_WIDGET_CLASS: PCWSTR = w!("paneye-win-taskbar-widget-class");
const HEALTH_TIMER_ID: usize = 1;
const HEALTH_TIMER_MS: u32 = 2000;
/// 判定为「拖动」的最小水平位移（物理像素），低于此值仍按点击处理。
const DRAG_THRESHOLD_PX: i32 = 4;
/// 水平偏移的绝对值上限（逻辑像素）；真正落点仍会被任务栏边界二次夹紧。
const TASKBAR_OFFSET_LIMIT: i32 = 3000;

static ACTIVE_TASKBAR_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Debug, Clone)]
pub enum TaskbarEvent {
    TogglePanel(RECT),
    OpenMainWindow,
    RefreshQuotes,
    ToggleTaskbar,
    SwitchAlign(TaskbarAlign),
    /// 用户拖动看盘后产生的新水平偏移（逻辑像素），由状态层落盘。
    SetTaskbarOffset(i32),
    ToggleFloatingBar,
    ResetFloatingBarPos,
    OpenSettings,
    QuitApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskbarVisualConfig {
    pub font_scale: TaskbarFontScale,
    pub color_style: TaskbarColorStyle,
    pub align: TaskbarAlign,
    pub offset_px: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaskbarColors {
    pub label: COLORREF,
    pub price: COLORREF,
    pub up: COLORREF,
    pub down: COLORREF,
    pub flat: COLORREF,
    pub offline: COLORREF,
    pub divider: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

#[inline]
fn colorref_bgr(c: COLORREF) -> (u8, u8, u8) {
    let r = (c.0 & 0xFF) as u8;
    let g = ((c.0 >> 8) & 0xFF) as u8;
    let b = ((c.0 >> 16) & 0xFF) as u8;
    (b, g, r)
}

pub(crate) fn resolve_taskbar_colors(
    light_taskbar: bool,
    style: TaskbarColorStyle,
) -> TaskbarColors {
    match (light_taskbar, style) {
        (false, TaskbarColorStyle::RedUpGreenDown) => TaskbarColors {
            label: rgb(229, 231, 235),
            price: rgb(249, 250, 251),
            up: rgb(248, 113, 113),
            down: rgb(52, 211, 153),
            flat: rgb(156, 163, 175),
            offline: rgb(245, 158, 11),
            divider: rgb(148, 163, 184),
        },
        (true, TaskbarColorStyle::RedUpGreenDown) => TaskbarColors {
            label: rgb(55, 65, 81),
            price: rgb(17, 24, 39),
            up: rgb(220, 38, 38),
            down: rgb(5, 150, 105),
            flat: rgb(107, 114, 128),
            offline: rgb(180, 83, 9),
            divider: rgb(100, 116, 139),
        },
        (false, TaskbarColorStyle::StealthMono) => {
            let delta = rgb(161, 161, 170);
            TaskbarColors {
                label: rgb(212, 212, 216),
                price: rgb(228, 228, 231),
                up: delta,
                down: delta,
                flat: delta,
                offline: rgb(113, 113, 122),
                divider: rgb(113, 113, 122),
            }
        }
        (true, TaskbarColorStyle::StealthMono) => {
            let delta = rgb(75, 85, 99);
            TaskbarColors {
                label: rgb(55, 65, 81),
                price: rgb(31, 41, 55),
                up: delta,
                down: delta,
                flat: delta,
                offline: rgb(107, 114, 128),
                divider: rgb(156, 163, 175),
            }
        }
    }
}

pub(crate) fn compose_premultiplied_bgra(black_bgra: &mut [u8], white_bgra: &[u8]) {
    for (px_b, px_w) in black_bgra
        .chunks_exact_mut(4)
        .zip(white_bgra.chunks_exact(4))
    {
        let diff_b = px_w[0].saturating_sub(px_b[0]) as u32;
        let diff_g = px_w[1].saturating_sub(px_b[1]) as u32;
        let diff_r = px_w[2].saturating_sub(px_b[2]) as u32;
        let avg_diff = (diff_b + diff_g + diff_r + 1) / 3;
        let alpha = 255_u32.saturating_sub(avg_diff) as u8;
        if alpha == 0 {
            // 1/255 alpha: visually invisible on dark/light taskbars, yet solid for Win32 mouse/tooltip hit-testing
            px_b[0] = 0;
            px_b[1] = 0;
            px_b[2] = 0;
            px_b[3] = 1;
        } else {
            px_b[0] = px_b[0].min(alpha);
            px_b[1] = px_b[1].min(alpha);
            px_b[2] = px_b[2].min(alpha);
            px_b[3] = alpha;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DividerLine {
    pub x: i32,
    pub y_top: i32,
    pub y_bot: i32,
    pub w: i32,
    pub color: COLORREF,
}

#[inline]
fn blend_premul_src_over_dst(dst: &mut [u8], sb: u32, sg: u32, sr: u32, sa: u32) {
    if sa == 0 {
        return;
    }
    let inv = 255_u32.saturating_sub(sa);
    let out_b = (sb + (dst[0] as u32 * inv + 127) / 255).min(255);
    let out_g = (sg + (dst[1] as u32 * inv + 127) / 255).min(255);
    let out_r = (sr + (dst[2] as u32 * inv + 127) / 255).min(255);
    let out_a = (sa + (dst[3] as u32 * inv + 127) / 255).min(255);
    let a = (out_a as u8).max(1);
    dst[0] = (out_b as u8).min(a);
    dst[1] = (out_g as u8).min(a);
    dst[2] = (out_r as u8).min(a);
    dst[3] = a;
}

pub(crate) fn draw_dividers_premul(
    buf: &mut [u8],
    cw: i32,
    ch: i32,
    dividers: &[DividerLine],
) {
    if cw <= 0 || ch <= 0 || dividers.is_empty() {
        return;
    }
    let stride = cw as usize;
    if buf.len() < stride * ch as usize * 4 {
        return;
    }
    for div in dividers {
        let (cb, cg, cr) = colorref_bgr(div.color);
        let sa = 70_u32;
        let sb = (cb as u32 * sa + 127) / 255;
        let sg = (cg as u32 * sa + 127) / 255;
        let sr = (cr as u32 * sa + 127) / 255;
        let y_start = div.y_top.max(0);
        let y_end = div.y_bot.min(ch);
        let x_start = div.x.max(0);
        let x_end = (div.x + div.w.max(1)).min(cw);
        for y in y_start..y_end {
            for x in x_start..x_end {
                let idx = (y as usize * stride + x as usize) * 4;
                let px = &mut buf[idx..idx + 4];
                if px[3] <= 1 && px[0] == 0 && px[1] == 0 && px[2] == 0 {
                    px[0] = sb as u8;
                    px[1] = sg as u8;
                    px[2] = sr as u8;
                    px[3] = sa as u8;
                } else {
                    blend_premul_src_over_dst(px, sb, sg, sr, sa);
                }
            }
        }
    }
}

fn resolve_effective_align(align: TaskbarAlign, center_aligned: bool) -> TaskbarAlign {
    match align {
        TaskbarAlign::Auto => {
            if center_aligned {
                TaskbarAlign::Left
            } else {
                TaskbarAlign::Right
            }
        }
        other => other,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_taskbar_slot_rect(
    taskbar_rect: (i32, i32, i32, i32),
    tray_rect: Option<(i32, i32, i32, i32)>,
    dpi: u32,
    widget_width: i32,
    align: TaskbarAlign,
    offset_px: i32,
    center_aligned: bool,
    widgets_enabled: bool,
) -> (i32, i32, i32, i32) {
    let (tb_left, tb_top, tb_right, tb_bottom) = taskbar_rect;
    let tb_w = (tb_right - tb_left).max(1);
    let tb_h = (tb_bottom - tb_top).max(24);
    let scale = dpi.max(96) as f32 / 96.0;
    let scaled_offset = (offset_px as f32 * scale).round() as i32;

    let min_w = (48.0 * scale).round() as i32;
    let max_w = (tb_w - 16).max(min_w);
    let w = widget_width.clamp(min_w, max_w);
    let h = (tb_h - (4.0 * scale).round() as i32).max(24);
    let y = tb_top + (tb_h - h) / 2;

    let effective_align = resolve_effective_align(align, center_aligned);
    let raw_x = match effective_align {
        TaskbarAlign::Right => {
            if let Some((tray_l, _, _, _)) = tray_rect
                && tray_l > tb_left + tb_w / 2
                && tray_l < tb_right
            {
                let gap = (8.0 * scale).round() as i32;
                tray_l - gap - w + scaled_offset
            } else {
                let fallback_tray = (220.0 * scale).round() as i32;
                tb_right - fallback_tray - w + scaled_offset
            }
        }
        TaskbarAlign::Left | TaskbarAlign::Auto => {
            let left_margin = if center_aligned && widgets_enabled {
                (168.0 * scale).round() as i32
            } else {
                (12.0 * scale).round() as i32
            };
            tb_left + left_margin + scaled_offset
        }
    };

    let min_x = tb_left + 4;
    let max_x = (tb_right - w - 4).max(min_x);
    let x = raw_x.clamp(min_x, max_x);
    (x, y, w, h)
}

pub(crate) fn taskbar_widget_screen_rect() -> Option<RECT> {
    let raw = ACTIVE_TASKBAR_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut c_void);
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return None;
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some(rect)
}

fn utf16_units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn read_hkcu_dword(subkey: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if status.is_ok() { Some(data) } else { None }
}

fn is_windows_11() -> bool {
    let mut buf = [0_u16; 32];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return false;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
        .trim()
        .parse::<u32>()
        .is_ok_and(|build| build >= 22000)
}

fn system_uses_light_theme() -> bool {
    read_hkcu_dword(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
        w!("SystemUsesLightTheme"),
    ) == Some(1)
}

fn taskbar_is_center_aligned() -> bool {
    if !is_windows_11() {
        return false;
    }
    read_hkcu_dword(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
        w!("TaskbarAl"),
    )
    .map(|v| v != 0)
    .unwrap_or(true)
}

fn widgets_button_enabled() -> bool {
    read_hkcu_dword(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
        w!("TaskbarDa"),
    )
    .map(|v| v != 0)
    .unwrap_or(true)
}

fn taskbar_created_message() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn module_instance() -> Option<HINSTANCE> {
    let module = unsafe { GetModuleHandleW(None) }.ok()?;
    Some(HINSTANCE(module.0))
}

fn register_widget_class() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| {
        let Some(hinst) = module_instance() else {
            return false;
        };
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(widget_wnd_proc),
            hInstance: hinst,
            hCursor: cursor,
            lpszClassName: TASKBAR_WIDGET_CLASS,
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc) != 0 }
    })
}

fn rect_tuple(r: RECT) -> (i32, i32, i32, i32) {
    (r.left, r.top, r.right, r.bottom)
}

fn find_primary_taskbar_handles() -> Option<(HWND, Option<HWND>)> {
    let h_taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()?;
    if !unsafe { IsWindow(Some(h_taskbar)) }.as_bool() {
        return None;
    }
    let h_tray = unsafe { FindWindowExW(Some(h_taskbar), None, w!("TrayNotifyWnd"), PCWSTR::null()) }.ok();
    Some((h_taskbar, h_tray))
}

struct ScreenDcGuard(HDC);

impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = ReleaseDC(None, self.0);
            }
        }
    }
}

struct DibSurface {
    dc: HDC,
    bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    ptr: *mut u8,
}

impl DibSurface {
    fn new(screen_dc: HDC, bmi: &BITMAPINFO) -> Option<Self> {
        let dc = unsafe { CreateCompatibleDC(Some(screen_dc)) };
        if dc.is_invalid() {
            return None;
        }
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bmp) =
            (unsafe { CreateDIBSection(Some(dc), bmi, DIB_RGB_COLORS, &mut bits, None, 0) })
        else {
            unsafe {
                let _ = DeleteDC(dc);
            }
            return None;
        };
        if bmp.is_invalid() || bits.is_null() {
            if !bmp.is_invalid() {
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(bmp.0));
                }
            }
            unsafe {
                let _ = DeleteDC(dc);
            }
            return None;
        }
        let old_bmp = unsafe { SelectObject(dc, HGDIOBJ(bmp.0)) };
        Some(Self {
            dc,
            bmp,
            old_bmp,
            ptr: bits.cast(),
        })
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old_bmp);
            let _ = DeleteObject(HGDIOBJ(self.bmp.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct TabularMetrics {
    outer_pad_x: i32,
    label_gap: i32,
    num_gap: i32,
    group_gap: i32,
}

impl TabularMetrics {
    fn from_scale(scale: f32) -> Self {
        Self {
            outer_pad_x: (8.0 * scale).round() as i32,
            label_gap: (10.0 * scale).round() as i32,
            num_gap: (8.0 * scale).round() as i32,
            group_gap: (16.0 * scale).round() as i32,
        }
    }
}

struct WidgetFonts {
    cjk: HFONT,
    ascii_label: HFONT,
    price: HFONT,
    delta: HFONT,
}

impl WidgetFonts {
    fn font_for(&self, seg: &TaskbarSegment) -> HFONT {
        match seg.role {
            TaskbarSegmentRole::Label => {
                if seg.text.is_ascii() {
                    self.ascii_label
                } else {
                    self.cjk
                }
            }
            TaskbarSegmentRole::Price => self.price,
            TaskbarSegmentRole::Delta => {
                if !seg.text.is_ascii() && seg.text.chars().any(|c| c as u32 >= 0x4E00) {
                    self.cjk
                } else {
                    self.delta
                }
            }
            TaskbarSegmentRole::Space => self.ascii_label,
        }
    }
}

impl Drop for WidgetFonts {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.cjk.0));
            let _ = DeleteObject(HGDIOBJ(self.ascii_label.0));
            let _ = DeleteObject(HGDIOBJ(self.price.0));
            let _ = DeleteObject(HGDIOBJ(self.delta.0));
        }
    }
}

struct GroupLayout {
    col_widths: Vec<i32>,
    col_is_label: Vec<bool>,
    row_heights: Vec<i32>,
    cell_widths: Vec<Vec<i32>>,
    group_width: i32,
}

fn text_color_for_segment(
    seg: &TaskbarSegment,
    offline: bool,
    colors: &TaskbarColors,
) -> COLORREF {
    if offline || seg.direction == PriceDirection::Offline {
        return colors.offline;
    }
    match seg.role {
        TaskbarSegmentRole::Label | TaskbarSegmentRole::Space => colors.label,
        TaskbarSegmentRole::Price => colors.price,
        TaskbarSegmentRole::Delta => match seg.direction {
            PriceDirection::Up => colors.up,
            PriceDirection::Down => colors.down,
            PriceDirection::Flat => colors.flat,
            PriceDirection::Offline => colors.offline,
        },
    }
}

/// 拖动平移的瞬时状态。以按下时的屏幕 x 和当时的偏移量为基准，
/// 移动时按 `(当前 x - 起始 x) / scale` 反算偏移，松手后再落盘。
struct DragState {
    start_cursor_x: i32,
    start_offset_px: i32,
    moved: bool,
}

struct WidgetState {
    hwnd: HWND,
    event_tx: UnboundedSender<TaskbarEvent>,
    render: TaskbarRenderData,
    config: TaskbarVisualConfig,
    pill_enabled: bool,
    light_taskbar: bool,
    dpi: u32,
    h_taskbar: Option<HWND>,
    attached: bool,
    last_width: i32,
    last_screen_rect: (i32, i32, i32, i32),
    effective_align_left: bool,
    suppress_next_lbuttonup: bool,
    drag: Option<DragState>,
}

impl WidgetState {
    fn font_heights(&self) -> (i32, i32, i32) {
        let scale = self.dpi.max(96) as f32 / 96.0;
        let single_row_mode =
            self.render.layout == TaskbarLayout::SingleLine || self.render.slots.len() <= 1;
        let (cjk_px, price_px, delta_px) = match (single_row_mode, self.config.font_scale) {
            (true, TaskbarFontScale::Compact) => (11.5, 12.0, 11.5),
            (true, TaskbarFontScale::Standard) => (12.5, 13.0, 12.5),
            (true, TaskbarFontScale::Large) => (14.0, 14.5, 13.5),
            (false, TaskbarFontScale::Compact) => (10.5, 11.0, 10.5),
            (false, TaskbarFontScale::Standard) => (11.5, 12.0, 11.5),
            (false, TaskbarFontScale::Large) => (13.0, 13.5, 12.5),
        };
        (
            -((cjk_px * scale).round() as i32).max(10),
            -((price_px * scale).round() as i32).max(10),
            -((delta_px * scale).round() as i32).max(10),
        )
    }

    fn make_font(height: i32, weight: u32, face: PCWSTR) -> HFONT {
        unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                DEFAULT_PITCH.0 as u32,
                face,
            )
        }
    }

    fn create_fonts(&self) -> WidgetFonts {
        let (cjk_h, price_h, delta_h) = self.font_heights();
        let face_cjk = w!("Microsoft YaHei UI");
        let face_ui = w!("Segoe UI");
        WidgetFonts {
            cjk: Self::make_font(cjk_h, FW_NORMAL.0, face_cjk),
            ascii_label: Self::make_font(cjk_h, FW_NORMAL.0, face_ui),
            price: Self::make_font(price_h, FW_SEMIBOLD.0, face_ui),
            delta: Self::make_font(delta_h, FW_SEMIBOLD.0, face_ui),
        }
    }

    fn measure_cell(hdc: HDC, seg: &TaskbarSegment, fonts: &WidgetFonts) -> (i32, i32) {
        if seg.text.is_empty() {
            return (0, 0);
        }
        let font = fonts.font_for(seg);
        let old = unsafe { SelectObject(hdc, HGDIOBJ(font.0)) };
        let units = utf16_units(&seg.text);
        let mut sz = SIZE::default();
        let out = if unsafe { GetTextExtentPoint32W(hdc, &units, &mut sz) }.as_bool() {
            (sz.cx, sz.cy)
        } else {
            (0, 0)
        };
        unsafe { SelectObject(hdc, old) };
        out
    }

    fn measure_group_columns(
        hdc: HDC,
        group: &[paneye_core::TaskbarSlot],
        fonts: &WidgetFonts,
        metrics: TabularMetrics,
    ) -> GroupLayout {
        let num_cols = group.iter().map(|s| s.row_cells.len()).max().unwrap_or(0);
        let mut col_widths = vec![0_i32; num_cols];
        let mut col_is_label = vec![false; num_cols];
        let mut row_heights = Vec::with_capacity(group.len());
        let mut cell_widths = Vec::with_capacity(group.len());

        for slot in group {
            let mut row_w = Vec::with_capacity(slot.row_cells.len());
            let mut max_h = 11_i32;
            for (c, seg) in slot.row_cells.iter().enumerate() {
                if seg.role == TaskbarSegmentRole::Label {
                    col_is_label[c] = true;
                }
                let (w, h) = Self::measure_cell(hdc, seg, fonts);
                col_widths[c] = col_widths[c].max(w);
                max_h = max_h.max(h);
                row_w.push(w);
            }
            row_heights.push(max_h);
            cell_widths.push(row_w);
        }

        let mut group_width = 0_i32;
        for (c, &w) in col_widths.iter().enumerate() {
            if c > 0 {
                group_width += if col_is_label[c - 1] {
                    metrics.label_gap
                } else {
                    metrics.num_gap
                };
            }
            group_width += w;
        }

        GroupLayout {
            col_widths,
            col_is_label,
            row_heights,
            cell_widths,
            group_width,
        }
    }

    fn measure_widget_width(&self) -> i32 {
        let scale = self.dpi.max(96) as f32 / 96.0;
        let metrics = TabularMetrics::from_scale(scale);
        let chunk_size = if self.render.layout == TaskbarLayout::DoubleLine {
            2
        } else {
            1
        };

        let screen_dc = ScreenDcGuard(unsafe { GetDC(None) });
        let mem_dc = unsafe { CreateCompatibleDC(Some(screen_dc.0)) };
        let fonts = self.create_fonts();

        let mut total = metrics.outer_pad_x * 2;
        for (idx, group) in self.render.slots.chunks(chunk_size).enumerate() {
            if idx > 0 {
                total += metrics.group_gap;
            }
            let layout = Self::measure_group_columns(mem_dc, group, &fonts, metrics);
            total += layout.group_width;
        }

        drop(fonts);
        if !mem_dc.is_invalid() {
            unsafe {
                let _ = DeleteDC(mem_dc);
            }
        }
        total.max((64.0 * scale).round() as i32)
    }

    /// 拖动过程中只按新偏移重定位：不重新测量文字宽度、不重建窗口，保证跟手。
    fn reposition_for_offset(&mut self) {
        let Some(h_taskbar) = self.h_taskbar else {
            return;
        };
        let mut tb_rect = RECT::default();
        if unsafe { GetWindowRect(h_taskbar, &mut tb_rect) }.is_err() {
            return;
        }
        let h_tray =
            unsafe { FindWindowExW(Some(h_taskbar), None, w!("TrayNotifyWnd"), PCWSTR::null()) }
                .ok();
        let tray_rect = h_tray.and_then(|ht| {
            let mut r = RECT::default();
            unsafe { GetWindowRect(ht, &mut r) }
                .ok()
                .map(|_| rect_tuple(r))
        });

        let rect = compute_taskbar_slot_rect(
            rect_tuple(tb_rect),
            tray_rect,
            self.dpi,
            self.last_width,
            self.config.align,
            self.config.offset_px,
            taskbar_is_center_aligned(),
            widgets_button_enabled(),
        );
        self.last_screen_rect = rect;

        let (sx, sy, sw, sh) = rect;
        if self.attached {
            let _ = unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOP),
                    sx - tb_rect.left,
                    sy - tb_rect.top,
                    sw,
                    sh,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
        } else {
            let _ = unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    sx,
                    sy,
                    sw,
                    sh,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
        }
    }

    fn attach_and_position(&mut self) {
        let Some((h_taskbar, h_tray)) = find_primary_taskbar_handles() else {
            return;
        };
        let mut tb_rect = RECT::default();
        if unsafe { GetWindowRect(h_taskbar, &mut tb_rect) }.is_err() {
            return;
        }
        let tray_rect = h_tray.and_then(|ht| {
            let mut r = RECT::default();
            unsafe { GetWindowRect(ht, &mut r) }
                .ok()
                .map(|_| rect_tuple(r))
        });

        let win_dpi = unsafe { GetDpiForWindow(h_taskbar) };
        if win_dpi >= 96 {
            self.dpi = win_dpi;
        }
        self.light_taskbar = system_uses_light_theme();

        let desired_w = self.measure_widget_width();
        self.last_width = desired_w;
        let center_aligned = taskbar_is_center_aligned();
        let widgets_enabled = widgets_button_enabled();
        self.effective_align_left =
            resolve_effective_align(self.config.align, center_aligned) == TaskbarAlign::Left;
        let screen_rect = compute_taskbar_slot_rect(
            rect_tuple(tb_rect),
            tray_rect,
            self.dpi,
            desired_w,
            self.config.align,
            self.config.offset_px,
            center_aligned,
            widgets_enabled,
        );
        self.last_screen_rect = screen_rect;

        let try_child = is_windows_11();
        if try_child {
            let cur_parent = unsafe { GetParent(self.hwnd) }.ok();
            if cur_parent != Some(h_taskbar) {
                let _ = unsafe { SetParent(self.hwnd, Some(h_taskbar)) };
                let style = unsafe { GetWindowLongPtrW(self.hwnd, GWL_STYLE) } as u32;
                let next_style =
                    (style & !WS_POPUP.0) | WS_CHILD.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0;
                unsafe { SetWindowLongPtrW(self.hwnd, GWL_STYLE, next_style as isize) };
            }
        }

        let parent_ok = try_child && unsafe { GetParent(self.hwnd) }.ok() == Some(h_taskbar);
        self.attached = parent_ok;
        self.h_taskbar = Some(h_taskbar);

        let (sx, sy, sw, sh) = screen_rect;
        if parent_ok {
            let rx = sx - tb_rect.left;
            let ry = sy - tb_rect.top;
            let _ = unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOP),
                    rx,
                    ry,
                    sw,
                    sh,
                    SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                )
            };
        } else {
            let style = unsafe { GetWindowLongPtrW(self.hwnd, GWL_STYLE) } as u32;
            if (style & WS_CHILD.0) != 0 {
                let _ = unsafe { SetParent(self.hwnd, None) };
                let next_style = (style & !WS_CHILD.0) | WS_POPUP.0 | WS_VISIBLE.0;
                unsafe { SetWindowLongPtrW(self.hwnd, GWL_STYLE, next_style as isize) };
            }
            let _ = unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    sx,
                    sy,
                    sw,
                    sh,
                    SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                )
            };
        }

        self.render_layered(sw, sh);
    }

    fn check_health(&mut self) {
        let mut need_relayout = false;
        let mut light_changed = false;
        let light = system_uses_light_theme();
        if light != self.light_taskbar {
            self.light_taskbar = light;
            light_changed = true;
        }

        match self.h_taskbar {
            Some(ht) if unsafe { IsWindow(Some(ht)) }.as_bool() => {
                let mut tb_rect = RECT::default();
                if unsafe { GetWindowRect(ht, &mut tb_rect) }.is_ok() {
                    let h_tray = unsafe {
                        FindWindowExW(Some(ht), None, w!("TrayNotifyWnd"), PCWSTR::null())
                    }
                    .ok();
                    let tray_rect = h_tray.and_then(|tr| {
                        let mut r = RECT::default();
                        unsafe { GetWindowRect(tr, &mut r) }
                            .ok()
                            .map(|_| rect_tuple(r))
                    });
                    let win_dpi = unsafe { GetDpiForWindow(ht) };
                    let dpi = if win_dpi >= 96 { win_dpi } else { self.dpi };
                    let expected = compute_taskbar_slot_rect(
                        rect_tuple(tb_rect),
                        tray_rect,
                        dpi,
                        self.last_width,
                        self.config.align,
                        self.config.offset_px,
                        taskbar_is_center_aligned(),
                        widgets_button_enabled(),
                    );
                    let parent_lost =
                        self.attached && unsafe { GetParent(self.hwnd) }.ok() != Some(ht);
                    if dpi != self.dpi || expected != self.last_screen_rect || parent_lost {
                        need_relayout = true;
                    }
                } else {
                    need_relayout = true;
                }
            }
            _ => {
                need_relayout = true;
            }
        }

        if need_relayout {
            self.attach_and_position();
        } else {
            if self.attached {
                let _ = unsafe {
                    SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOP),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    )
                };
            }
            if light_changed {
                let (_, _, sw, sh) = self.last_screen_rect;
                if sw > 0 && sh > 0 {
                    self.render_layered(sw, sh);
                }
            }
        }
    }

    fn paint_cell(
        hdc: HDC,
        seg: &TaskbarSegment,
        x: i32,
        y_top: i32,
        line_h: i32,
        offline: bool,
        colors: &TaskbarColors,
        fonts: &WidgetFonts,
    ) {
        if seg.text.is_empty() {
            return;
        }
        let font = fonts.font_for(seg);
        unsafe { SelectObject(hdc, HGDIOBJ(font.0)) };
        unsafe { SetTextColor(hdc, text_color_for_segment(seg, offline, colors)) };

        let mut units = utf16_units(&seg.text);
        let mut sz = SIZE::default();
        if unsafe { GetTextExtentPoint32W(hdc, &units, &mut sz) }.as_bool() {
            let mut rc = RECT {
                left: x,
                top: y_top,
                right: x + sz.cx + 4,
                bottom: y_top + line_h,
            };
            unsafe {
                DrawTextW(
                    hdc,
                    &mut units,
                    &mut rc,
                    DRAW_TEXT_FORMAT(DT_LEFT.0 | DT_SINGLELINE.0 | DT_VCENTER.0 | DT_NOPREFIX.0),
                );
            }
        }
    }

    fn draw_text_scene(
        &self,
        hdc: HDC,
        _cw: i32,
        ch: i32,
        colors: &TaskbarColors,
    ) -> Vec<DividerLine> {
        unsafe { SetBkMode(hdc, TRANSPARENT) };
        let fonts = self.create_fonts();
        let old_font = unsafe { SelectObject(hdc, HGDIOBJ(fonts.cjk.0)) };

        let scale = self.dpi.max(96) as f32 / 96.0;
        let metrics = TabularMetrics::from_scale(scale);
        let chunk_size = if self.render.layout == TaskbarLayout::DoubleLine {
            2
        } else {
            1
        };
        let mut dividers = Vec::new();
        let mut cur_x = metrics.outer_pad_x;

        for (group_idx, group) in self.render.slots.chunks(chunk_size).enumerate() {
            if group_idx > 0 {
                let div_x = cur_x + metrics.group_gap / 2;
                let div_h = (ch - (18.0 * scale).round() as i32).max(12);
                let div_top = (ch - div_h) / 2;
                dividers.push(DividerLine {
                    x: div_x,
                    y_top: div_top,
                    y_bot: div_top + div_h,
                    w: (scale * 0.75).round().max(1.0) as i32,
                    color: colors.divider,
                });
                cur_x += metrics.group_gap;
            }

            let layout = Self::measure_group_columns(hdc, group, &fonts, metrics);
            let single_centered =
                self.render.layout == TaskbarLayout::SingleLine || self.render.slots.len() <= 1;

            let (r0_h, r1_h, y0) = if single_centered {
                let rh = layout.row_heights.first().copied().unwrap_or(14).max(11);
                let y = ((ch - rh) / 2).max(0);
                (rh, 0, y)
            } else {
                let h0 = layout.row_heights.first().copied().unwrap_or(14).max(11);
                let h1 = layout.row_heights.get(1).copied().unwrap_or(h0).max(11);
                let y = ((ch - (h0 + h1)) / 2).max(0);
                (h0, h1, y)
            };

            for (r, slot) in group.iter().enumerate() {
                let (row_y, row_h) = if r == 0 {
                    (y0, r0_h)
                } else {
                    (y0 + r0_h, r1_h)
                };
                let mut col_x = cur_x;
                for (c, seg) in slot.row_cells.iter().enumerate() {
                    if c > 0 {
                        col_x += if layout.col_is_label[c - 1] {
                            metrics.label_gap
                        } else {
                            metrics.num_gap
                        };
                    }
                    let cell_w = layout.cell_widths[r][c];
                    let x = if layout.col_is_label[c] {
                        col_x
                    } else {
                        col_x + layout.col_widths[c] - cell_w
                    };
                    Self::paint_cell(
                        hdc,
                        seg,
                        x,
                        row_y,
                        row_h,
                        self.render.offline,
                        colors,
                        &fonts,
                    );
                    col_x += layout.col_widths[c];
                }
            }

            cur_x += layout.group_width;
        }

        unsafe {
            SelectObject(hdc, old_font);
        }
        drop(fonts);
        dividers
    }

    fn render_layered(&self, cw: i32, ch: i32) {
        let cw = cw.max(1);
        let ch = ch.max(1);
        let byte_len = (cw as usize).saturating_mul(ch as usize).saturating_mul(4);

        let screen_dc = ScreenDcGuard(unsafe { GetDC(None) });
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: cw,
                biHeight: -ch,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let Some(black) = DibSurface::new(screen_dc.0, &bmi) else {
            return;
        };
        let Some(white) = DibSurface::new(screen_dc.0, &bmi) else {
            return;
        };

        unsafe {
            std::ptr::write_bytes(black.ptr, 0x00, byte_len);
            std::ptr::write_bytes(white.ptr, 0xFF, byte_len);
        }

        let colors = resolve_taskbar_colors(self.light_taskbar, self.config.color_style);
        let dividers = self.draw_text_scene(black.dc, cw, ch, &colors);
        let _ = self.draw_text_scene(white.dc, cw, ch, &colors);
        unsafe {
            let _ = GdiFlush();
        }

        let black_slice = unsafe { std::slice::from_raw_parts_mut(black.ptr, byte_len) };
        let white_slice = unsafe { std::slice::from_raw_parts(white.ptr, byte_len) };
        compose_premultiplied_bgra(black_slice, white_slice);
        draw_dividers_premul(black_slice, cw, ch, &dividers);

        let size = SIZE { cx: cw, cy: ch };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                None,
                Some(&size),
                Some(black.dc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        };
    }

    fn show_context_menu(&self) {
        let Ok(hmenu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        let pill_label = if self.pill_enabled {
            w!("隐藏桌面悬浮条")
        } else {
            w!("显示桌面悬浮条")
        };
        let (move_label, move_target) = if self.effective_align_left {
            (w!("移至任务栏右侧"), TaskbarAlign::Right)
        } else {
            (w!("移至任务栏左侧"), TaskbarAlign::Left)
        };
        let items: [(usize, Option<PCWSTR>); 12] = [
            (1, Some(w!("打开 / 收起看板"))),
            (2, Some(w!("显示主窗口"))),
            (3, Some(w!("立即刷新行情"))),
            (0, None),
            (4, Some(w!("隐藏任务栏看盘"))),
            (9, Some(move_label)),
            (10, Some(w!("重置水平偏移"))),
            (5, Some(pill_label)),
            (6, Some(w!("重置悬浮条位置（右下角）"))),
            (7, Some(w!("设置..."))),
            (0, None),
            (8, Some(w!("退出盘眼 PanEye"))),
        ];

        for (id, label) in items.iter() {
            match label {
                Some(text) => {
                    let _ = unsafe { AppendMenuW(hmenu, MF_STRING, *id, *text) };
                }
                None => {
                    let _ = unsafe { AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null()) };
                }
            }
        }

        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            let _ = unsafe { SetForegroundWindow(self.hwnd) };
            let cmd = unsafe {
                TrackPopupMenu(
                    hmenu,
                    TPM_LEFTALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
                    pt.x,
                    pt.y,
                    None,
                    self.hwnd,
                    None,
                )
            }
            .0 as usize;

            let event = match cmd {
                1 => {
                    let mut rect = RECT::default();
                    if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_ok() {
                        Some(TaskbarEvent::TogglePanel(rect))
                    } else {
                        None
                    }
                }
                2 => Some(TaskbarEvent::OpenMainWindow),
                3 => Some(TaskbarEvent::RefreshQuotes),
                4 => Some(TaskbarEvent::ToggleTaskbar),
                9 => Some(TaskbarEvent::SwitchAlign(move_target)),
                10 => Some(TaskbarEvent::SetTaskbarOffset(0)),
                5 => Some(TaskbarEvent::ToggleFloatingBar),
                6 => Some(TaskbarEvent::ResetFloatingBarPos),
                7 => Some(TaskbarEvent::OpenSettings),
                8 => Some(TaskbarEvent::QuitApp),
                _ => None,
            };
            if let Some(ev) = event {
                let _ = self.event_tx.send(ev);
            }
        }
        let _ = unsafe { DestroyMenu(hmenu) };
    }
}

unsafe extern "system" fn widget_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize) };
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }

    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WidgetState;
    if !state_ptr.is_null() {
        let state = unsafe { &mut *state_ptr };
        if message == taskbar_created_message() {
            state.attach_and_position();
            return LRESULT(0);
        }
        match message {
            WM_CREATE => {
                state.hwnd = hwnd;
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let _ = unsafe { BeginPaint(hwnd, &mut ps) };
                let _ = unsafe { EndPaint(hwnd, &ps) };
                return LRESULT(0);
            }
            WM_TIMER => {
                if wparam.0 == HEALTH_TIMER_ID {
                    state.check_health();
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let mut pt = POINT::default();
                if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                    state.drag = Some(DragState {
                        start_cursor_x: pt.x,
                        start_offset_px: state.config.offset_px,
                        moved: false,
                    });
                    let _ = unsafe { SetCapture(hwnd) };
                }
                state.suppress_next_lbuttonup = false;
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let mut pt = POINT::default();
                if state.drag.is_some() && unsafe { GetCursorPos(&mut pt) }.is_ok() {
                    let scale = state.dpi.max(96) as f32 / 96.0;
                    let (next, changed) = {
                        let drag = state.drag.as_mut().expect("drag checked above");
                        let dx = pt.x - drag.start_cursor_x;
                        if !drag.moved && dx.abs() >= DRAG_THRESHOLD_PX {
                            drag.moved = true;
                        }
                        if drag.moved {
                            let delta = (dx as f32 / scale).round() as i32;
                            let next = (drag.start_offset_px + delta)
                                .clamp(-TASKBAR_OFFSET_LIMIT, TASKBAR_OFFSET_LIMIT);
                            (next, next != state.config.offset_px)
                        } else {
                            (0, false)
                        }
                    };
                    if changed {
                        state.config.offset_px = next;
                        state.reposition_for_offset();
                    }
                }
                return LRESULT(0);
            }
            WM_LBUTTONDBLCLK => {
                state.drag = None;
                state.suppress_next_lbuttonup = true;
                let _ = state.event_tx.send(TaskbarEvent::OpenMainWindow);
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let drag = state.drag.take();
                if drag.is_some() {
                    let _ = unsafe { ReleaseCapture() };
                }
                if state.suppress_next_lbuttonup {
                    state.suppress_next_lbuttonup = false;
                    return LRESULT(0);
                }
                match drag {
                    Some(d) if d.moved => {
                        // 拖动结束：把最终偏移交给状态层落盘，sync 时会按新偏移重排。
                        let _ = state
                            .event_tx
                            .send(TaskbarEvent::SetTaskbarOffset(state.config.offset_px));
                    }
                    _ => {
                        let mut rect = RECT::default();
                        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
                            let _ = state.event_tx.send(TaskbarEvent::TogglePanel(rect));
                        }
                    }
                }
                return LRESULT(0);
            }
            WM_CAPTURECHANGED => {
                // 捕获被系统收回（切窗、弹窗等）：结束拖动并保留已拖出的偏移。
                if state.drag.take().is_some() {
                    let _ = state
                        .event_tx
                        .send(TaskbarEvent::SetTaskbarOffset(state.config.offset_px));
                }
                return LRESULT(0);
            }
            WM_RBUTTONDOWN => return LRESULT(0),
            WM_RBUTTONUP => {
                state.show_context_menu();
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
                if ACTIVE_TASKBAR_HWND.load(Ordering::Relaxed) == hwnd.0 as isize {
                    ACTIVE_TASKBAR_HWND.store(0, Ordering::Relaxed);
                }
                drop(unsafe { Box::from_raw(state_ptr) });
                return LRESULT(0);
            }
            _ => {}
        }
    }

    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

pub struct TaskbarWidget {
    hwnd: HWND,
    event_tx: UnboundedSender<TaskbarEvent>,
    closed: bool,
}

impl TaskbarWidget {
    fn create_widget_hwnd(
        render: TaskbarRenderData,
        config: TaskbarVisualConfig,
        pill_enabled: bool,
        event_tx: UnboundedSender<TaskbarEvent>,
    ) -> anyhow::Result<HWND> {
        if !register_widget_class() {
            anyhow::bail!("failed to register taskbar widget window class");
        }
        let hinst = module_instance().ok_or_else(|| anyhow::anyhow!("missing HINSTANCE"))?;
        let state = Box::new(WidgetState {
            hwnd: HWND::default(),
            event_tx,
            render,
            config,
            pill_enabled,
            light_taskbar: system_uses_light_theme(),
            dpi: 96,
            h_taskbar: None,
            attached: false,
            last_width: 120,
            last_screen_rect: (0, 0, 0, 0),
            effective_align_left: false,
            suppress_next_lbuttonup: false,
            drag: None,
        });
        let raw_state = Box::into_raw(state);

        let hwnd = match unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                TASKBAR_WIDGET_CLASS,
                w!("PanEyeTaskbar"),
                WS_POPUP,
                0,
                0,
                120,
                40,
                None,
                None,
                Some(hinst),
                Some(raw_state.cast()),
            )
        } {
            Ok(h) => h,
            Err(err) => {
                drop(unsafe { Box::from_raw(raw_state) });
                return Err(err.into());
            }
        };

        ACTIVE_TASKBAR_HWND.store(hwnd.0 as isize, Ordering::Relaxed);

        let state_ref = unsafe { &mut *raw_state };
        state_ref.hwnd = hwnd;

        state_ref.attach_and_position();
        let _ = unsafe { SetTimer(Some(hwnd), HEALTH_TIMER_ID, HEALTH_TIMER_MS, None) };

        Ok(hwnd)
    }

    pub fn new(
        render: TaskbarRenderData,
        config: TaskbarVisualConfig,
        pill_enabled: bool,
        event_tx: UnboundedSender<TaskbarEvent>,
    ) -> anyhow::Result<Self> {
        let hwnd = Self::create_widget_hwnd(render, config, pill_enabled, event_tx.clone())?;
        Ok(Self {
            hwnd,
            event_tx,
            closed: false,
        })
    }

    pub fn sync(
        &mut self,
        render: TaskbarRenderData,
        config: TaskbarVisualConfig,
        pill_enabled: bool,
    ) {
        if self.closed {
            return;
        }
        if !unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
            if find_primary_taskbar_handles().is_some()
                && let Ok(new_hwnd) =
                    Self::create_widget_hwnd(render, config, pill_enabled, self.event_tx.clone())
            {
                self.hwnd = new_hwnd;
            }
            return;
        }
        let state_ptr = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as *mut WidgetState;
        if state_ptr.is_null() {
            return;
        }
        let state = unsafe { &mut *state_ptr };
        let render_changed = state.render != render;
        let config_changed = state.config != config;
        state.pill_enabled = pill_enabled;
        if !render_changed && !config_changed {
            return;
        }

        state.render = render;
        state.config = config;
        state.attach_and_position();
    }

    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        if unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
            let _ = unsafe { KillTimer(Some(self.hwnd), HEALTH_TIMER_ID) };
            let _ = unsafe { DestroyWindow(self.hwnd) };
        }
        if ACTIVE_TASKBAR_HWND.load(Ordering::Relaxed) == self.hwnd.0 as isize {
            ACTIVE_TASKBAR_HWND.store(0, Ordering::Relaxed);
        }
    }
}

impl Drop for TaskbarWidget {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use paneye_core::{TaskbarAlign, TaskbarColorStyle};

    use super::{
        DividerLine, compose_premultiplied_bgra, compute_taskbar_slot_rect, draw_dividers_premul,
        resolve_taskbar_colors, rgb,
    };

    #[test]
    fn resolves_distinct_colors_for_dark_light_and_stealth() {
        let dark_color = resolve_taskbar_colors(false, TaskbarColorStyle::RedUpGreenDown);
        let light_color = resolve_taskbar_colors(true, TaskbarColorStyle::RedUpGreenDown);
        assert_ne!(dark_color.label, light_color.label);
        assert_ne!(dark_color.price, light_color.price);
        assert_ne!(dark_color.price, dark_color.up);
        assert_ne!(dark_color.price, dark_color.down);
        assert_ne!(dark_color.divider, light_color.divider);
        assert_ne!(dark_color.up, dark_color.down);
        assert_ne!(light_color.up, light_color.down);

        let dark_stealth = resolve_taskbar_colors(false, TaskbarColorStyle::StealthMono);
        assert_eq!(dark_stealth.up, dark_stealth.down);
        assert_ne!(dark_stealth.price, dark_stealth.label);
        assert_ne!(dark_stealth.offline, dark_stealth.label);

        let light_stealth = resolve_taskbar_colors(true, TaskbarColorStyle::StealthMono);
        assert_eq!(light_stealth.up, light_stealth.down);
        assert_ne!(light_stealth.price, light_stealth.label);
        assert_eq!(rgb(10, 20, 30).0, 0x001E_140A);
    }

    #[test]
    fn draws_translucent_dividers_and_keeps_transparent_background_clickable() {
        let cw = 20_i32;
        let ch = 20_i32;
        let mut buf = vec![0_u8; (cw * ch * 4) as usize];
        for px in buf.chunks_exact_mut(4) {
            px[3] = 1; // transparent hit-test placeholder from compose_premultiplied_bgra
        }
        // White text pixel at (10, 10)
        let text_idx = ((10 * cw + 10) * 4) as usize;
        buf[text_idx..text_idx + 4].copy_from_slice(&[255, 255, 255, 255]);

        let div = DividerLine {
            x: 15,
            y_top: 5,
            y_bot: 15,
            w: 1,
            color: rgb(148, 163, 184),
        };
        draw_dividers_premul(&mut buf, cw, ch, &[div]);

        // Unpainted background stays transparent [0, 0, 0, 1] (no hover fill)
        assert_eq!(&buf[0..4], &[0, 0, 0, 1]);
        // Existing text stays crisp white
        assert_eq!(&buf[text_idx..text_idx + 4], &[255, 255, 255, 255]);
        // Divider pixel has soft alpha = 70
        let div_idx = ((10 * cw + 15) * 4) as usize;
        assert_eq!(buf[div_idx + 3], 70);
        for px in buf.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
            assert!(px[3] >= 1);
        }
    }

    #[test]
    fn composes_premultiplied_bgra_for_background_opaque_and_antialiased_pixels() {
        let mut black = vec![
            0, 0, 0, 0, // background on black
            0, 0, 0, 0, // opaque black text on black
            255, 255, 255, 0, // opaque white text on black
            54, 54, 128, 0, // 50% red glyph edge on black
        ];
        let white = vec![
            255, 255, 255, 255, // background on white
            0, 0, 0, 255, // opaque black text on white
            255, 255, 255, 255, // opaque white text on white
            181, 181, 255, 255, // 50% red glyph edge on white
        ];

        compose_premultiplied_bgra(&mut black, &white);

        assert_eq!(&black[0..4], &[0, 0, 0, 1]);
        assert_eq!(&black[4..8], &[0, 0, 0, 255]);
        assert_eq!(&black[8..12], &[255, 255, 255, 255]);
        assert_eq!(&black[12..16], &[54, 54, 128, 128]);
        for px in black.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }

    #[test]
    fn computes_taskbar_slot_rect_for_right_left_dpi_and_clamping() {
        // Standard 1080p 96 DPI Win11 taskbar (48px tall)
        let tb = (0, 1032, 1920, 1080);
        let tray = Some((1720, 1032, 1920, 1080));

        let right = compute_taskbar_slot_rect(
            tb,
            tray,
            96,
            140,
            TaskbarAlign::Right,
            0,
            true,
            true,
        );
        assert_eq!(right, (1720 - 8 - 140, 1034, 140, 44));

        // Offset scales by DPI (at 144 DPI = 1.5x, -24 logical -> -36 physical px)
        let tb_hidpi = (0, 1368, 2560, 1440);
        let tray_hidpi = Some((2260, 1368, 2560, 1440));
        let right_hidpi_offset = compute_taskbar_slot_rect(
            tb_hidpi,
            tray_hidpi,
            144,
            210,
            TaskbarAlign::Right,
            -24,
            true,
            true,
        );
        assert_eq!(right_hidpi_offset, (2260 - 12 - 210 - 36, 1371, 210, 66));

        // Auto on centered Win11 taskbar without widgets docks on left at 12px * scale
        let auto_center_no_widgets = compute_taskbar_slot_rect(
            tb,
            tray,
            96,
            140,
            TaskbarAlign::Auto,
            0,
            true,
            false,
        );
        assert_eq!(auto_center_no_widgets, (12, 1034, 140, 44));

        let tb_200 = (0, 2064, 3840, 2160);
        let auto_center_200 = compute_taskbar_slot_rect(
            tb_200,
            Some((3440, 2064, 3840, 2160)),
            192,
            280,
            TaskbarAlign::Auto,
            0,
            true,
            false,
        );
        assert_eq!(auto_center_200, (24, 2068, 280, 88));

        // Auto on centered Win11 taskbar with widgets enabled leaves 168px margin
        let auto_center_widgets = compute_taskbar_slot_rect(
            tb,
            tray,
            96,
            140,
            TaskbarAlign::Auto,
            0,
            true,
            true,
        );
        assert_eq!(auto_center_widgets, (168, 1034, 140, 44));

        // Auto on left-aligned taskbar docks on the right next to tray_rect
        let auto_left_taskbar = compute_taskbar_slot_rect(
            tb,
            tray,
            96,
            140,
            TaskbarAlign::Auto,
            0,
            false,
            true,
        );
        assert_eq!(auto_left_taskbar, (1720 - 8 - 140, 1034, 140, 44));

        // Invalid/left-of-center tray_rect falls back cleanly to tb_right - fallback_tray - w
        let invalid_tray = compute_taskbar_slot_rect(
            tb,
            Some((200, 1032, 400, 1080)),
            96,
            140,
            TaskbarAlign::Right,
            0,
            false,
            false,
        );
        assert_eq!(invalid_tray, (1920 - 220 - 140, 1034, 140, 44));

        // 150% DPI (144) on 72px taskbar scales margins & height
        let hidpi = compute_taskbar_slot_rect(
            tb_hidpi,
            tray_hidpi,
            144,
            210,
            TaskbarAlign::Right,
            0,
            true,
            true,
        );
        assert_eq!(hidpi, (2260 - 12 - 210, 1371, 210, 66));

        // Extreme negative/positive offsets clamp cleanly inside taskbar bounds
        let clamp_min = compute_taskbar_slot_rect(
            tb,
            tray,
            96,
            140,
            TaskbarAlign::Left,
            -5000,
            true,
            true,
        );
        assert_eq!(clamp_min.0, 4);

        let clamp_max = compute_taskbar_slot_rect(
            tb,
            tray,
            96,
            140,
            TaskbarAlign::Right,
            5000,
            true,
            true,
        );
        assert_eq!(clamp_max.0, 1920 - 140 - 4);
    }
}
