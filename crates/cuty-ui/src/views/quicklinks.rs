use cuty_core::{
    Quicklink, QuicklinkKind, default_name_for_target, format_aliases, input::TextInput,
    next_quicklink_id, normalize_target, parse_aliases,
};
use cuty_platform::{
    copy_to_clipboard, launch_target, pick_folder_blocking, read_from_clipboard, save_config,
    show_window, sync_backdrop,
};
use gpui::*;

use crate::components::{caret, keycap};
use crate::theme::*;
use crate::{CutyLauncher, PendingQueryLink, ViewMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FormReturnTarget {
    #[default]
    Launcher,
    QuicklinkManager,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum QuicklinkField {
    Kind,
    #[default]
    Target,
    Name,
    Aliases,
    Save,
}

impl QuicklinkField {
    fn next(self) -> Self {
        match self {
            Self::Kind => Self::Target,
            Self::Target => Self::Name,
            Self::Name => Self::Aliases,
            Self::Aliases => Self::Save,
            Self::Save => Self::Kind,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::Kind => Self::Save,
            Self::Target => Self::Kind,
            Self::Name => Self::Target,
            Self::Aliases => Self::Name,
            Self::Save => Self::Aliases,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct QuicklinkFormState {
    pub editing_id: Option<String>,
    pub return_to: FormReturnTarget,
    pub kind: QuicklinkKind,
    pub target: TextInput,
    pub name: TextInput,
    pub name_manually_edited: bool,
    pub aliases: TextInput,
    pub focused: QuicklinkField,
    pub picking_folder: bool,
}

impl QuicklinkFormState {
    pub fn new_create(return_to: FormReturnTarget) -> Self {
        Self {
            editing_id: None,
            return_to,
            kind: QuicklinkKind::Folder,
            target: TextInput::default(),
            name: TextInput::default(),
            name_manually_edited: false,
            aliases: TextInput::default(),
            focused: QuicklinkField::Kind,
            picking_folder: false,
        }
    }

    pub fn new_edit(ql: &Quicklink, return_to: FormReturnTarget) -> Self {
        let mut target = TextInput::default();
        target.set_text(ql.target.clone());
        let mut name = TextInput::default();
        name.set_text(ql.name.clone());
        let mut aliases = TextInput::default();
        aliases.set_text(format_aliases(&ql.aliases));
        let default_name = default_name_for_target(ql.kind, &ql.target);
        let name_manually_edited = !ql.name.is_empty() && ql.name != default_name;

        Self {
            editing_id: Some(ql.id.clone()),
            return_to,
            kind: ql.kind,
            target,
            name,
            name_manually_edited,
            aliases,
            focused: QuicklinkField::Target,
            picking_folder: false,
        }
    }

    fn sync_default_name(&mut self) {
        if !self.name_manually_edited {
            let suggested = default_name_for_target(self.kind, self.target.text());
            self.name.set_text(suggested);
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct QuicklinkManagerState {
    pub filter: TextInput,
    pub selected_index: usize,
    pub scroll_offset: usize,
    pub confirm_delete_id: Option<String>,
    pub status_message: Option<String>,
}

impl CutyLauncher {
    pub(crate) fn open_create_quicklink(&mut self, return_to: FormReturnTarget, cx: &mut Context<Self>) {
        self.quicklink_form = QuicklinkFormState::new_create(return_to);
        self.view_mode = ViewMode::QuicklinkForm;
        self.action_menu_open = false;
        self.action_menu_index = 0;
        self.action_menu_confirm_delete = false;
        self.error_message = None;
        self.cursor_visible = true;
        self.start_blink_task(cx);
        cx.notify();
    }

    pub(crate) fn open_edit_quicklink(
        &mut self,
        id: &str,
        return_to: FormReturnTarget,
        cx: &mut Context<Self>,
    ) {
        let Some(ql) = self.config.quicklinks.iter().find(|q| q.id == id).cloned() else {
            return;
        };
        self.quicklink_form = QuicklinkFormState::new_edit(&ql, return_to);
        self.view_mode = ViewMode::QuicklinkForm;
        self.action_menu_open = false;
        self.action_menu_index = 0;
        self.action_menu_confirm_delete = false;
        self.error_message = None;
        self.cursor_visible = true;
        self.start_blink_task(cx);
        cx.notify();
    }

    pub(crate) fn open_quicklink_manager(&mut self, cx: &mut Context<Self>) {
        self.quicklink_manager = QuicklinkManagerState::default();
        self.view_mode = ViewMode::QuicklinkManager;
        self.action_menu_open = false;
        self.action_menu_index = 0;
        self.action_menu_confirm_delete = false;
        self.error_message = None;
        self.cursor_visible = true;
        self.start_blink_task(cx);
        cx.notify();
    }

    pub(crate) fn delete_quicklink_by_id(&mut self, id: &str, cx: &mut Context<Self>) {
        let before = self.config.quicklinks.len();
        self.config.quicklinks.retain(|q| q.id != id);
        if self.config.quicklinks.len() != before {
            save_config(&self.config);
            self.sync_quicklinks_into_items(cx);
            self.recompute_matches();
        }
    }

    fn exit_quicklink_form(&mut self, cx: &mut Context<Self>) {
        self.error_message = None;
        match self.quicklink_form.return_to {
            FormReturnTarget::Launcher => {
                self.view_mode = ViewMode::Launcher;
                self.input.clear();
                self.recompute_matches();
            }
            FormReturnTarget::QuicklinkManager => {
                self.view_mode = ViewMode::QuicklinkManager;
                self.quicklink_manager.confirm_delete_id = None;
                self.clamp_manager_selection();
            }
        }
        self.cursor_visible = true;
        self.start_blink_task(cx);
        cx.notify();
    }

    fn save_quicklink_form(&mut self, cx: &mut Context<Self>) {
        let kind = self.quicklink_form.kind;
        let normalized_target = match normalize_target(kind, self.quicklink_form.target.text()) {
            Ok(t) => t,
            Err(err) => {
                self.error_message = Some(err);
                self.quicklink_form.focused = QuicklinkField::Target;
                cx.notify();
                return;
            }
        };

        let raw_name = self.quicklink_form.name.text().trim();
        let name = if raw_name.is_empty() {
            default_name_for_target(kind, &normalized_target)
        } else {
            raw_name.to_owned()
        };
        if name.is_empty() {
            self.error_message = Some("Name cannot be empty".to_owned());
            self.quicklink_form.focused = QuicklinkField::Name;
            cx.notify();
            return;
        }

        let aliases = parse_aliases(self.quicklink_form.aliases.text());

        let saved_name = name.clone();
        if let Some(edit_id) = self.quicklink_form.editing_id.clone() {
            if let Some(existing) = self.config.quicklinks.iter_mut().find(|q| q.id == edit_id) {
                existing.kind = kind;
                existing.name = name;
                existing.target = normalized_target;
                existing.aliases = aliases;
            }
        } else {
            let id = next_quicklink_id(&self.config.quicklinks);
            self.config.quicklinks.push(Quicklink {
                id,
                kind,
                name,
                target: normalized_target,
                aliases,
            });
        }

        save_config(&self.config);
        self.sync_quicklinks_into_items(cx);
        self.recompute_matches();
        self.quicklink_manager.status_message = Some(format!("Saved \"{saved_name}\""));
        self.exit_quicklink_form(cx);
    }

    fn browse_folder_for_form(&mut self, cx: &mut Context<Self>) {
        if self.quicklink_form.picking_folder || self.quicklink_form.kind != QuicklinkKind::Folder {
            return;
        }
        self.quicklink_form.picking_folder = true;
        self.error_message = None;
        cx.notify();

        let window_handle = self.window_handle;
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_folder_blocking() })
                .await;

            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |launcher, cx| {
                    launcher.quicklink_form.picking_folder = false;
                    if let Some(path) = picked {
                        launcher.quicklink_form.target.set_text(path);
                        launcher.quicklink_form.sync_default_name();
                        launcher.quicklink_form.focused = QuicklinkField::Name;
                    }
                    if let Some(hwnd) = launcher.hwnd {
                        show_window(hwnd);
                        sync_backdrop(hwnd, launcher.config.backdrop.alpha());
                    }
                    window.activate_window();
                    window.focus(&launcher.focus_handle);
                    launcher.cursor_visible = true;
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub(crate) fn handle_quicklink_form_key_down(
        &mut self,
        key: &str,
        mods: Modifiers,
        key_char: &Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.quicklink_form.picking_folder {
            return;
        }

        // Global form shortcuts
        if mods.control && !mods.alt && !mods.platform {
            match key.to_ascii_lowercase().as_str() {
                "enter" | "return" | "s" => {
                    self.save_quicklink_form(cx);
                    return;
                }
                "o" | "b" if self.quicklink_form.kind == QuicklinkKind::Folder => {
                    self.browse_folder_for_form(cx);
                    return;
                }
                _ => {}
            }
        }

        match key {
            "escape" => {
                self.exit_quicklink_form(cx);
                return;
            }
            "tab" if !mods.control && !mods.alt && !mods.platform => {
                self.quicklink_form.focused = if mods.shift {
                    self.quicklink_form.focused.prev()
                } else {
                    self.quicklink_form.focused.next()
                };
                cx.notify();
                return;
            }
            "up" if !mods.control && !mods.alt && !mods.platform => {
                self.quicklink_form.focused = self.quicklink_form.focused.prev();
                cx.notify();
                return;
            }
            "down" if !mods.control && !mods.alt && !mods.platform => {
                self.quicklink_form.focused = self.quicklink_form.focused.next();
                cx.notify();
                return;
            }
            _ => {}
        }

        match self.quicklink_form.focused {
            QuicklinkField::Kind => match key {
                "left" | "right" | "space" => {
                    self.quicklink_form.kind = match self.quicklink_form.kind {
                        QuicklinkKind::Folder => QuicklinkKind::Link,
                        QuicklinkKind::Link => QuicklinkKind::Folder,
                    };
                    self.quicklink_form.sync_default_name();
                    cx.notify();
                }
                "enter" | "return" => {
                    self.quicklink_form.focused = QuicklinkField::Target;
                    cx.notify();
                }
                _ => {}
            },
            QuicklinkField::Save => match key {
                "enter" | "return" | "space" => {
                    self.save_quicklink_form(cx);
                }
                _ => {}
            },
            QuicklinkField::Target | QuicklinkField::Name | QuicklinkField::Aliases => {
                if matches!(key, "enter" | "return") {
                    match self.quicklink_form.focused {
                        QuicklinkField::Target => {
                            self.quicklink_form.focused = QuicklinkField::Name;
                            cx.notify();
                        }
                        QuicklinkField::Name => {
                            self.quicklink_form.focused = QuicklinkField::Aliases;
                            cx.notify();
                        }
                        QuicklinkField::Aliases => {
                            self.save_quicklink_form(cx);
                        }
                        _ => {}
                    }
                    return;
                }

                let field = self.quicklink_form.focused;
                let input = match field {
                    QuicklinkField::Target => &mut self.quicklink_form.target,
                    QuicklinkField::Name => &mut self.quicklink_form.name,
                    QuicklinkField::Aliases => &mut self.quicklink_form.aliases,
                    _ => unreachable!(),
                };

                let edited = apply_text_input_key(input, key, mods, key_char);
                if edited {
                    match field {
                        QuicklinkField::Target => {
                            self.quicklink_form.sync_default_name();
                        }
                        QuicklinkField::Name => {
                            self.quicklink_form.name_manually_edited =
                                !self.quicklink_form.name.text().trim().is_empty();
                        }
                        _ => {}
                    }
                }
                cx.notify();
            }
        }
    }

    pub(crate) fn render_quicklink_form_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let form = &self.quicklink_form;
        let body_h = list_height(self.config.size);
        let is_editing = form.editing_id.is_some();
        let title_text = if is_editing {
            "Edit Quicklink"
        } else {
            "Create Quicklink"
        };

        let kind_focused = form.focused == QuicklinkField::Kind;
        let kind_buttons = QuicklinkKind::ALL.into_iter().enumerate().map(|(idx, kind)| {
            let active = form.kind == kind;
            let is_focus_active = active && kind_focused;
            let icon = match kind {
                QuicklinkKind::Folder => "▤",
                QuicklinkKind::Link => "↗",
            };
            div()
                .id(("ql-kind-btn", idx))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.quicklink_form.focused = QuicklinkField::Kind;
                    this.quicklink_form.kind = kind;
                    this.quicklink_form.sync_default_name();
                    cx.notify();
                }))
                .flex()
                .flex_1()
                .h(px(26.0))
                .items_center()
                .justify_center()
                .gap_1p5()
                .px_3()
                .rounded_lg()
                .bg(if is_focus_active {
                    rgb(p.accent)
                } else if active {
                    rgb(p.active_row_bg)
                } else {
                    rgb(p.hover)
                })
                .hover(move |s| {
                    if is_focus_active {
                        s
                    } else {
                        s.bg(rgb(p.elevated))
                    }
                })
                .border_1()
                .border_color(if is_focus_active {
                    rgb(p.accent)
                } else if active {
                    rgb(p.active_row_border)
                } else {
                    rgb(p.subtle_border)
                })
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if is_focus_active {
                    rgb(0x09090b)
                } else if active {
                    rgb(0xf4f4f5)
                } else {
                    rgb(0xa1a1aa)
                })
                .child(icon)
                .child(kind.label())
        });

        let target_label = match form.kind {
            QuicklinkKind::Folder => "FOLDER PATH *",
            QuicklinkKind::Link => "URL *",
        };
        let target_placeholder = match form.kind {
            QuicklinkKind::Folder => r"C:\Users\...\projects (or Ctrl+O to browse)",
            QuicklinkKind::Link => "https://youtube.com/results?search_query={query}",
        };
        let name_placeholder = match form.kind {
            QuicklinkKind::Folder => "Defaults to folder name",
            QuicklinkKind::Link => "Defaults to domain name",
        };

        let target_status_hint: Option<(&'static str, u32)> = match form.kind {
            QuicklinkKind::Folder => {
                let raw = form.target.text().trim().trim_matches('"').trim_matches('\'');
                if raw.is_empty() {
                    None
                } else if std::path::Path::new(raw).is_dir() {
                    Some(("Folder exists", 0x34d399))
                } else {
                    Some(("Not found on disk", 0xfbbf24))
                }
            }
            QuicklinkKind::Link => {
                if form.target.text().contains("{query}") {
                    Some(("Dynamic {query}", p.accent))
                } else {
                    None
                }
            }
        };

        let target_max_chars = match self.config.size {
            cuty_core::SizePreset::Compact => {
                if form.kind == QuicklinkKind::Folder {
                    44
                } else {
                    62
                }
            }
            cuty_core::SizePreset::Standard => {
                if form.kind == QuicklinkKind::Folder {
                    52
                } else {
                    70
                }
            }
            cuty_core::SizePreset::Large => {
                if form.kind == QuicklinkKind::Folder {
                    62
                } else {
                    80
                }
            }
        };
        let field_max_chars = match self.config.size {
            cuty_core::SizePreset::Compact => 62,
            cuty_core::SizePreset::Standard => 70,
            cuty_core::SizePreset::Large => 80,
        };

        let target_box = render_text_field(
            "ql-target-input",
            &form.target,
            target_placeholder,
            form.focused == QuicklinkField::Target,
            self.cursor_visible,
            target_max_chars,
            p,
            cx.listener(|this, _, _, cx| {
                this.quicklink_form.focused = QuicklinkField::Target;
                this.cursor_visible = true;
                cx.notify();
            }),
        );

        let browse_btn = if form.kind == QuicklinkKind::Folder {
            Some(
                div()
                    .id("ql-browse-btn")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.browse_folder_for_form(cx);
                    }))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1p5()
                    .px_2p5()
                    .h(px(30.0))
                    .rounded_lg()
                    .bg(rgb(p.elevated))
                    .hover(move |s| s.bg(rgb(p.active_row_bg)))
                    .border_1()
                    .border_color(rgb(p.subtle_border))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(0xe4e4e7))
                    .child(if form.picking_folder {
                        "Opening..."
                    } else {
                        "Browse..."
                    })
                    .child(keycap("Ctrl+O", p)),
            )
        } else {
            None
        };

        let name_box = render_text_field(
            "ql-name-input",
            &form.name,
            name_placeholder,
            form.focused == QuicklinkField::Name,
            self.cursor_visible,
            field_max_chars,
            p,
            cx.listener(|this, _, _, cx| {
                this.quicklink_form.focused = QuicklinkField::Name;
                this.cursor_visible = true;
                cx.notify();
            }),
        );

        let aliases_box = render_text_field(
            "ql-aliases-input",
            &form.aliases,
            "Optional, comma-separated · e.g. proj, code, dev",
            form.focused == QuicklinkField::Aliases,
            self.cursor_visible,
            field_max_chars,
            p,
            cx.listener(|this, _, _, cx| {
                this.quicklink_form.focused = QuicklinkField::Aliases;
                this.cursor_visible = true;
                cx.notify();
            }),
        );

        let save_focused = form.focused == QuicklinkField::Save;
        let save_label = if is_editing {
            "Save Changes"
        } else {
            "Create Quicklink"
        };

        let field_label = |text: &'static str, active: bool| {
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active { rgb(p.accent) } else { rgb(0xa1a1aa) })
                .child(text)
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(glass(p.surface, self.config.capsule_alpha()))
            .border_1()
            .border_color(rgba(0xffffff30))
            .rounded(px(INNER_RADIUS))
            .p(px(OUTER_PADDING))
            .gap(px(SECTION_GAP))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(HEADER_HEIGHT))
                    .items_center()
                    .justify_between()
                    .px_3()
                    .rounded(px(10.0))
                    .bg(rgb(p.elevated))
                    .border_1()
                    .border_color(rgb(p.subtle_border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("ql-form-back-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.exit_quicklink_form(cx);
                                    }))
                                    .px_2()
                                    .py_0p5()
                                    .rounded_md()
                                    .bg(rgb(p.hover))
                                    .hover(move |s| s.bg(rgb(p.active_row_bg)))
                                    .text_xs()
                                    .text_color(rgb(p.accent))
                                    .child("← Back"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xf4f4f5))
                                    .child(title_text),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0xa1a1aa))
                            .child("Tab / ↑↓ to move fields"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(body_h))
                    .flex_shrink_0()
                    .justify_between()
                    .px_1()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(field_label("TYPE", kind_focused))
                                    .child(div().flex().gap_2().children(kind_buttons)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(field_label(
                                                target_label,
                                                form.focused == QuicklinkField::Target,
                                            ))
                                            .children(target_status_hint.map(|(msg, color)| {
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(color))
                                                    .child(msg)
                                            })),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(target_box)
                                            .children(browse_btn),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(field_label("NAME", form.focused == QuicklinkField::Name))
                                    .child(name_box),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(field_label(
                                        "ALIASES (OPTIONAL)",
                                        form.focused == QuicklinkField::Aliases,
                                    ))
                                    .child(aliases_box),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                div()
                                    .id("ql-cancel-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.exit_quicklink_form(cx);
                                    }))
                                    .flex()
                                    .items_center()
                                    .h(px(28.0))
                                    .px_3()
                                    .rounded_lg()
                                    .bg(rgb(p.hover))
                                    .hover(move |s| s.bg(rgb(p.elevated)))
                                    .border_1()
                                    .border_color(rgb(p.subtle_border))
                                    .text_xs()
                                    .text_color(rgb(0xd4d4d8))
                                    .child("Cancel"),
                            )
                            .child(
                                div()
                                    .id("ql-save-btn")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_quicklink_form(cx);
                                    }))
                                    .flex()
                                    .items_center()
                                    .h(px(28.0))
                                    .px_3p5()
                                    .rounded_lg()
                                    .bg(if save_focused {
                                        rgb(p.accent)
                                    } else {
                                        rgb(p.active_row_bg)
                                    })
                                    .hover(move |s| s.bg(rgb(p.accent)).text_color(rgb(0x09090b)))
                                    .border_2()
                                    .border_color(if save_focused {
                                        rgb(p.accent)
                                    } else {
                                        rgb(p.active_row_border)
                                    })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if save_focused {
                                        rgb(0x09090b)
                                    } else {
                                        rgb(0xf4f4f5)
                                    })
                                    .child(save_label),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(FOOTER_HEIGHT))
                    .items_center()
                    .justify_between()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(p.elevated))
                    .text_xs()
                    .text_color(if self.error_message.is_some() {
                        rgb(0xf87171)
                    } else {
                        rgb(0xa1a1aa)
                    })
                    .child(self.error_message.clone().unwrap_or_else(|| {
                        "Aliases match in search without cluttering the list".to_owned()
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(keycap("Ctrl+↵", p))
                            .child("Save")
                            .child(keycap("Esc", p))
                            .child("Cancel"),
                    ),
            )
    }

    fn filtered_quicklinks(&self) -> Vec<&Quicklink> {
        let query = self.quicklink_manager.filter.text().trim().to_ascii_lowercase();
        if query.is_empty() {
            return self.config.quicklinks.iter().collect();
        }
        self.config
            .quicklinks
            .iter()
            .filter(|q| {
                q.name.to_ascii_lowercase().contains(&query)
                    || q.target.to_ascii_lowercase().contains(&query)
                    || q.aliases
                        .iter()
                        .any(|a| a.to_ascii_lowercase().contains(&query))
            })
            .collect()
    }

    fn clamp_manager_selection(&mut self) {
        let count = self.filtered_quicklinks().len();
        if count == 0 {
            self.quicklink_manager.selected_index = 0;
            self.quicklink_manager.scroll_offset = 0;
        } else {
            if self.quicklink_manager.selected_index >= count {
                self.quicklink_manager.selected_index = count - 1;
            }
            let visible = self.visible_rows();
            if self.quicklink_manager.selected_index < self.quicklink_manager.scroll_offset {
                self.quicklink_manager.scroll_offset = self.quicklink_manager.selected_index;
            } else if self.quicklink_manager.selected_index
                >= self.quicklink_manager.scroll_offset + visible
            {
                self.quicklink_manager.scroll_offset =
                    self.quicklink_manager.selected_index + 1 - visible;
            }
        }
    }

    fn launch_quicklink_from_manager(&mut self, ql: &Quicklink, cx: &mut Context<Self>) {
        if ql.has_query_placeholder() {
            self.view_mode = ViewMode::Launcher;
            self.pending_query_link = Some(PendingQueryLink {
                id: ql.id.clone(),
                name: ql.name.clone(),
                template: ql.target.clone(),
            });
            self.input.clear();
            self.error_message = None;
            self.cursor_visible = true;
            self.start_blink_task(cx);
            cx.notify();
            return;
        }
        match launch_target(&ql.target) {
            Ok(()) => {
                self.usage.record_launch(&ql.id);
                cuty_platform::save_usage_stats(&self.usage);
                self.hide(cx);
            }
            Err(err) => {
                self.error_message = Some(err);
                cx.notify();
            }
        }
    }

    pub(crate) fn handle_quicklink_manager_key_down(
        &mut self,
        key: &str,
        mods: Modifiers,
        key_char: &Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.quicklink_manager.status_message = None;

        if mods.control && !mods.alt && !mods.platform {
            match key.to_ascii_lowercase().as_str() {
                "n" => {
                    self.open_create_quicklink(FormReturnTarget::QuicklinkManager, cx);
                    return;
                }
                "e" => {
                    let selected_id = self
                        .filtered_quicklinks()
                        .get(self.quicklink_manager.selected_index)
                        .map(|q| q.id.clone());
                    if let Some(id) = selected_id {
                        self.open_edit_quicklink(&id, FormReturnTarget::QuicklinkManager, cx);
                    }
                    return;
                }
                "d" => {
                    self.trigger_manager_delete(cx);
                    return;
                }
                _ => {}
            }
        }

        match key {
            "escape" => {
                if self.quicklink_manager.confirm_delete_id.is_some() {
                    self.quicklink_manager.confirm_delete_id = None;
                    cx.notify();
                    return;
                }
                if !self.quicklink_manager.filter.is_empty() {
                    self.quicklink_manager.filter.clear();
                    self.quicklink_manager.selected_index = 0;
                    self.quicklink_manager.scroll_offset = 0;
                    cx.notify();
                    return;
                }
                self.view_mode = ViewMode::Launcher;
                self.input.clear();
                self.recompute_matches();
                self.start_blink_task(cx);
                cx.notify();
                return;
            }
            "tab" if !mods.control && !mods.alt && !mods.platform => {
                let selected_id = self
                    .filtered_quicklinks()
                    .get(self.quicklink_manager.selected_index)
                    .map(|q| q.id.clone());
                if let Some(id) = selected_id {
                    self.open_edit_quicklink(&id, FormReturnTarget::QuicklinkManager, cx);
                }
                return;
            }
            "up" => {
                self.quicklink_manager.confirm_delete_id = None;
                self.quicklink_manager.selected_index =
                    self.quicklink_manager.selected_index.saturating_sub(1);
                self.clamp_manager_selection();
                cx.notify();
                return;
            }
            "down" => {
                self.quicklink_manager.confirm_delete_id = None;
                let total = self.filtered_quicklinks().len();
                if total > 0 && self.quicklink_manager.selected_index + 1 < total {
                    self.quicklink_manager.selected_index += 1;
                    self.clamp_manager_selection();
                }
                cx.notify();
                return;
            }
            "delete" if self.quicklink_manager.filter.is_empty() => {
                self.trigger_manager_delete(cx);
                return;
            }
            "enter" | "return" => {
                let selected = self
                    .filtered_quicklinks()
                    .get(self.quicklink_manager.selected_index)
                    .cloned()
                    .cloned();
                if let Some(ql) = selected {
                    if self.quicklink_manager.confirm_delete_id.as_deref() == Some(ql.id.as_str())
                    {
                        let deleted_name = ql.name.clone();
                        self.quicklink_manager.confirm_delete_id = None;
                        self.delete_quicklink_by_id(&ql.id, cx);
                        self.quicklink_manager.status_message =
                            Some(format!("Deleted \"{deleted_name}\""));
                        self.clamp_manager_selection();
                        cx.notify();
                    } else {
                        self.launch_quicklink_from_manager(&ql, cx);
                    }
                } else {
                    self.open_create_quicklink(FormReturnTarget::QuicklinkManager, cx);
                }
                return;
            }
            _ => {}
        }

        if apply_text_input_key(&mut self.quicklink_manager.filter, key, mods, key_char) {
            self.quicklink_manager.confirm_delete_id = None;
            self.quicklink_manager.selected_index = 0;
            self.quicklink_manager.scroll_offset = 0;
        }
        cx.notify();
    }

    fn trigger_manager_delete(&mut self, cx: &mut Context<Self>) {
        let selected = self
            .filtered_quicklinks()
            .get(self.quicklink_manager.selected_index)
            .map(|q| (q.id.clone(), q.name.clone()));
        let Some((id, name)) = selected else {
            return;
        };

        if self.quicklink_manager.confirm_delete_id.as_deref() == Some(id.as_str()) {
            self.quicklink_manager.confirm_delete_id = None;
            self.delete_quicklink_by_id(&id, cx);
            self.quicklink_manager.status_message = Some(format!("Deleted \"{name}\""));
            self.clamp_manager_selection();
        } else {
            self.quicklink_manager.confirm_delete_id = Some(id);
        }
        cx.notify();
    }

    pub(crate) fn render_quicklink_manager_view(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette();
        let body_h = list_height(self.config.size);
        let visible_rows = self.visible_rows();
        let filtered = self.filtered_quicklinks();
        let selected_index = if filtered.is_empty() {
            0
        } else {
            self.quicklink_manager.selected_index.min(filtered.len() - 1)
        };
        let scroll_offset = self
            .quicklink_manager
            .scroll_offset
            .min(filtered.len().saturating_sub(visible_rows));

        let filter_max_chars = match self.config.size {
            cuty_core::SizePreset::Compact => 42,
            cuty_core::SizePreset::Standard => 50,
            cuty_core::SizePreset::Large => 60,
        };
        let filter_display = render_inline_input(
            &self.quicklink_manager.filter,
            "Filter quicklinks by name, path, URL, or alias...",
            true,
            self.cursor_visible,
            filter_max_chars,
            p,
        );

        let list_content = if filtered.is_empty() {
            div()
                .flex()
                .flex_col()
                .h(px(body_h))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xa1a1aa))
                        .child(if self.config.quicklinks.is_empty() {
                            "No quicklinks yet — press Enter or Ctrl+N to create one"
                        } else {
                            "No quicklinks match your filter — press Esc to clear"
                        }),
                )
        } else {
            let rows: Vec<_> = filtered
                .iter()
                .enumerate()
                .skip(scroll_offset)
                .take(visible_rows)
                .map(|(idx, ql)| {
                    let is_selected = idx == selected_index;
                    let is_confirming = self.quicklink_manager.confirm_delete_id.as_deref()
                        == Some(ql.id.as_str());
                    let ql_id_edit = ql.id.clone();
                    let ql_id_del = ql.id.clone();
                    let ql_name_del = ql.name.clone();
                    let ql_open = (*ql).clone();
                    let icon_el: AnyElement = if let Some(path) = self.icons.get(&ql.id) {
                        img(path.clone())
                            .size(px(20.0))
                            .rounded_sm()
                            .flex_shrink_0()
                            .into_any_element()
                    } else {
                        let fallback = match ql.kind {
                            QuicklinkKind::Folder => "▤",
                            QuicklinkKind::Link => "↗",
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
                            .child(fallback)
                            .into_any_element()
                    };
                    let alias_preview = if ql.aliases.is_empty() {
                        ql.target.clone()
                    } else {
                        format!("{}  ·  {}", ql.target, ql.aliases.join(", "))
                    };

                    div()
                        .id(("ql-mgr-row", idx))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.quicklink_manager.selected_index = idx;
                            this.launch_quicklink_from_manager(&ql_open, cx);
                        }))
                        .flex()
                        .flex_shrink_0()
                        .h(px(ROW_HEIGHT))
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2p5()
                        .rounded_lg()
                        .border_1()
                        .border_color(if is_confirming {
                            rgb(0xf87171)
                        } else if is_selected {
                            rgba(0xffffff30)
                        } else {
                            rgba(0x00000000)
                        })
                        .bg(if is_confirming {
                            rgba(0xef444438)
                        } else if is_selected {
                            glass(p.active_row_bg, 0xB8)
                        } else {
                            rgba(0x00000000)
                        })
                        .hover(move |s| {
                            if is_selected || is_confirming {
                                s
                            } else {
                                s.bg(rgba(0xffffff12))
                            }
                        })
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .items_center()
                                .gap_2p5()
                                .child(icon_el)
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(0xf4f4f5))
                                        .child(ql.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_xs()
                                        .text_color(if is_selected {
                                            rgb(0xd4d4d8)
                                        } else {
                                            rgb(0xa1a1aa)
                                        })
                                        .child(alias_preview),
                                ),
                        )
                        .child(if is_confirming {
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .id(("ql-confirm-del", idx))
                                        .cursor_pointer()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.quicklink_manager.confirm_delete_id = None;
                                            this.delete_quicklink_by_id(&ql_id_del, cx);
                                            this.quicklink_manager.status_message =
                                                Some(format!("Deleted \"{ql_name_del}\""));
                                            this.clamp_manager_selection();
                                            cx.notify();
                                        }))
                                        .px_2()
                                        .py_0p5()
                                        .rounded_md()
                                        .bg(rgb(0xdc2626))
                                        .hover(|s| s.bg(rgb(0xef4444)))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xffffff))
                                        .child("Confirm Delete ↵"),
                                )
                        } else if is_selected {
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .id(("ql-row-edit", idx))
                                        .cursor_pointer()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_edit_quicklink(
                                                &ql_id_edit,
                                                FormReturnTarget::QuicklinkManager,
                                                cx,
                                            );
                                        }))
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgb(p.elevated))
                                        .hover(move |s| s.bg(rgb(p.active_row_bg)))
                                        .text_xs()
                                        .text_color(rgb(0xe4e4e7))
                                        .child("Edit"),
                                )
                                .child(
                                    div()
                                        .id(("ql-row-del", idx))
                                        .cursor_pointer()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.quicklink_manager.selected_index = idx;
                                            this.quicklink_manager.confirm_delete_id =
                                                Some(ql_id_del.clone());
                                            cx.notify();
                                        }))
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgb(p.elevated))
                                        .hover(move |s| s.bg(rgba(0xef444440)))
                                        .text_xs()
                                        .text_color(rgb(0xfca5a5))
                                        .child("Delete"),
                                )
                        } else {
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .text_xs()
                                .text_color(rgb(0xa1a1aa))
                                .child(ql.kind.label())
                        })
                })
                .collect();

            div()
                .flex()
                .flex_col()
                .h(px(body_h))
                .flex_shrink_0()
                .overflow_hidden()
                .gap(px(ROW_GAP))
                .children(rows)
        };

        let footer_status = if let Some(err) = &self.error_message {
            (err.clone(), 0xf87171)
        } else if let Some(status) = &self.quicklink_manager.status_message {
            (status.clone(), 0x34d399)
        } else {
            (format!("{} quicklinks", filtered.len()), 0xa1a1aa)
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(glass(p.surface, self.config.capsule_alpha()))
            .border_1()
            .border_color(rgba(0xffffff30))
            .rounded(px(INNER_RADIUS))
            .p(px(OUTER_PADDING))
            .gap(px(SECTION_GAP))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(HEADER_HEIGHT))
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .rounded(px(10.0))
                    .bg(rgb(p.elevated))
                    .border_1()
                    .border_color(rgb(p.subtle_border))
                    .child(
                        div()
                            .id("ql-mgr-back-btn")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.view_mode = ViewMode::Launcher;
                                this.input.clear();
                                this.recompute_matches();
                                cx.notify();
                            }))
                            .flex_shrink_0()
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .bg(rgb(p.hover))
                            .hover(move |s| s.bg(rgb(p.active_row_bg)))
                            .text_xs()
                            .text_color(rgb(p.accent))
                            .child("← Back"),
                    )
                    .child(filter_display)
                    .child(
                        div()
                            .id("ql-mgr-new-btn")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_create_quicklink(
                                    FormReturnTarget::QuicklinkManager,
                                    cx,
                                );
                            }))
                            .flex_shrink_0()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(p.accent))
                            .hover(|s| s.opacity(0.9))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x09090b))
                            .child("+ New"),
                    ),
            )
            .child(list_content)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(FOOTER_HEIGHT))
                    .items_center()
                    .justify_between()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(p.elevated))
                    .text_xs()
                    .text_color(rgb(footer_status.1))
                    .child(footer_status.0)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_color(rgb(0xa1a1aa))
                            .child(keycap("Ctrl+N", p))
                            .child("New")
                            .child(keycap("Tab", p))
                            .child("Edit")
                            .child(keycap("Ctrl+D", p))
                            .child("Delete")
                            .child(keycap("Esc", p))
                            .child("Back"),
                    ),
            )
    }
}

