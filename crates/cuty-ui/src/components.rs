use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use cuty_core::{ItemAction, LauncherItem, ResolvedEntry};
use gpui::*;

use crate::theme::ThemePalette;

fn google_g_icon() -> Arc<Image> {
    static ICON: OnceLock<Arc<Image>> = OnceLock::new();
    ICON.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../assets/google-g.png").to_vec(),
        ))
    })
    .clone()
}

pub fn render_highlighted_title(title: &str, matched_indices: &[usize], accent: u32) -> Div {
    let mut container = div().flex().min_w_0().overflow_hidden().items_center().text_sm();

    if matched_indices.is_empty() {
        return container.text_color(rgb(0xf4f4f5)).child(title.to_owned());
    }

    let mut current_run = String::new();
    let mut current_is_match = false;
    let mut match_pos = 0;

    for (idx, ch) in title.chars().enumerate() {
        let is_match = matched_indices.get(match_pos).copied() == Some(idx);
        if is_match {
            match_pos += 1;
        }

        if idx > 0 && is_match != current_is_match {
            let segment = std::mem::take(&mut current_run);
            container = container.child(style_title_segment(segment, current_is_match, accent));
        }

        current_is_match = is_match;
        current_run.push(ch);
    }

    if !current_run.is_empty() {
        container = container.child(style_title_segment(current_run, current_is_match, accent));
    }

    container
}

fn style_title_segment(text: String, is_match: bool, accent: u32) -> Div {
    if is_match {
        div()
            .text_color(rgb(accent))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text)
    } else {
        div().text_color(rgb(0xf4f4f5)).child(text)
    }
}

pub fn caret(visible: bool, accent: u32) -> Div {
    // Zero-width wrapper so moving the caret between letters never shifts surrounding text.
    div()
        .relative()
        .w(px(0.0))
        .h(px(18.0))
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(-1.0))
                .w(px(2.0))
                .h(px(18.0))
                .rounded_sm()
                .bg(if visible {
                    rgb(accent)
                } else {
                    rgba(0x00000000)
                }),
        )
}

pub fn render_row_icon(
    item: &LauncherItem,
    icon_path: Option<&PathBuf>,
    p: ThemePalette,
) -> AnyElement {
    if let Some(path) = icon_path {
        return img(path.clone())
            .size(px(20.0))
            .rounded_sm()
            .flex_shrink_0()
            .into_any_element();
    }

    if let ItemAction::CopyToClipboard(glyph) = &item.action
        && item.id.starts_with("sym:")
    {
        return div()
            .flex()
            .flex_shrink_0()
            .size(px(22.0))
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(rgb(p.elevated))
            .border_1()
            .border_color(rgb(p.subtle_border))
            .text_sm()
            .text_color(rgb(0xf4f4f5))
            .child(glyph.clone())
            .into_any_element();
    }

    if matches!(item.action, ItemAction::OpenUrl(_)) && item.id.starts_with("web:google:") {
        return img(google_g_icon())
            .size(px(18.0))
            .flex_shrink_0()
            .into_any_element();
    }

    let badge = match &item.action {
        ItemAction::CopyToClipboard(_) if item.id.starts_with("calc:") => "=".to_owned(),
        ItemAction::CopyToClipboard(_) if item.id.starts_with("fx:") => "$".to_owned(),
        ItemAction::CopyToClipboard(_) => "✦".to_owned(),
        ItemAction::ToggleBluetooth => "ᛒ".to_owned(),
        ItemAction::ToggleMute => "♪".to_owned(),
        ItemAction::OpenUrl(_) | ItemAction::PromptQuicklinkQuery { .. } => "↗".to_owned(),
        ItemAction::PickScreenColor => "◉".to_owned(),
        ItemAction::ScanScreenQr => "⊞".to_owned(),
        ItemAction::CaptureScreenshot => "▣".to_owned(),
        ItemAction::OpenSystemMonitor => "⚡".to_owned(),
        ItemAction::OpenClipboard => "⧉".to_owned(),
        ItemAction::OpenTimer | ItemAction::StartTimer { .. } | ItemAction::OpenStopwatch => {
            "⏱".to_owned()
        }
        ItemAction::CreateQuicklink => "+".to_owned(),
        ItemAction::ManageQuicklinks => "≡".to_owned(),
        ItemAction::OpenSettings => "⚙".to_owned(),
        ItemAction::OpenConfig | ItemAction::ReloadApps => "⌘".to_owned(),
        ItemAction::Launch(_) if item.id.starts_with("ql:") => "▤".to_owned(),
        ItemAction::Launch(_) => item
            .title
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "·".to_owned()),
    };

    div()
        .flex()
        .flex_shrink_0()
        .size(px(20.0))
        .items_center()
        .justify_center()
        .rounded_sm()
        .bg(rgb(p.elevated))
        .text_xs()
        .text_color(rgb(p.accent))
        .child(badge)
        .into_any_element()
}

pub fn enter_action_label(entry: Option<&ResolvedEntry>) -> &'static str {
    let Some(entry) = entry else {
        return "Open";
    };
    match entry.item.action {
        ItemAction::Launch(_)
        | ItemAction::OpenSettings
        | ItemAction::OpenClipboard
        | ItemAction::OpenTimer
        | ItemAction::OpenStopwatch
        | ItemAction::OpenSystemMonitor
        | ItemAction::ManageQuicklinks => "Open",
        ItemAction::CreateQuicklink => "Create",
        ItemAction::StartTimer { .. } => "Start",
        ItemAction::PickScreenColor => "Pick",
        ItemAction::ScanScreenQr => "Scan",
        ItemAction::CaptureScreenshot => "Capture",
        ItemAction::CopyToClipboard(_) => "Copy",
        ItemAction::OpenUrl(_) if entry.item.id.starts_with("web:google:") => "Search",
        ItemAction::OpenUrl(_) => "Open",
        ItemAction::PromptQuicklinkQuery { .. } => "Search",
        ItemAction::ToggleBluetooth | ItemAction::ToggleMute => "Toggle",
        ItemAction::OpenConfig | ItemAction::ReloadApps => "Run",
    }
}

pub fn keycap(label: &'static str, p: ThemePalette) -> Div {
    div()
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .bg(rgb(p.elevated))
        .border_1()
        .border_color(rgb(p.subtle_border))
        .text_xs()
        .text_color(rgb(0xd4d4d8))
        .child(label)
}

