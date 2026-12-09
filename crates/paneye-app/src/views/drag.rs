use gpui_kit::{
    AnyElement, Context, FontWeight, IntoElement, Render, SharedString, Window,
    assets::IconName as AssetIconName,
    component::Icon,
    div, prelude::*, px,
};
use paneye_core::display_code;

use crate::theme::Palette;

#[derive(Clone, Debug)]
pub struct DraggedStock {
    pub symbol: String,
    pub name: String,
    pub from_idx: usize,
}

pub struct DraggedStockPreview {
    symbol: String,
    name: String,
    palette: Palette,
    desktop: bool,
}

impl DraggedStockPreview {
    pub fn new(dragged: &DraggedStock, palette: Palette, desktop: bool) -> Self {
        Self {
            symbol: dragged.symbol.clone(),
            name: dragged.name.clone(),
            palette,
            desktop,
        }
    }
}

impl Render for DraggedStockPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let bg = if self.desktop {
            self.palette.desktop_panel2
        } else {
            self.palette.panel_bg
        };
        div()
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(6.0))
            .bg(bg)
            .border_1()
            .border_color(self.palette.accent)
            .shadow_md()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.palette.text)
                    .child(SharedString::from(self.name.clone())),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(self.palette.dim2)
                    .child(SharedString::from(display_code(&self.symbol))),
            )
    }
}

pub fn sort_indicator(is_asc: bool, is_desc: bool, palette: Palette) -> AnyElement {
    if is_asc {
        Icon::new(AssetIconName::ArrowUp)
            .size(px(10.5))
            .text_color(palette.accent)
            .into_any_element()
    } else if is_desc {
        Icon::new(AssetIconName::ArrowDown)
            .size(px(10.5))
            .text_color(palette.accent)
            .into_any_element()
    } else {
        div()
            .opacity(0.55)
            .flex()
            .items_center()
            .child(
                Icon::new(AssetIconName::ArrowUpDown)
                    .size(px(10.0))
                    .text_color(palette.dim2),
            )
            .into_any_element()
    }
}