/// Applies standard single-line keyboard editing shortcuts to a [`TextInput`].
/// Returns `true` if the text content changed.
pub(crate) fn apply_text_input_key(
    input: &mut TextInput,
    key: &str,
    mods: Modifiers,
    key_char: &Option<String>,
) -> bool {
    if mods.control && !mods.alt && !mods.platform {
        match key.to_ascii_lowercase().as_str() {
            "a" => {
                input.select_all();
                return false;
            }
            "c" => {
                if let Some(selected) = input.selected_text() {
                    let _ = copy_to_clipboard(selected);
                }
                return false;
            }
            "x" => {
                if let Some(selected) = input.selected_text().map(str::to_owned) {
                    let _ = copy_to_clipboard(&selected);
                    return input.backspace();
                }
                return false;
            }
            "v" => {
                if let Some(pasted) = read_from_clipboard() {
                    let clean: String = pasted
                        .chars()
                        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
                        .filter(|c| !c.is_control())
                        .collect();
                    return input.insert_str(&clean);
                }
                return false;
            }
            "backspace" => return input.backspace_word(),
            _ => return false,
        }
    }

    match key {
        "backspace" => input.backspace(),
        "delete" => input.delete(),
        "left" => {
            input.move_left(mods.shift);
            false
        }
        "right" => {
            input.move_right(mods.shift);
            false
        }
        "home" => {
            input.move_home(mods.shift);
            false
        }
        "end" => {
            input.move_end(mods.shift);
            false
        }
        "space" if !mods.control && !mods.alt && !mods.platform => input.insert_str(" "),
        _ => {
            if !mods.control
                && !mods.alt
                && !mods.platform
                && let Some(ch) = key_char
                && !ch.chars().any(char::is_control)
            {
                input.insert_str(ch)
            } else {
                false
            }
        }
    }
}

