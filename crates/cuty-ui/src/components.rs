use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use cuty_core::{ItemAction, LauncherItem, ResolvedEntry, input::TextInput};
use gpui::*;

use crate::icons::{IconName, render_vector_badge};
use crate::theme::{
    FOOTER_HEIGHT, HEADER_HEIGHT, INNER_RADIUS, OUTER_PADDING, SECTION_GAP, ThemePalette, glass,
};

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Outer glass card container shared by all subviews.
pub fn subview_shell(alpha: u8, p: ThemePalette) -> Div {
    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(glass(p.surface, alpha))
        .border_1()
        .border_color(rgba(p.selected_border))
        .rounded(px(INNER_RADIUS))
        .p(px(OUTER_PADDING))
        .gap(px(SECTION_GAP))
}

/// Unified header bar shared by subviews.
pub fn subview_header_bar(p: ThemePalette) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .h(px(HEADER_HEIGHT))
        .items_center()
        .justify_between()
        .px_4()
        .border_b_1()
        .border_color(rgba(p.divider))
}

/// Unified footer bar shared by subviews.
pub fn subview_footer_bar(p: ThemePalette) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .h(px(FOOTER_HEIGHT))
        .items_center()
        .justify_between()
        .pt_2()
        .border_t_1()
        .border_color(rgba(p.divider))
        .text_xs()
        .text_color(rgb(p.text_muted))
}

/// Compact status pill with leading indicator dot.
pub fn status_pill(
    label: impl Into<SharedString>,
    dot_color: u32,
    bg_color: u32,
    border_color: u32,
    text_color: u32,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(rgb(bg_color))
        .border_1()
        .border_color(rgb(border_color))
        .child(div().size(px(6.0)).rounded_full().bg(rgb(dot_color)))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(text_color))
                .child(label.into()),
        )
}

/// Unified compact footer feedback indicator with leading dot.
pub fn footer_status_pill(
    label: impl Into<SharedString>,
    dot_color: u32,
    text_color: u32,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(div().size(px(6.0)).rounded_full().bg(rgb(dot_color)))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(text_color))
                .child(label.into()),
        )
}

/// Renders the mirrored back chevron (`‹`) matching Home's forward prompt (`›`).
pub fn back_chevron(id: &'static str, p: ThemePalette) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .flex_shrink_0()
        .w(px(28.0))
        .h(px(28.0))
        .items_center()
        .justify_center()
        .rounded_md()
        .hover(move |s| s.bg(rgba(p.hover_overlay)))
        .text_lg()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(p.accent))
        .child("‹")
}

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

pub fn render_highlighted_title(
    title: &str,
    matched_indices: &[usize],
    p: ThemePalette,
) -> Div {
    let mut container = div().flex().min_w_0().overflow_hidden().items_center().text_sm();

    if matched_indices.is_empty() {
        return container.text_color(rgb(p.text_primary)).child(title.to_owned());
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
            container = container.child(style_title_segment(segment, current_is_match, p));
        }

        current_is_match = is_match;
        current_run.push(ch);
    }

    if !current_run.is_empty() {
        container = container.child(style_title_segment(current_run, current_is_match, p));
    }

    container
}

