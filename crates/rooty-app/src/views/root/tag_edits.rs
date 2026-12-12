//! Tag changes from the overview (FR-013, FR-013a, FR-013b, FR-013c, FR-034): the tag editor
//! for one host, and renaming or deleting a tag on every host. Files are written in the
//! background; afterwards the config is read again, and anything not saved is explained.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gpui_component::WindowExt as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use rooty_fsutil::{BackupStore, ContentHash, FsError};
use rooty_inventory::tag::all_tags;
use rooty_sshconfig::tag_ops::{self, TagOp, TagOpError};
use rooty_sshconfig::tags::validate_tag;
use rooty_sshconfig::write::{TagWriteError, set_host_tags};

use super::RootView;
use crate::config_watch;
use crate::notices::{NoticeContent, NoticeKind};
use crate::overview::display_path;
use crate::tag_editor::TagEditor;
use crate::views::dialogs::{Choice, choices};
use crate::views::tag_editor;

/// Starts the dialog's action; `true` closes the dialog.
type Submit = dyn Fn(&mut Window, &mut gpui::App) -> bool;

/// Where one host's tags are written.
struct TagTarget {
    path: PathBuf,
    header: usize,
    expected: ContentHash,
}

impl RootView {
    fn backups(&self) -> BackupStore {
        BackupStore::new(&config_watch::ssh_dir(&self.home))
    }

    fn tag_target(&self, id: &str, cx: &Context<Self>) -> Option<TagTarget> {
        let loaded = self.overview.read(cx).model().loaded()?;
        let host = loaded.inventory.get(id)?;
        let source = loaded
            .set
            .sources
            .iter()
            .find(|s| s.path == host.source.path)?;
        Some(TagTarget {
            path: host.source.path.clone(),
            header: host.source.lines.start().checked_sub(1)?,
            expected: source.content_hash,
        })
    }

