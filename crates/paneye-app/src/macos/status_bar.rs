#![cfg(target_os = "macos")]

use std::cell::{Cell, RefCell};

use block2::RcBlock;
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class,
    rc::Retained,
    runtime::{AnyObject, Bool, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSAttributedStringNSStringDrawing, NSCellImagePosition, NSColor,
    NSCompositingOperation, NSControlStateValueOff, NSControlStateValueOn, NSEventMask,
    NSEventModifierFlags, NSEventType, NSFont, NSFontAttributeName, NSFontWeightMedium,
    NSFontWeightRegular, NSForegroundColorAttributeName, NSImage, NSImageSymbolConfiguration,
    NSImageSymbolScale, NSLineBreakMode, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar,
    NSStatusBarButton, NSStatusItem, NSVariableStatusItemLength, NSView,
};
use objc2_foundation::{
    NSAttributedString, NSAttributedStringKey, NSDictionary, NSMutableAttributedString,
    NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSUserDefaults,
};
use paneye_core::{ColoredSpan, DisplayMode, MenubarSummary, PriceDirection};
use tokio::sync::mpsc::UnboundedSender;

use crate::tray_controller::build_status_dot_icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacStatusEvent {
    TogglePanel,
    OpenMainWindow,
    RefreshQuotes,
    SetDisplayMode(DisplayMode),
    OpenSettings,
    QuitApp,
}

const TAG_OPEN_MAIN: isize = 1;
const TAG_TOGGLE_PANEL: isize = 2;
const TAG_REFRESH: isize = 3;
const TAG_SETTINGS: isize = 4;
const TAG_QUIT: isize = 5;
const TAG_MODE_BASE: isize = 100;

const AUTOSAVE_NAME: &str = "PanEyeStatus";
const PREFERRED_POS_KEY: &str = "NSStatusItem Preferred Position PanEyeStatus";
/// Small positive value places the status item near the right side among third-party tray items.
const DEFAULT_RIGHT_POS: f64 = 60.0;
/// Reference string matching the screenshot (`● 哈药股份 +10.06%`) used to lock status bar width.
const FIXED_WIDTH_SAMPLE: &str = "哈药股份 +10.06%";

struct TargetIvars {
    mtm: MainThreadMarker,
    event_tx: UnboundedSender<MacStatusEvent>,
    status_item: RefCell<Option<Retained<NSStatusItem>>>,
    context_menu: RefCell<Option<Retained<NSMenu>>>,
    mode_items: RefCell<Vec<(DisplayMode, Retained<NSMenuItem>)>>,
    opening_menu: Cell<bool>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = TargetIvars]
    struct StatusItemTarget;

    unsafe impl NSObjectProtocol for StatusItemTarget {}

    unsafe impl NSMenuDelegate for StatusItemTarget {
        #[unsafe(method(menuDidClose:))]
        fn menu_did_close(&self, _menu: &NSMenu) {
            let status_item = self.ivars().status_item.borrow().clone();
            if let Some(item) = status_item {
                item.setMenu(None);
            }
        }
    }

    impl StatusItemTarget {
        #[unsafe(method(onStatusItemClick:))]
        fn on_status_item_click(&self, sender: &NSStatusBarButton) {
            if self.ivars().opening_menu.get() {
                return;
            }
            let is_secondary = NSApplication::sharedApplication(self.ivars().mtm)
                .currentEvent()
                .is_some_and(|ev| {
                    matches!(
                        ev.r#type(),
                        NSEventType::RightMouseDown | NSEventType::RightMouseUp
                    ) || ev.modifierFlags().contains(NSEventModifierFlags::Control)
                });

            if is_secondary {
                let status_item = self.ivars().status_item.borrow().clone();
                let menu = self.ivars().context_menu.borrow().clone();
                if let (Some(status_item), Some(menu)) = (status_item, menu) {
                    self.ivars().opening_menu.set(true);
                    status_item.setMenu(Some(&menu));
                    unsafe { sender.performClick(None) };
                    status_item.setMenu(None);
                    self.ivars().opening_menu.set(false);
                }
            } else {
                let _ = self.ivars().event_tx.send(MacStatusEvent::TogglePanel);
            }
        }

        #[unsafe(method(onMenuAction:))]
        fn on_menu_action(&self, sender: &NSMenuItem) {
            let tag = sender.tag();
            let event = match tag {
                TAG_OPEN_MAIN => Some(MacStatusEvent::OpenMainWindow),
                TAG_TOGGLE_PANEL => Some(MacStatusEvent::TogglePanel),
                TAG_REFRESH => Some(MacStatusEvent::RefreshQuotes),
                TAG_SETTINGS => Some(MacStatusEvent::OpenSettings),
                TAG_QUIT => Some(MacStatusEvent::QuitApp),
                _ if tag >= TAG_MODE_BASE => {
                    let idx = (tag - TAG_MODE_BASE) as usize;
                    DisplayMode::UI_MODES
                        .get(idx)
                        .copied()
                        .map(MacStatusEvent::SetDisplayMode)
                }
                _ => None,
            };
            if let Some(ev) = event {
                let _ = self.ivars().event_tx.send(ev);
            }
        }
    }
);

