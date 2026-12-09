#![cfg(target_os = "macos")]

use std::cell::RefCell;

use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class,
    rc::Retained,
    runtime::AnyObject,
};
use objc2_app_kit::{
    NSApplication, NSAttributedStringNSStringDrawing, NSCellImagePosition, NSColor, NSEventMask,
    NSEventModifierFlags, NSEventType, NSFont, NSFontAttributeName, NSFontWeightMedium,
    NSForegroundColorAttributeName, NSImage, NSLineBreakMode, NSMenu, NSMenuItem, NSStatusBar,
    NSStatusBarButton, NSStatusItem, NSVariableStatusItemLength, NSView,
};
use objc2_foundation::{
    NSAttributedString, NSAttributedStringKey, NSDictionary, NSMutableAttributedString,
    NSObject, NSObjectProtocol, NSPoint, NSSize, NSString, NSUserDefaults,
};
use paneye_core::{ColoredSpan, MenubarSummary, PriceDirection};
use tokio::sync::mpsc::UnboundedSender;

use crate::tray_controller::build_status_dot_icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacStatusEvent {
    TogglePanel,
    OpenMainWindow,
    RefreshQuotes,
    OpenSettings,
    ResetPositionRight,
    QuitApp,
}

const TAG_OPEN_MAIN: isize = 1;
const TAG_TOGGLE_PANEL: isize = 2;
const TAG_REFRESH: isize = 3;
const TAG_SETTINGS: isize = 4;
const TAG_RESET_POS: isize = 5;
const TAG_QUIT: isize = 6;

const AUTOSAVE_NAME: &str = "PanEyeStatus";
const PREFERRED_POS_KEY: &str = "NSStatusItem Preferred Position PanEyeStatus";
/// Small positive value places the status item near the right side among third-party tray items.
const DEFAULT_RIGHT_POS: f64 = 60.0;
/// Reference string matching the screenshot (`● 哈药股份 +10.06%`) used to lock status bar width.
const FIXED_WIDTH_SAMPLE: &str = "哈药股份 +10.06%";

struct TargetIvars {
    mtm: MainThreadMarker,
    event_tx: UnboundedSender<MacStatusEvent>,
    context_menu: RefCell<Option<Retained<NSMenu>>>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = TargetIvars]
    struct StatusItemTarget;

    unsafe impl NSObjectProtocol for StatusItemTarget {}

    impl StatusItemTarget {
        #[unsafe(method(onStatusItemClick:))]
        fn on_status_item_click(&self, sender: &NSStatusBarButton) {
            let is_secondary = NSApplication::sharedApplication(self.ivars().mtm)
                .currentEvent()
                .is_some_and(|ev| {
                    matches!(
                        ev.r#type(),
                        NSEventType::RightMouseUp | NSEventType::RightMouseDown
                    ) || ev.modifierFlags().contains(NSEventModifierFlags::Control)
                });

            if is_secondary {
                let menu = self.ivars().context_menu.borrow().clone();
                if let Some(menu) = menu {
                    let bounds = sender.bounds();
                    let y = if sender.isFlipped() {
                        bounds.size.height + 4.0
                    } else {
                        -4.0
                    };
                    sender.highlight(true);
                    let _ = menu.popUpMenuPositioningItem_atLocation_inView(
                        None,
                        NSPoint::new(0.0, y),
                        Some(sender),
                    );
                    sender.highlight(false);
                }
            } else {
                let _ = self.ivars().event_tx.send(MacStatusEvent::TogglePanel);
            }
        }

        #[unsafe(method(onMenuAction:))]
        fn on_menu_action(&self, sender: &NSMenuItem) {
            let event = match sender.tag() {
                TAG_OPEN_MAIN => Some(MacStatusEvent::OpenMainWindow),
                TAG_TOGGLE_PANEL => Some(MacStatusEvent::TogglePanel),
                TAG_REFRESH => Some(MacStatusEvent::RefreshQuotes),
                TAG_SETTINGS => Some(MacStatusEvent::OpenSettings),
                TAG_RESET_POS => Some(MacStatusEvent::ResetPositionRight),
                TAG_QUIT => Some(MacStatusEvent::QuitApp),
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
            context_menu: RefCell::new(None),
        });
        unsafe { objc2::msg_send![super(this), init] }
    }

    fn set_context_menu(&self, menu: Retained<NSMenu>) {
        *self.ivars().context_menu.borrow_mut() = Some(menu);
    }

    fn clear_context_menu(&self) {
        *self.ivars().context_menu.borrow_mut() = None;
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
        target.set_context_menu(build_context_menu(&target, mtm));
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
            fixed_length,
            closed: false,
        })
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
        self.status_bar.removeStatusItem(&self.status_item);
        let defaults = NSUserDefaults::standardUserDefaults();
        defaults.setDouble_forKey(DEFAULT_RIGHT_POS, &NSString::from_str(PREFERRED_POS_KEY));

        self.status_item = create_configured_status_item(&self.status_bar);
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
        if let Some(button) = self.status_item.button(self.mtm) {
            unsafe {
                button.setAction(None);
                button.setTarget(None);
            }
        }
        self.status_bar.removeStatusItem(&self.status_item);
        self.target.clear_context_menu();
        self.dot_image = None;
        self.closed = true;
    }
}

impl Drop for MacStatusBar {
    fn drop(&mut self) {
        self.close();
    }
}

fn build_context_menu(target: &StatusItemTarget, mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("PanEye"));
    let add_action = |title: &str, tag: isize| {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(objc2::sel!(onMenuAction:)),
                &NSString::new(),
            )
        };
        item.setTag(tag);
        item.setEnabled(true);
        unsafe { item.setTarget(Some(target.as_ref())) };
        menu.addItem(&item);
    };

    add_action("显示主窗口", TAG_OPEN_MAIN);
    add_action("打开 / 收起看板", TAG_TOGGLE_PANEL);
    add_action("立即刷新行情", TAG_REFRESH);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add_action("设置...", TAG_SETTINGS);
    add_action("菜单栏靠右复位", TAG_RESET_POS);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add_action("退出盘眼", TAG_QUIT);

    menu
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
        let _ = button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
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
