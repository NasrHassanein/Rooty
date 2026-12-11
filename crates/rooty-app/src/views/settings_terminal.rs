//! The Terminal settings page (FR-010d, FR-017e, FR-017g); the rules are in
//! [`crate::settings_terminal`].

use std::rc::Rc;

use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::Input;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Disableable as _, Selectable as _};
use rooty_settings::profiles;
use rooty_settings::settings::DEFAULT_NAME;

use crate::settings_terminal as model;
use crate::views::settings::{Message, SettingsEvent, SettingsView, field, heading};

impl SettingsView {
    pub(in crate::views) fn terminal_page(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let i18n = Rc::clone(&self.i18n);
        let profile = self.current_profile();
        let mut page = div().flex().flex_col().gap_3();
        page = page
            .child(heading(i18n.tr("terminal-settings-profile", &[])))
            .child(self.profile_row(cx));
        page = page.child(field(
            i18n.tr("terminal-settings-font", &[]),
            div().w_64().child(Input::new(&self.font_family)),
        ));
        let size = profile.font_size;
        let sizes = model::font_sizes();
        let step = |id: &'static str, label: &'static str, to: u32, cx: &mut Context<Self>| {
            Button::new(id)
                .label(label)
                .disabled(!sizes.contains(&to))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_profile(|p| p.font_size = to, cx);
                }))
        };
        page = page.child(field(
            i18n.tr("terminal-settings-font-size", &[]),
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(step("font-smaller", "−", size.saturating_sub(1), cx))
                .child(
                    div()
                        .id("font-size")
                        .role(Role::Status)
                        .child(size.to_string()),
                )
                .child(step("font-larger", "+", size + 1, cx)),
        ));
        let mut cursors = div().flex().gap_1();
        for (style, label) in model::cursor_choices(&i18n) {
            cursors = cursors.child(
                Button::new(SharedString::from(format!("cursor-{}", style.as_str())))
                    .label(label)
                    .selected(profile.cursor == style)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_profile(|p| p.cursor = style, cx);
                    })),
            );
        }
        page = page.child(field(i18n.tr("terminal-settings-cursor", &[]), cursors));
        page = page.child(
            Checkbox::new("cursor-blink")
                .label(SharedString::from(
                    i18n.tr("terminal-settings-cursor-blink", &[]),
                ))
                .checked(profile.cursor_blink)
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    let on = *on;
                    this.edit_profile(|p| p.cursor_blink = on, cx);
                })),
        );
        page = page.child(field(
            i18n.tr("terminal-settings-theme", &[]),
            self.theme_row(cx),
        ));
        let typed = self
            .scrollback
            .read(cx)
            .value()
            .trim()
            .replace([',', '.', ' '], "");
        let estimate_for = typed
            .parse::<i64>()
            .map_or(self.terminal.scrollback_lines, profiles::clamp_scrollback);
        page = page.child(field(
            i18n.tr("terminal-settings-scrollback", &[]),
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w_32().child(Input::new(&self.scrollback)))
                .child(
                    div()
                        .id("scrollback-estimate")
                        .role(Role::Status)
                        .text_sm()
                        .child(model::scrollback_estimate(estimate_for, &i18n)),
                ),
        ));
        page = page.child(
            Checkbox::new("announce-output")
                .label(SharedString::from(
                    i18n.tr("terminal-settings-announce", &[]),
                ))
                .checked(self.terminal.announce_output)
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    model::set_announce_output(&mut this.terminal, *on);
                    this.changed(cx);
                })),
        );
        page.child(heading(i18n.tr("terminal-settings-hosts", &[])))
            .child(self.hosts_table(cx))
    }

    fn profile_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let names = model::profile_names(&self.terminal);
        let current = self.profile.clone();
        let me = cx.entity().downgrade();
        let picker = Button::new("profile-menu")
            .label(SharedString::from(current.clone()))
            .dropdown_menu(move |mut menu, _, _| {
                for name in &names {
                    let (me, name) = (me.clone(), name.clone());
                    menu = menu.item(
                        PopupMenuItem::new(SharedString::from(name.clone()))
                            .checked(name == current)
                            .on_click(move |_, window, cx| {
                                let _ = me.update(cx, |this, cx| {
                                    this.profile.clone_from(&name);
                                    this.sync_inputs(window, cx);
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            });
        let i18n = &self.i18n;
        let create = Button::new("profile-create")
            .label(SharedString::from(i18n.tr("terminal-settings-create", &[])))
            .on_click(cx.listener(|this, _, window, cx| {
                let name = this.new_profile.read(cx).value().trim().to_owned();
                let values = this.current_profile();
                let i18n = Rc::clone(&this.i18n);
                match model::create_profile(&mut this.terminal, &name, values, &i18n) {
                    Ok(()) => {
                        this.profile = name;
                        this.new_profile
                            .update(cx, |i, cx| i.set_value("", window, cx));
                        this.message = None;
                        this.sync_inputs(window, cx);
                        this.changed(cx);
                    }
                    Err(e) => this.message = Some(Message::Error(e)),
                }
                cx.notify();
            }));
        let delete = (self.profile != DEFAULT_NAME).then(|| {
            Button::new("profile-delete")
                .danger()
                .label(SharedString::from(
                    i18n.tr("terminal-settings-delete-profile", &[]),
                ))
                .on_click(cx.listener(|this, _, window, cx| {
                    let (name, i18n) = (this.profile.clone(), Rc::clone(&this.i18n));
                    match model::delete_profile(&mut this.terminal, &name, &i18n) {
                        Ok(note) => {
                            DEFAULT_NAME.clone_into(&mut this.profile);
                            this.message = (!note.is_empty()).then_some(Message::Info(note));
                            this.sync_inputs(window, cx);
                            this.changed(cx);
                        }
                        Err(e) => this.message = Some(Message::Error(e)),
                    }
                    cx.notify();
                }))
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(picker)
            .children(delete)
            .child(div().w_48().child(Input::new(&self.new_profile)))
            .child(create)
    }

    fn theme_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current = self.current_profile().theme;
        let themes: Vec<(String, String)> = self
            .themes
            .themes
            .iter()
            .map(|t| (t.id.clone(), t.name.clone()))
            .collect();
        let shown = themes
            .iter()
            .find(|(id, _)| *id == current)
            .map_or_else(|| current.clone(), |(_, n)| n.clone());
        let me = cx.entity().downgrade();
        let picker = Button::new("theme-menu")
            .label(SharedString::from(shown))
            .dropdown_menu(move |mut menu, _, _| {
                for (id, name) in &themes {
                    let (me, id) = (me.clone(), id.clone());
                    menu = menu.item(
                        PopupMenuItem::new(SharedString::from(name.clone()))
                            .checked(id == current)
                            .on_click(move |_, _, cx| {
                                let _ = me.update(cx, |this, cx| {
                                    this.edit_profile(|p| p.theme.clone_from(&id), cx);
                                });
                            }),
                    );
                }
                menu
            });
        let import = Button::new("theme-import")
            .label(SharedString::from(
                self.i18n.tr("terminal-settings-import", &[]),
            ))
            .on_click(cx.listener(|this, _, _, cx| this.pick_theme_file(cx)));
        div().flex().gap_2().child(picker).child(import)
    }

    fn pick_theme_file(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(SharedString::from(
                self.i18n.tr("terminal-settings-import", &[]),
            )),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let i18n = Rc::clone(&this.i18n);
                match model::import_theme(&this.themes_dir, &path, &this.themes, &i18n) {
                    Ok(added) => {
                        let count = added.len();
                        let first = added.first().map(|t| t.id.clone());
                        this.themes.themes.extend(added);
                        if let Some(id) = first {
                            this.edit_profile(|p| p.theme = id, cx);
                        }
                        this.message = Some(Message::Info(
                            i18n.tr("terminal-settings-import-done", &[("count", count.into())]),
                        ));
                        cx.emit(SettingsEvent::ThemesChanged);
                    }
                    Err(e) => this.message = Some(Message::Error(e)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn hosts_table(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let i18n = &self.i18n;
        let aliases = self.aliases.clone();
        let rows = model::host_choices(&self.terminal, &|h| aliases.contains(h));
        let mut table = div()
            .id("host-choices")
            .role(Role::Table)
            .flex()
            .flex_col()
            .gap_1();
        if rows.is_empty() {
            return table.child(
                div()
                    .text_sm()
                    .child(i18n.tr("terminal-settings-hosts-empty", &[])),
            );
        }
        let clip_choices = model::clipboard_choices(i18n);
        let paste_choices = model::paste_choices(i18n);
        for (n, row) in rows.into_iter().enumerate() {
            let me = cx.entity().downgrade();
            let (host, clip_items) = (row.host.clone(), clip_choices.clone());
            let clip = Button::new(("clip", n))
                .label(SharedString::from(format!(
                    "{}: {}",
                    i18n.tr("terminal-settings-clipboard", &[]),
                    choice_label(&clip_choices, row.clipboard)
                )))
                .dropdown_menu(move |mut menu, _, _| {
                    for (choice, text) in &clip_items {
                        let (me, host, choice) = (me.clone(), host.clone(), *choice);
                        menu = menu.item(
                            PopupMenuItem::new(SharedString::from(text.clone())).on_click(
                                move |_, _, cx| {
                                    let _ = me.update(cx, |this, cx| {
                                        profiles::set_clipboard(&mut this.terminal, &host, choice);
                                        this.changed(cx);
                                    });
                                },
                            ),
                        );
                    }
                    menu
                });
            let me = cx.entity().downgrade();
            let (host, paste_items) = (row.host.clone(), paste_choices.clone());
            let paste = Button::new(("paste", n))
                .label(SharedString::from(format!(
                    "{}: {}",
                    i18n.tr("terminal-settings-paste", &[]),
                    choice_label(&paste_choices, row.paste)
                )))
                .dropdown_menu(move |mut menu, _, _| {
                    for (choice, text) in &paste_items {
                        let (me, host, choice) = (me.clone(), host.clone(), *choice);
                        menu = menu.item(
                            PopupMenuItem::new(SharedString::from(text.clone())).on_click(
                                move |_, _, cx| {
                                    let _ = me.update(cx, |this, cx| {
                                        profiles::set_paste_warning(
                                            &mut this.terminal,
                                            &host,
                                            choice,
                                        );
                                        this.changed(cx);
                                    });
                                },
                            ),
                        );
                    }
                    menu
                });
            let mut name = div().w_48().flex().gap_1().child(row.host.clone());
            if row.orphaned {
                name = name.child(div().text_xs().child(i18n.tr("credentials-orphaned", &[])));
            }
            table = table.child(
                div()
                    .id(("host-choice", n))
                    .role(Role::Row)
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(name)
                    .child(clip)
                    .child(paste),
            );
        }
        table
    }
}

fn choice_label<T: PartialEq + Copy>(choices: &[(T, String)], value: T) -> String {
    choices
        .iter()
        .find(|(c, _)| *c == value)
        .map_or_else(String::new, |(_, l)| l.clone())
}