impl StatusItemTarget {
    fn new(mtm: MainThreadMarker, event_tx: UnboundedSender<MacStatusEvent>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TargetIvars {
            mtm,
            event_tx,
            status_item: RefCell::new(None),
            context_menu: RefCell::new(None),
            mode_items: RefCell::new(Vec::new()),
            opening_menu: Cell::new(false),
        });
        unsafe { objc2::msg_send![super(this), init] }
    }

    fn set_status_item(&self, item: Option<Retained<NSStatusItem>>) {
        *self.ivars().status_item.borrow_mut() = item;
    }

    fn set_context_menu(
        &self,
        menu: Retained<NSMenu>,
        mode_items: Vec<(DisplayMode, Retained<NSMenuItem>)>,
    ) {
        *self.ivars().context_menu.borrow_mut() = Some(menu);
        *self.ivars().mode_items.borrow_mut() = mode_items;
    }

    fn update_display_mode(&self, active: DisplayMode) {
        for (mode, item) in self.ivars().mode_items.borrow().iter() {
            item.setState(if *mode == active {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
    }

    fn clear_refs(&self) {
        *self.ivars().status_item.borrow_mut() = None;
        *self.ivars().context_menu.borrow_mut() = None;
        self.ivars().mode_items.borrow_mut().clear();
    }
}

pub struct MacStatusBar {
    mtm: MainThreadMarker,
    status_bar: Retained<NSStatusBar>,
    status_item: Retained<NSStatusItem>,
    target: Retained<StatusItemTarget>,
    dot_image: Option<Retained<NSImage>>,
    last_spans: Option<Vec<ColoredSpan>>,
    last_tooltip: Option<String>,
    last_direction: Option<PriceDirection>,
    last_summary: Option<MenubarSummary>,
    last_display_mode: Option<DisplayMode>,
    fixed_length: f64,
    closed: bool,
}

impl MacStatusBar {
    pub fn new(event_tx: UnboundedSender<MacStatusEvent>) -> anyhow::Result<Self> {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| anyhow::anyhow!("MacStatusBar must be created on main thread"))?;

        ensure_default_right_position();

        let status_bar = NSStatusBar::systemStatusBar();
        let status_item = create_configured_status_item(&status_bar);
        let target = StatusItemTarget::new(mtm, event_tx);
        target.set_status_item(Some(status_item.clone()));
        let (menu, mode_items) = build_context_menu(&target, mtm);
        target.set_context_menu(menu, mode_items);
        wire_button(&status_item, &target, mtm);

        let fixed_length = measure_fixed_status_length(&status_item, mtm);
        status_item.setLength(fixed_length);

        Ok(Self {
            mtm,
            status_bar,
            status_item,
            target,
            dot_image: None,
            last_spans: None,
            last_tooltip: None,
            last_direction: None,
            last_summary: None,
            last_display_mode: None,
            fixed_length,
            closed: false,
        })
    }

    pub fn sync_display_mode(&mut self, mode: DisplayMode) {
        if self.closed || self.last_display_mode == Some(mode) {
            return;
        }
        self.target.update_display_mode(mode);
        self.last_display_mode = Some(mode);
    }

    pub fn apply_summary(&mut self, summary: &MenubarSummary) {
        if self.closed {
            return;
        }
        self.last_summary = Some(summary.clone());

        let Some(button) = self.status_item.button(self.mtm) else {
            return;
        };

        if self.last_direction != Some(summary.direction)
            && let Ok(icon) = build_status_dot_icon(summary.direction)
            && let Ok(ns_img) = icon.to_ns_image()
        {
            self.dot_image = Some(ns_img);
            button.setImage(self.dot_image.as_deref());
            NSView::setNeedsDisplay(&button, true);
            self.last_direction = Some(summary.direction);
        }

        if self.last_tooltip.as_deref() != Some(&summary.tooltip) {
            let tip = NSString::from_str(&summary.tooltip);
            button.setToolTip(Some(&tip));
            self.last_tooltip = Some(summary.tooltip.clone());
        }

        if self.last_spans.as_ref() != Some(&summary.spans) {
            if summary.spans.is_empty() {
                button.setAttributedTitle(&NSAttributedString::new());
                button.setTitle(&NSString::new());
                button.setImagePosition(NSCellImagePosition::ImageOnly);
            } else {
                let attr = build_attributed_title(&summary.spans);
                button.setImagePosition(NSCellImagePosition::ImageLeft);
                button.setAttributedTitle(&attr);
            }
            self.last_spans = Some(summary.spans.clone());
        }
    }

    pub fn anchor_rect_cocoa(&self) -> Option<(f64, f64, f64, f64)> {
        if self.closed {
            return None;
        }
        let button = self.status_item.button(self.mtm)?;
        let win = button.window()?;
        let frame = win.frame();
        if frame.size.width <= 1.0 {
            return None;
        }
        Some((
            frame.origin.x,
            frame.origin.y,
            frame.size.width,
            frame.size.height,
        ))
    }

    pub fn reset_position_right(&mut self) {
        if self.closed {
            return;
        }
        self.status_item.setMenu(None);
        self.status_bar.removeStatusItem(&self.status_item);
        let defaults = NSUserDefaults::standardUserDefaults();
        defaults.setDouble_forKey(DEFAULT_RIGHT_POS, &NSString::from_str(PREFERRED_POS_KEY));

        self.status_item = create_configured_status_item(&self.status_bar);
        self.target.set_status_item(Some(self.status_item.clone()));
        wire_button(&self.status_item, &self.target, self.mtm);
        self.status_item.setLength(self.fixed_length);

        self.last_spans = None;
        self.last_tooltip = None;
        self.last_direction = None;
        if let Some(summary) = self.last_summary.clone() {
            self.apply_summary(&summary);
        }
    }

    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.status_item.setMenu(None);
        if let Some(button) = self.status_item.button(self.mtm) {
            unsafe {
                button.setAction(None);
                button.setTarget(None);
            }
        }
        self.status_bar.removeStatusItem(&self.status_item);
        self.target.clear_refs();
        self.dot_image = None;
        self.closed = true;
    }
}

