//! The Keyboard Shortcuts page's model (FR-010f): one row per action with its shortcut in
//! effect, whether it can be changed, and which other actions share the shortcut; plus the
//! texts for refusals, warnings and the import report.

use rooty_settings::keymap::{Keymap, KeymapError, Known, MUST_STAY_BOUND, Skipped, validate};

use crate::i18n::I18n;

/// One action's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Action id.
    pub id: &'static str,
    /// Fluent id of the action's name.
    pub title_id: String,
    /// The shortcut in effect, `None` when the action has none.
    pub shortcut: Option<String>,
    /// The action must always have a shortcut: it can be changed but not removed.
    pub locked: bool,
    /// The shortcut differs from Rooty's default.
    pub changed: bool,
    /// Other actions with the same shortcut.
    pub shared_with: Vec<&'static str>,
}

/// The rows for this platform, in the order of the action table.
#[must_use]
pub fn rows(keymap: &Keymap, known: &[Known], macos: bool) -> Vec<Row> {
    let defaults = Keymap::default().effective(known, macos);
    let duplicates = keymap.duplicates(known, macos);
    keymap
        .effective(known, macos)
        .into_iter()
        .zip(defaults)
        .zip(known)
        .map(|(((_, now), (_, default)), k)| Row {
            id: k.id,
            title_id: format!(
                "action-{}",
                k.id.replace("::", "-").replace('_', "-").to_lowercase()
            ),
            shortcut: now.as_ref().map(|s| s.text(macos)),
            locked: MUST_STAY_BOUND.contains(&k.id),
            changed: now != default,
            shared_with: duplicates
                .iter()
                .filter(|d| d.actions.iter().any(|a| a == k.id))
                .flat_map(|d| {
                    known
                        .iter()
                        .filter(|o| o.id != k.id && d.actions.iter().any(|a| a == o.id))
                })
                .map(|o| o.id)
                .collect(),
        })
        .collect()
}

/// What happened to a typed shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Applied; these other actions share the shortcut now (warn, FR-010f).
    Applied {
        /// Their ids.
        shared_with: Vec<String>,
    },
    /// Refused; nothing changed.
    Refused(KeymapError),
}

/// Sets `action`'s shortcut on this platform to the typed text (empty removes it).
pub fn apply(
    keymap: &mut Keymap,
    known: &[Known],
    macos: bool,
    action: &str,
    text: &str,
) -> Outcome {
    match keymap.set(known, macos, action, text) {
        Ok(shared_with) => Outcome::Applied { shared_with },
        Err(e) => Outcome::Refused(e),
    }
}

/// Whether `text` would be accepted, without changing anything (live feedback while typing).
#[must_use]
pub fn check(known: &[Known], macos: bool, action: &str, text: &str) -> Option<KeymapError> {
    validate(known, macos, action, text).err()
}

/// The name of an action for messages.
#[must_use]
pub fn action_name(id: &str, i18n: &I18n) -> String {
    i18n.tr(
        &format!(
            "action-{}",
            id.replace("::", "-").replace('_', "-").to_lowercase()
        ),
        &[],
    )
}

/// Explains a refusal.
#[must_use]
pub fn explain(error: &KeymapError, i18n: &I18n) -> String {
    let item = match error {
        KeymapError::MustStayBound(id) | KeymapError::UnknownAction(id) => action_name(id, i18n),
        other => other.item().to_owned(),
    };
    i18n.tr_text(error.message_id(), &[("item", item)])
}

/// The warning for a shortcut shared with other actions.
#[must_use]
pub fn duplicate_warning(shared_with: &[String], i18n: &I18n) -> Option<String> {
    if shared_with.is_empty() {
        return None;
    }
    let names: Vec<String> = shared_with.iter().map(|id| action_name(id, i18n)).collect();
    Some(i18n.tr_text("keymap-warning-duplicate", &[("actions", names.join(", "))]))
}

/// The lines of the import report: one per entry that was left out.
#[must_use]
pub fn import_report(skipped: &[Skipped], i18n: &I18n) -> Vec<String> {
    skipped
        .iter()
        .map(|s| {
            i18n.tr_text(
                "keymap-import-skipped",
                &[
                    ("action", s.action.clone()),
                    ("reason", explain(&s.reason, i18n)),
                ],
            )
        })
        .collect()
}