fn render_text_field(
    id: &'static str,
    input: &TextInput,
    placeholder: &'static str,
    is_focused: bool,
    cursor_visible: bool,
    max_visible_chars: usize,
    p: ThemePalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .cursor_text()
        .on_click(on_click)
        .flex()
        .flex_1()
        .min_w_0()
        .h(px(30.0))
        .items_center()
        .px_2p5()
        .rounded_lg()
        .bg(if is_focused {
            rgb(p.active_row_bg)
        } else {
            rgb(p.hover)
        })
        .overflow_hidden()
        .child(render_inline_input(
            input,
            placeholder,
            is_focused,
            cursor_visible,
            max_visible_chars,
            p,
        ));

    if is_focused {
        base.border_2().border_color(rgb(p.accent))
    } else {
        base.border_1().border_color(rgb(p.subtle_border))
    }
}

fn render_inline_input(
    input: &TextInput,
    placeholder: &'static str,
    is_focused: bool,
    cursor_visible: bool,
    max_visible_chars: usize,
    p: ThemePalette,
) -> Div {
    let mut row = div()
        .flex()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .items_center()
        .text_sm()
        .text_color(rgb(0xf4f4f5));

    if input.is_empty() {
        if is_focused {
            row = row.child(caret(cursor_visible, p.accent));
        }
        return row.child(div().text_color(rgb(0x8e8e99)).child(placeholder));
    }

    let chars: Vec<char> = input.text().chars().collect();
    let total = chars.len();
    let max_chars = max_visible_chars.max(12);

    // Keep the active cursor inside the visible horizontal window so long Windows paths/URLs
    // never push the caret off-screen.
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