impl Drop for MacStatusBar {
    fn drop(&mut self) {
        self.close();
    }
}

fn build_menu_symbol_icon(symbol_name: &str) -> Option<Retained<NSImage>> {
    const BOX_SIZE: f64 = 16.0;
    const MAX_GLYPH: f64 = 13.5;

    let raw = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol_name),
        None,
    )?;
    let cfg = NSImageSymbolConfiguration::configurationWithPointSize_weight_scale(
        13.0,
        unsafe { NSFontWeightRegular },
        NSImageSymbolScale::Small,
    );
    let configured = raw.imageWithSymbolConfiguration(&cfg).unwrap_or(raw);
    let src_size = configured.size();
    if src_size.width <= 0.0 || src_size.height <= 0.0 {
        return Some(configured);
    }

    let scale = (MAX_GLYPH / src_size.width)
        .min(MAX_GLYPH / src_size.height)
        .min(1.0);
    let draw_w = src_size.width * scale;
    let draw_h = src_size.height * scale;
    let dst = NSRect::new(
        NSPoint::new((BOX_SIZE - draw_w) * 0.5, (BOX_SIZE - draw_h) * 0.5),
        NSSize::new(draw_w, draw_h),
    );
    let zero_rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
    let handler = RcBlock::new(move |_bounds: NSRect| -> Bool {
        configured.drawInRect_fromRect_operation_fraction(
            dst,
            zero_rect,
            NSCompositingOperation::SourceOver,
            1.0,
        );
        Bool::YES
    });
    let boxed = NSImage::imageWithSize_flipped_drawingHandler(
        NSSize::new(BOX_SIZE, BOX_SIZE),
        false,
        &handler,
    );
    boxed.setTemplate(true);
    Some(boxed)
}

