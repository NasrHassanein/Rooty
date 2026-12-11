//! Editing list-view column layouts (FR-008a; data-model.md `ColumnLayout.name`,
//! `ColumnLayout.columns`, `ColumnLayout.widths`). Loading and saving are in
//! [`crate::settings`]; this module keeps every edit within the same rules.

use crate::settings::{ColumnId, ColumnLayout, DEFAULT_NAME, ViewSettings, limits, valid_name};

/// Why a layout edit was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    /// The alias column cannot be hidden.
    AliasRequired,
    /// Names are 1 to 40 characters.
    BadName,
    /// Another layout has this name.
    NameTaken,
    /// `Default` cannot be deleted or renamed.
    DefaultIsFixed,
    /// No layout has this name.
    NotFound,
}

impl LayoutError {
    /// Fluent message id.
    #[must_use]
    pub fn message_id(self) -> &'static str {
        match self {
            Self::AliasRequired => "layout-alias-required",
            Self::BadName => "layout-bad-name",
            Self::NameTaken => "layout-name-taken",
            Self::DefaultIsFixed => "layout-default-fixed",
            Self::NotFound => "layout-not-found",
        }
    }
}

impl ColumnLayout {
    /// Whether `column` is shown.
    #[must_use]
    pub fn is_visible(&self, column: ColumnId) -> bool {
        self.columns.contains(&column)
    }

    /// Shows a column (added at the end) or hides it.
    ///
    /// # Errors
    /// [`LayoutError::AliasRequired`] when hiding `alias`.
    pub fn set_visible(&mut self, column: ColumnId, visible: bool) -> Result<(), LayoutError> {
        match (visible, self.is_visible(column)) {
            (true, false) => self.columns.push(column),
            (false, true) if column == ColumnId::Alias => return Err(LayoutError::AliasRequired),
            (false, true) => self.columns.retain(|c| *c != column),
            _ => {}
        }
        Ok(())
    }

    /// Moves a shown column to `index` (clamped to the end). Hidden columns are ignored.
    pub fn move_column(&mut self, column: ColumnId, index: usize) {
        if let Some(from) = self.columns.iter().position(|c| *c == column) {
            self.columns.remove(from);
            self.columns.insert(index.min(self.columns.len()), column);
        }
    }

    /// Sets a width in logical pixels, clamped to 40–800; `None` means automatic.
    pub fn set_width(&mut self, column: ColumnId, px: Option<u32>) {
        let (lo, hi) = (limits::COLUMN_WIDTH.start(), limits::COLUMN_WIDTH.end());
        match px {
            Some(px) => {
                let clamped = i64::from(px).clamp(*lo, *hi);
                self.widths
                    .insert(column, u32::try_from(clamped).unwrap_or(px));
            }
            None => {
                self.widths.remove(&column);
            }
        }
    }
}

impl ViewSettings {
    /// The active layout (always exists after loading; `Default` otherwise).
    #[must_use]
    pub fn active_layout(&self) -> ColumnLayout {
        self.column_layouts
            .get(&self.active_column_layout)
            .or_else(|| self.column_layouts.get(DEFAULT_NAME))
            .cloned()
            .unwrap_or_default()
    }

    /// Changes the active layout in place.
    pub fn edit_active_layout<T>(&mut self, edit: impl FnOnce(&mut ColumnLayout) -> T) -> T {
        if !self.column_layouts.contains_key(&self.active_column_layout) {
            self.active_column_layout = DEFAULT_NAME.into();
        }
        let layout = self
            .column_layouts
            .entry(self.active_column_layout.clone())
            .or_default();
        edit(layout)
    }

    /// Saves `layout` under `name` and makes it active. `replace` allows overwriting an
    /// existing layout of that name.
    ///
    /// # Errors
    /// [`LayoutError::BadName`] or [`LayoutError::NameTaken`].
    pub fn save_layout_as(
        &mut self,
        name: &str,
        layout: ColumnLayout,
        replace: bool,
    ) -> Result<(), LayoutError> {
        let name = name.trim();
        if !valid_name(name) {
            return Err(LayoutError::BadName);
        }
        if !replace && self.column_layouts.contains_key(name) {
            return Err(LayoutError::NameTaken);
        }
        self.column_layouts.insert(name.to_owned(), layout);
        name.clone_into(&mut self.active_column_layout);
        Ok(())
    }

    /// Makes `name` the active layout.
    ///
    /// # Errors
    /// [`LayoutError::NotFound`].
    pub fn switch_layout(&mut self, name: &str) -> Result<(), LayoutError> {
        if !self.column_layouts.contains_key(name) {
            return Err(LayoutError::NotFound);
        }
        name.clone_into(&mut self.active_column_layout);
        Ok(())
    }

    /// Renames a layout; the active name follows.
    ///
    /// # Errors
    /// [`LayoutError::DefaultIsFixed`], [`LayoutError::NotFound`], [`LayoutError::BadName`]
    /// or [`LayoutError::NameTaken`].
    pub fn rename_layout(&mut self, old: &str, new: &str) -> Result<(), LayoutError> {
        let new = new.trim();
        if old == DEFAULT_NAME {
            return Err(LayoutError::DefaultIsFixed);
        }
        if !valid_name(new) {
            return Err(LayoutError::BadName);
        }
        if new != old && self.column_layouts.contains_key(new) {
            return Err(LayoutError::NameTaken);
        }
        let layout = self
            .column_layouts
            .remove(old)
            .ok_or(LayoutError::NotFound)?;
        self.column_layouts.insert(new.to_owned(), layout);
        if self.active_column_layout == old {
            new.clone_into(&mut self.active_column_layout);
        }
        Ok(())
    }

    /// Deletes a layout; if it was active, `Default` becomes active.
    ///
    /// # Errors
    /// [`LayoutError::DefaultIsFixed`] or [`LayoutError::NotFound`].
    pub fn delete_layout(&mut self, name: &str) -> Result<(), LayoutError> {
        if name == DEFAULT_NAME {
            return Err(LayoutError::DefaultIsFixed);
        }
        self.column_layouts
            .remove(name)
            .ok_or(LayoutError::NotFound)?;
        if self.active_column_layout == name {
            self.active_column_layout = DEFAULT_NAME.into();
        }
        Ok(())
    }
}