    /// Opens the tag editor for host `id` (`hosts::EditTags`, host menus).
    pub(super) fn edit_tags(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inv) = self.overview.read(cx).model().inventory() else {
            return;
        };
        let Some(host) = inv.get(id) else {
            return;
        };
        let model = TagEditor::new(host, all_tags(&inv.hosts));
        let me = cx.weak_entity();
        let id = id.to_owned();
        tag_editor::open(
            window,
            cx,
            model,
            &self.state.i18n,
            Rc::new(move |tags, window, cx| {
                let _ = me.update(cx, |this, cx| this.save_tags(&id, tags, window, cx));
            }),
        );
    }

    fn save_tags(
        &mut self,
        id: &str,
        tags: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.tag_target(id, cx) else {
            return;
        };
        let backups = self.backups();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    set_host_tags(
                        &target.path,
                        target.header,
                        &tags,
                        &target.expected,
                        &backups,
                        SystemTime::now(),
                    )
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(o) => tracing::info!(file = %o.target.display(), "tags saved"),
                    Err(e) => {
                        tracing::warn!(error = %e, "tags not saved");
                        this.tags_not_saved(&e, window, cx);
                    }
                }
                this.reload(cx);
            });
        })
        .detach();
    }

    fn reason(&self, e: &FsError) -> String {
        let i18n = &self.state.i18n;
        match e {
            FsError::Conflict(_) => i18n.tr("tag-reason-changed", &[]),
            FsError::ReadOnly(_) => i18n.tr("tag-reason-read-only", &[]),
            other => other.to_string(),
        }
    }

    fn tags_not_saved(&self, e: &TagWriteError, window: &mut Window, cx: &mut Context<Self>) {
        let i18n = &self.state.i18n;
        let reason = match e {
            TagWriteError::Fs(fs) => self.reason(fs),
            TagWriteError::Edit(_) => i18n.tr("tag-reason-not-editable", &[]),
        };
        self.message(
            "tag-not-saved-title",
            vec![i18n.tr_text("tag-not-saved", &[("reason", reason)])],
            None,
            window,
            cx,
        );
    }

    fn message(
        &self,
        title: &str,
        body: Vec<String>,
        mono: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let i18n = &self.state.i18n;
        choices(
            window,
            cx,
            SharedString::from(i18n.tr(title, &[])),
            body.into_iter().map(SharedString::from).collect(),
            mono.map(SharedString::from),
            vec![Choice::close(SharedString::from(i18n.tr("dialog-ok", &[])))],
        );
    }

    /// Asks for a new name for tag `name`, then renames it everywhere.
    pub(super) fn rename_tag(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let i18n = Rc::clone(&self.state.i18n);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name.to_owned()));
        let error: Entity<Option<SharedString>> = cx.new(|_| None);
        let me = cx.weak_entity();
        let from = name.to_owned();
        // Starts the rename and returns true to close, or shows why not.
        let submit: Rc<Submit> = {
            let (input, error, i18n) = (input.clone(), error.clone(), Rc::clone(&i18n));
            Rc::new(move |window, cx| {
                let text = input.read(cx).value().to_string();
                match validate_tag(&text) {
                    Ok(to) => {
                        if to != from {
                            let op = TagOp::Rename {
                                from: from.clone(),
                                to,
                            };
                            let _ = me.update(cx, |this, cx| this.run_tag_op(op, window, cx));
                        }
                        true
                    }
                    Err(e) => {
                        let text = SharedString::from(i18n.tr(e.message_id(), &[]));
                        error.update(cx, |v, cx| {
                            *v = Some(text);
                            cx.notify();
                        });
                        false
                    }
                }
            })
        };
        let title =
            SharedString::from(i18n.tr_text("tag-rename-title", &[("tag", name.to_owned())]));
        let hint = SharedString::from(i18n.tr("tag-rename-hint", &[]));
        let ok = SharedString::from(i18n.tr("tag-rename-ok", &[]));
        let cancel = SharedString::from(i18n.tr("dialog-cancel", &[]));
        input.update(cx, |s, cx| s.focus(window, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            let mut body = div()
                .flex()
                .flex_col()
                .gap_2()
                .child(hint.clone())
                .child(Input::new(&input));
            if let Some(e) = error.read(cx).clone() {
                body = body.child(
                    div()
                        .id("tag-rename-error")
                        .role(gpui::Role::Alert)
                        .text_sm()
                        .child(e),
                );
            }
            let (on_ok, on_button) = (Rc::clone(&submit), Rc::clone(&submit));
            dialog
                .title(title.clone())
                .child(body)
                .button_props(
                    gpui_component::dialog::DialogButtonProps::default()
                        .on_ok(move |_, window, cx| on_ok(window, cx)),
                )
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("tag-rename-cancel")
                                .label(cancel.clone())
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("tag-rename-ok")
                                .primary()
                                .label(ok.clone())
                                .on_click(move |_, window, cx| {
                                    if on_button(window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
    }

    /// Asks before removing tag `name` from every host.
    pub(super) fn delete_tag(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let key = name.to_lowercase();
        let count = self.overview.read(cx).model().inventory().map_or(0, |i| {
            i.hosts
                .iter()
                .filter(|h| h.tags.iter().any(|t| t.key == key))
                .count()
        });
        let i18n = &self.state.i18n;
        let me = cx.weak_entity();
        let op = TagOp::Delete {
            name: name.to_owned(),
        };
        choices(
            window,
            cx,
            SharedString::from(i18n.tr_text("tag-delete-title", &[("tag", name.to_owned())])),
            vec![SharedString::from(i18n.tr_text(
                "tag-delete-body",
                &[("tag", name.to_owned()), ("count", count.to_string())],
            ))],
            None,
            vec![
                Choice::close(SharedString::from(i18n.tr("dialog-cancel", &[]))),
                Choice::new(
                    SharedString::from(i18n.tr("tag-delete-ok", &[])),
                    true,
                    move |window, cx| {
                        let op = op.clone();
                        let _ = me.update(cx, |this, cx| this.run_tag_op(op, window, cx));
                    },
                ),
            ],
        );
    }

    /// Renames or deletes a tag in every file (FR-013b).
    fn run_tag_op(&mut self, op: TagOp, window: &mut Window, cx: &mut Context<Self>) {
        let Some(loaded) = self.overview.read(cx).model().loaded() else {
            return;
        };
        let plan = match tag_ops::plan(&loaded.set.sources, &op) {
            Ok(p) if p.is_empty() => return,
            Ok(p) => p,
            Err(e) => {
                let text = self.state.i18n.tr(e.message_id(), &[]);
                self.message("tag-not-saved-title", vec![text], None, window, cx);
                return;
            }
        };
        let backups = self.backups();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { tag_ops::apply(&plan, &backups, SystemTime::now()) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(written) => {
                        tracing::info!(files = written.len(), "tag renamed or deleted");
                        let (from, to) = match &op {
                            TagOp::Rename { from, to } => (from.as_str(), Some(to.as_str())),
                            TagOp::Delete { name } => (name.as_str(), None),
                        };
                        this.overview
                            .update(cx, |o, cx| o.tag_renamed(from, to, cx));
                        this.metrics_tag_renamed(from, to, cx);
                    }
                    Err(e) => this.tag_op_failed(e, window, cx),
                }
                this.reload(cx);
            });
        })
        .detach();
    }

    fn tag_op_failed(&mut self, e: TagOpError, window: &mut Window, cx: &mut Context<Self>) {
        let i18n = Rc::clone(&self.state.i18n);
        let show = |p: &std::path::Path| display_path(p, &self.home);
        match e {
            TagOpError::Blocked(files) => {
                tracing::warn!(files = files.len(), "tag change blocked");
                let list = files
                    .iter()
                    .map(|(p, e)| format!("{} — {}", show(p), self.reason(e)))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.message(
                    "tag-op-blocked-title",
                    vec![i18n.tr("tag-op-blocked", &[])],
                    Some(list),
                    window,
                    cx,
                );
            }
            TagOpError::Failed {
                path,
                error,
                restored,
                needs_review,
            } => {
                tracing::error!(file = %path.display(), error = %error, "tag change failed");
                let mut body = vec![i18n.tr_text(
                    "tag-op-failed",
                    &[("file", show(&path)), ("reason", self.reason(&error))],
                )];
                if !restored.is_empty() {
                    body.push(
                        i18n.tr_text("tag-op-restored", &[("count", restored.len().to_string())]),
                    );
                }
                let mono = (!needs_review.is_empty()).then(|| {
                    needs_review
                        .iter()
                        .map(|r| format!("{} → {}", show(&r.path), show(&r.backup)))
                        .collect::<Vec<_>>()
                        .join("\n")
                });
                if let Some(list) = &mono {
                    body.push(i18n.tr("tag-op-review", &[]));
                    let content = NoticeContent::new("notice-files-need-review")
                        .arg("count", needs_review.len().to_string())
                        .arg("files", list.clone());
                    self.raise(NoticeKind::FilesNeedReview, content, cx);
                }
                self.message("tag-op-failed-title", body, mono, window, cx);
            }
        }
    }
}