fn make_menu_item(
    title: &str,
    symbol_name: Option<&str>,
    action: Option<objc2::runtime::Sel>,
    tag: isize,
    target: Option<&StatusItemTarget>,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::new(),
        )
    };
    item.setTag(tag);
    item.setEnabled(true);
    if let Some(t) = target {
        unsafe { item.setTarget(Some(t.as_ref())) };
    }
    if let Some(sym) = symbol_name
        && let Some(img) = build_menu_symbol_icon(sym)
    {
        item.setImage(Some(&img));
    }
    item
}

fn build_context_menu(
    target: &StatusItemTarget,
    mtm: MainThreadMarker,
) -> (Retained<NSMenu>, Vec<(DisplayMode, Retained<NSMenuItem>)>) {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("PanEye"));
    menu.setDelegate(Some(ProtocolObject::from_ref(target)));

    let mut mode_items = Vec::with_capacity(DisplayMode::UI_MODES.len());

    menu.addItem(&make_menu_item(
        "显示主窗口",
        Some("macwindow"),
        Some(objc2::sel!(onMenuAction:)),
        TAG_OPEN_MAIN,
        Some(target),
        mtm,
    ));
    menu.addItem(&make_menu_item(
        "打开 / 收起看板",
        Some("list.bullet.rectangle"),
        Some(objc2::sel!(onMenuAction:)),
        TAG_TOGGLE_PANEL,
        Some(target),
        mtm,
    ));
    menu.addItem(&make_menu_item(
        "立即刷新行情",
        Some("arrow.clockwise"),
        Some(objc2::sel!(onMenuAction:)),
        TAG_REFRESH,
        Some(target),
        mtm,
    ));

    menu.addItem(&NSMenuItem::separatorItem(mtm));

    let mode_parent = make_menu_item("显示模式", Some("eye"), None, 0, None, mtm);
    let mode_submenu =
        NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("显示模式"));
    for (idx, &mode) in DisplayMode::UI_MODES.iter().enumerate() {
        let sub = make_menu_item(
            mode.label_zh(),
            None,
            Some(objc2::sel!(onMenuAction:)),
            TAG_MODE_BASE + idx as isize,
            Some(target),
            mtm,
        );
        mode_submenu.addItem(&sub);
        mode_items.push((mode, sub));
    }
    mode_parent.setSubmenu(Some(&mode_submenu));
    menu.addItem(&mode_parent);

    menu.addItem(&make_menu_item(
        "设置...",
        Some("gearshape"),
        Some(objc2::sel!(onMenuAction:)),
        TAG_SETTINGS,
        Some(target),
        mtm,
    ));

    menu.addItem(&NSMenuItem::separatorItem(mtm));

    menu.addItem(&make_menu_item(
        "退出盘眼",
        Some("power"),
        Some(objc2::sel!(onMenuAction:)),
        TAG_QUIT,
        Some(target),
        mtm,
    ));

    (menu, mode_items)
}