fn style_title_segment(text: String, is_match: bool, p: ThemePalette) -> Div {
    if is_match {
        div()
            .text_color(rgb(p.accent))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text)
    } else {
        div().text_color(rgb(p.text_primary)).child(text)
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
            .text_color(rgb(p.text_primary))
            .child(glyph.clone())
            .into_any_element();
    }

    if matches!(item.action, ItemAction::OpenUrl(_)) && item.id.starts_with("web:google:") {
        return img(google_g_icon())
            .size(px(18.0))
            .flex_shrink_0()
            .into_any_element();
    }

    let vector_icon = match &item.action {
        ItemAction::CopyToClipboard(_) if item.id.starts_with("calc:") => Some(IconName::Calculator),
        ItemAction::CopyToClipboard(_) if item.id.starts_with("fx:") => Some(IconName::Dollar),
        ItemAction::CopyToClipboard(_) => Some(IconName::Sparkles),
        ItemAction::ToggleBluetooth => Some(IconName::Bluetooth),
        ItemAction::ToggleMute => Some(IconName::VolumeOff),
        ItemAction::OpenUrl(_) | ItemAction::PromptQuicklinkQuery { .. } => Some(IconName::Link),
        ItemAction::PickScreenColor => Some(IconName::Pipette),
        ItemAction::ScanScreenQr => Some(IconName::QrCode),
        ItemAction::CaptureScreenshot => Some(IconName::Screenshot),
        ItemAction::OpenSystemMonitor => Some(IconName::Activity),
        ItemAction::OpenClipboard => Some(IconName::Clipboard),
        ItemAction::OpenNotes | ItemAction::CreateQuickNote(_) => Some(IconName::Notes),
        ItemAction::OpenTimer | ItemAction::StartTimer { .. } => Some(IconName::Timer),
        ItemAction::OpenStopwatch => Some(IconName::Stopwatch),
        ItemAction::CreateQuicklink => Some(IconName::Plus),
        ItemAction::ManageQuicklinks => Some(IconName::Bookmarks),
        ItemAction::OpenSettings => Some(IconName::Settings),
        ItemAction::OpenConfig => Some(IconName::FileCode),
        ItemAction::ReloadApps => Some(IconName::Refresh),
        ItemAction::Launch(_) if item.id.starts_with("ql:") => Some(IconName::Folder),
        ItemAction::Launch(_) => None,
    };

    if let Some(icon) = vector_icon {
        return render_vector_badge(icon, p);
    }

    let initial = item
        .title
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "·".to_owned());

    div()
        .flex()
        .flex_shrink_0()
        .size(px(22.0))
        .items_center()
        .justify_center()
        .rounded_md()
        .bg(rgb(p.elevated))
        .border_1()
        .border_color(rgb(p.subtle_border))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(p.accent))
        .child(initial)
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
        | ItemAction::OpenNotes
        | ItemAction::OpenTimer
        | ItemAction::OpenStopwatch
        | ItemAction::OpenSystemMonitor
        | ItemAction::ManageQuicklinks => "Open",
        ItemAction::CreateQuickNote(_) => "Save",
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
        .text_color(rgb(p.keycap_text))
        .child(label)
}

/// Renders a single-line [`TextInput`] with a cursor-tracking horizontal viewport window
/// (`…` indicators when clipped), WCAG AA placeholder contrast, selection highlight, and caret.
pub fn render_windowed_text_input(
    input: &TextInput,
    placeholder: &'static str,
    is_focused: bool,
    cursor_visible: bool,
    max_visible_chars: usize,
    compact_text: bool,
    p: ThemePalette,
) -> Div {
    let base = div()
        .flex()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .items_center()
        .text_color(rgb(p.text_primary));
    let mut row = if compact_text {
        base.text_xs()
    } else {
        base.text_sm()
    };

    if input.is_empty() {
        if is_focused {
            row = row.child(caret(cursor_visible, p.accent));
        }
        return row.child(div().text_color(rgb(0x8e8e99)).child(placeholder));
    }

    let chars: Vec<char> = input.text().chars().collect();
    let total = chars.len();
    let max_chars = max_visible_chars.max(12);

    let (win_start, win_end) = if total <= max_chars {
        (0, total)
    } else {
        let cursor = input.cursor().min(total);
        let right_pad = (max_chars / 5).max(3);
        let mut end = (cursor + right_pad).min(total);
        let start = end.saturating_sub(max_chars);
        if end - start < max_chars {
            end = (start + max_chars).min(total);
        }
        (start, end)
    };

    if win_start > 0 {
        row = row.child(div().text_color(rgb(0xa1a1aa)).child("…"));
    }

    let slice_str = |from: usize, to: usize| -> String {
        if from >= to {
            String::new()
        } else {
            chars[from..to].iter().collect()
        }
    };

    if let Some((sel_start, sel_end)) = input.selection_range() {
        let s = sel_start.clamp(win_start, win_end);
        let e = sel_end.clamp(win_start, win_end);
        let before = slice_str(win_start, s);
        let selected = slice_str(s, e);
        let after = slice_str(e, win_end);

        if !before.is_empty() {
            row = row.child(before);
        }
        if !selected.is_empty() {
            row = row.child(
                div()
                    .rounded_sm()
                    .bg(rgb(p.accent))
                    .text_color(rgb(0x09090b))
                    .child(selected),
            );
        }
        if !after.is_empty() {
            row = row.child(after);
        }
    } else {
        let c = input.cursor().clamp(win_start, win_end);
        let before = slice_str(win_start, c);
        let after = slice_str(c, win_end);

        if !before.is_empty() {
            row = row.child(before);
        }
        if is_focused {
            row = row.child(caret(cursor_visible, p.accent));
        }
        if !after.is_empty() {
            row = row.child(after);
        }
    }

    if win_end < total {
        row = row.child(div().text_color(rgb(0xa1a1aa)).child("…"));
    }

    row
}

