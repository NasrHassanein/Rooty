//! The Keyboard Shortcuts page (FR-010f): every action with its shortcut, Change/Reset per
//! row, the preset choice, Reset all, and import/export. Rules and texts are in
//! [`crate::settings_keymap`]; this draws them.

use std::rc::Rc;

use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::{ActiveTheme as _, Selectable as _};
use rooty_settings::keymap::{Keymap, Preset};

use crate::settings_keymap::{Outcome, apply, duplicate_warning, explain, import_report, rows};
use crate::views::settings::{Message, SettingsEvent, SettingsView, heading};

const MACOS: bool = cfg!(target_os = "macos");

impl SettingsView {
    fn keymap_changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(SettingsEvent::Keymap(self.keymap.clone()));
        cx.notify();
    }

    fn start_editing(
        &mut self,
        id: &'static str,
        current: Option<&str>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.keymap_editing = Some(id);
        self.keymap_note = None;
        let text = current.unwrap_or_default().to_owned();
        self.keymap_input
            .update(cx, |i, cx| i.set_value(text, window, cx));
        cx.notify();
    }

    fn apply_typed(&mut self, id: &'static str, text: &str, cx: &mut Context<Self>) {
        let i18n = Rc::clone(&self.i18n);
        match apply(&mut self.keymap, &self.known, MACOS, id, text) {
            Outcome::Applied { shared_with } => {
                self.keymap_editing = None;
                self.keymap_note = duplicate_warning(&shared_with, &i18n);
                self.message = None;
                self.keymap_changed(cx);
            }
            Outcome::Refused(e) => {
                self.message = Some(Message::Error(explain(&e, &i18n)));
                cx.notify();
            }
        }
    }

    fn set_preset(&mut self, preset: Preset, cx: &mut Context<Self>) {
        self.keymap.preset = preset;
        self.keymap_note = None;
        self.keymap_changed(cx);
    }

    fn export_keymap(&mut self, cx: &mut Context<Self>) {
        let text = self.keymap.export(&self.known);
        let dir = dirs_home();
        let picked = cx.prompt_for_new_path(&dir, Some("rooty-keymap.toml"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            let result = std::fs::write(&path, text).map_err(|e| e.to_string());
            let _ = this.update(cx, |this, cx| {
                let i18n = Rc::clone(&this.i18n);
                this.message = Some(match result {
                    Ok(()) => Message::Info(
                        i18n.tr_text("keymap-exported", &[("path", path.display().to_string())]),
                    ),
                    Err(e) => {
                        Message::Error(i18n.tr_text("keymap-import-failed", &[("reason", e)]))
                    }
                });
                cx.notify();
            });
        })
        .detach();
    }

    #[allow(clippy::unused_self)] // a method, like its sibling export_keymap
    fn import_keymap(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string());
            let _ = this.update(cx, |this, cx| {
                let i18n = Rc::clone(&this.i18n);
                let imported = text.and_then(|t| Keymap::import(&this.known, &t));
                match imported {
                    Ok((keymap, skipped)) => {
                        this.keymap = keymap;
                        this.keymap_editing = None;
                        let mut lines = vec![if skipped.is_empty() {
                            i18n.tr("keymap-imported", &[])
                        } else {
                            i18n.tr_text(
                                "keymap-imported-skipped",
                                &[("count", skipped.len().to_string())],
                            )
                        }];
                        lines.extend(import_report(&skipped, &i18n));
                        this.message = Some(if skipped.is_empty() {
                            Message::Info(lines.remove(0))
                        } else {
                            Message::Error(lines.join("\n"))
                        });
                        this.keymap_changed(cx);
                    }
                    Err(e) => {
                        this.message = Some(Message::Error(
                            i18n.tr_text("keymap-import-failed", &[("reason", e)]),
                        ));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    #[allow(clippy::too_many_lines)] // one row builder; splitting it would hide the layout
    pub(in crate::views) fn keymap_page(
        &mut self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let i18n = Rc::clone(&self.i18n);
        let theme = cx.theme().clone();
        let mut page = div().flex().flex_col().gap_2();
        let mut presets = div()
            .id("keymap-presets")
            .role(Role::RadioGroup)
            .flex()
            .gap_1();
        for p in Preset::ALL {
            presets = presets.child(
                Button::new(("preset", p as usize))
                    .ghost()
                    .selected(self.keymap.preset == p)
                    .label(SharedString::from(i18n.tr(&p.title_id(), &[])))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_preset(p, cx))),
            );
        }
        page = page
            .child(heading(i18n.tr("keymap-preset", &[])))
            .child(presets)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("keymap-import")
                            .label(SharedString::from(i18n.tr("keymap-import", &[])))
                            .on_click(cx.listener(|this, _, _, cx| this.import_keymap(cx))),
                    )
                    .child(
                        Button::new("keymap-export")
                            .label(SharedString::from(i18n.tr("keymap-export", &[])))
                            .on_click(cx.listener(|this, _, _, cx| this.export_keymap(cx))),
                    )
                    .child(
                        Button::new("keymap-reset-all")
                            .label(SharedString::from(i18n.tr("keymap-reset-all", &[])))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.keymap.reset_all();
                                this.keymap_editing = None;
                                this.keymap_note = None;
                                this.keymap_changed(cx);
                            })),
                    ),
            );
        if let Some(note) = &self.keymap_note {
            page = page.child(
                div()
                    .id("keymap-note")
                    .role(Role::Status)
                    .text_sm()
                    .text_color(theme.warning)
                    .child(note.clone()),
            );
        }
        let mut table = div()
            .id("keymap-rows")
            .role(Role::Table)
            .flex()
            .flex_col()
            .gap_1();
        for (n, row) in rows(&self.keymap, &self.known, MACOS)
            .into_iter()
            .enumerate()
        {
            let id = row.id;
            let name = i18n.tr(&row.title_id, &[]);
            let shortcut = row
                .shortcut
                .clone()
                .unwrap_or_else(|| i18n.tr("keymap-none", &[]));
            let mut line = div()
                .id(("keymap-row", n))
                .role(Role::Row)
                .flex()
                .items_center()
                .gap_2()
                .text_sm()
                .child(div().w(px(260.)).child(name.clone()))
                .child(
                    div()
                        .w(px(180.))
                        .font_family("monospace")
                        .child(shortcut.clone()),
                );
            if row.changed {
                line = line.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(i18n.tr("keymap-changed", &[])),
                );
            }
            if self.keymap_editing == Some(id) {
                line = line
                    .child(div().w(px(200.)).child(Input::new(&self.keymap_input)))
                    .child(
                        Button::new(("keymap-ok", n))
                            .primary()
                            .label(SharedString::from(i18n.tr("dialog-ok", &[])))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let text = this.keymap_input.read(cx).value().to_string();
                                this.apply_typed(id, &text, cx);
                            })),
                    );
                if !row.locked {
                    line = line.child(
                        Button::new(("keymap-remove", n))
                            .label(SharedString::from(i18n.tr("keymap-remove", &[])))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.apply_typed(id, "", cx)),
                            ),
                    );
                }
            } else {
                let current = row.shortcut.clone();
                line = line.child(
                    Button::new(("keymap-change", n))
                        .accessibility_label(SharedString::from(format!(
                            "{} {name}",
                            i18n.tr("keymap-change", &[])
                        )))
                        .label(SharedString::from(i18n.tr("keymap-change", &[])))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_editing(id, current.as_deref(), window, cx);
                        })),
                );
                if row.changed {
                    line = line.child(
                        Button::new(("keymap-reset", n))
                            .accessibility_label(SharedString::from(format!(
                                "{} {name}",
                                i18n.tr("keymap-reset", &[])
                            )))
                            .label(SharedString::from(i18n.tr("keymap-reset", &[])))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.keymap.reset_action(id);
                                this.keymap_note = None;
                                this.keymap_changed(cx);
                            })),
                    );
                }
            }
            if row.locked && self.keymap_editing == Some(id) {
                line = line.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(i18n.tr("keymap-locked", &[])),
                );
            }
            if !row.shared_with.is_empty() {
                let others: Vec<String> = row.shared_with.iter().map(|s| (*s).to_owned()).collect();
                if let Some(w) = duplicate_warning(&others, &i18n) {
                    line = line.child(div().text_color(theme.warning).child(w));
                }
            }
            table = table.child(line);
        }
        page.child(table)
    }
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| std::path::PathBuf::from("."), std::path::PathBuf::from)
}