fn ensure_default_right_position() {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(PREFERRED_POS_KEY);
    if defaults.objectForKey(&key).is_none() {
        defaults.setDouble_forKey(DEFAULT_RIGHT_POS, &key);
    }
}

fn create_configured_status_item(status_bar: &NSStatusBar) -> Retained<NSStatusItem> {
    let item = status_bar.statusItemWithLength(NSVariableStatusItemLength);
    item.setAutosaveName(Some(&NSString::from_str(AUTOSAVE_NAME)));
    item.setVisible(true);
    item
}

fn wire_button(
    status_item: &NSStatusItem,
    target: &StatusItemTarget,
    mtm: MainThreadMarker,
) {
    if let Some(button) = status_item.button(mtm) {
        button.setImageHugsTitle(true);
        button.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let _ = button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseDown);
        unsafe {
            button.setTarget(Some(target.as_ref()));
            button.setAction(Some(objc2::sel!(onStatusItemClick:)));
        }
    }
}

fn measure_fixed_status_length(status_item: &NSStatusItem, mtm: MainThreadMarker) -> f64 {
    let sample_spans = [ColoredSpan {
        text: FIXED_WIDTH_SAMPLE.to_string(),
        direction: PriceDirection::Flat,
    }];
    let sample_attr = build_attributed_title(&sample_spans);
    let text_w = sample_attr.size().width;

    if let Some(button) = status_item.button(mtm) {
        if let Ok(icon) = build_status_dot_icon(PriceDirection::Flat)
            && let Ok(ns_img) = icon.to_ns_image()
        {
            button.setImage(Some(&ns_img));
        }
        button.setImagePosition(NSCellImagePosition::ImageLeft);
        button.setAttributedTitle(&sample_attr);
        let fit_w = button.sizeThatFits(NSSize::new(500.0, 24.0)).width;
        return (fit_w + 4.0).max(text_w + 26.0).ceil();
    }

    (text_w + 26.0).ceil()
}

fn build_attributed_title(spans: &[ColoredSpan]) -> Retained<NSAttributedString> {
    let total = NSMutableAttributedString::new();
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(12.5, unsafe { NSFontWeightMedium });
    let font_obj: &AnyObject = unsafe { &*Retained::as_ptr(&font).cast::<AnyObject>() };
    let font_key: &NSAttributedStringKey = unsafe { NSFontAttributeName };
    let color_key: &NSAttributedStringKey = unsafe { NSForegroundColorAttributeName };

    for span in spans {
        let color = match span.direction {
            PriceDirection::Up => NSColor::colorWithSRGBRed_green_blue_alpha(0.941, 0.271, 0.294, 1.0),
            PriceDirection::Down => NSColor::colorWithSRGBRed_green_blue_alpha(0.133, 0.690, 0.490, 1.0),
            PriceDirection::Offline => NSColor::colorWithSRGBRed_green_blue_alpha(0.961, 0.651, 0.137, 1.0),
            PriceDirection::Flat => NSColor::labelColor(),
        };
        let color_obj: &AnyObject = unsafe { &*Retained::as_ptr(&color).cast::<AnyObject>() };
        let attrs = NSDictionary::from_slices(&[font_key, color_key], &[font_obj, color_obj]);
        let chunk = unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &NSString::from_str(&span.text),
                Some(&attrs),
            )
        };
        total.appendAttributedString(&chunk);
    }

    Retained::into_super(total)
}
