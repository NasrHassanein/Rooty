//! The tag editor's view-model (FR-013, FR-013c): one host's tags with validation,
//! suggestions from tags used elsewhere, and the warning for blocks whose `Host` line also
//! has wildcard patterns. The dialog is in [`crate::views::tag_editor`].

use rooty_inventory::{Host, Tag};
use rooty_sshconfig::tags::{TagNameError, validate_tag};

/// Why a tag was not added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddError {
    /// Not a valid name.
    Name(TagNameError),
    /// The host already has it (in any case).
    Duplicate,
}

impl AddError {
    /// Fluent id of the message.
    #[must_use]
    pub fn message_id(self) -> &'static str {
        match self {
            Self::Name(e) => e.message_id(),
            Self::Duplicate => "tag-error-duplicate",
        }
    }
}

/// Editing one host's tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagEditor {
    /// The host.
    pub host_id: String,
    /// The concrete names the tags apply to.
    pub names: Vec<String>,
    /// Current tags, in order.
    pub tags: Vec<String>,
    original: Vec<String>,
    mixed_block: bool,
    known: Vec<Tag>,
}

impl TagEditor {
    /// Starts from `host`'s tags; `known` are all tags in the config (for suggestions).
    #[must_use]
    pub fn new(host: &Host, known: Vec<Tag>) -> Self {
        let tags: Vec<String> = host.tags.iter().map(|t| t.name.clone()).collect();
        Self {
            host_id: host.id.clone(),
            names: host.aliases.clone(),
            original: tags.clone(),
            tags,
            mixed_block: host.shares_block_with_patterns,
            known,
        }
    }

    /// Adds the tags in `input` (comma-separated). Nothing is added if any part is invalid
    /// or already present.
    ///
    /// # Errors
    /// The first problem found.
    pub fn add(&mut self, input: &str) -> Result<(), AddError> {
        let mut new: Vec<String> = Vec::new();
        let parts: Vec<&str> = if input.trim().is_empty() {
            vec![input]
        } else {
            input.split(',').filter(|p| !p.trim().is_empty()).collect()
        };
        for p in parts {
            let name = validate_tag(p).map_err(AddError::Name)?;
            let key = name.to_lowercase();
            if self
                .tags
                .iter()
                .chain(&new)
                .any(|t| t.to_lowercase() == key)
            {
                return Err(AddError::Duplicate);
            }
            // Use the spelling already in the config, so groups keep one label.
            let name = self
                .known
                .iter()
                .find(|t| t.key == key)
                .map_or(name, |t| t.name.clone());
            new.push(name);
        }
        self.tags.extend(new);
        Ok(())
    }

    /// Removes the tag at `index`.
    pub fn remove(&mut self, index: usize) {
        if index < self.tags.len() {
            self.tags.remove(index);
        }
    }

    /// Whether there is something to save.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.tags != self.original
    }

    /// The names to list in the warning shown before the first tag write to a block whose
    /// `Host` line also has wildcard or negated patterns (FR-013c); `None` otherwise.
    #[must_use]
    pub fn mixed_block_warning(&self) -> Option<String> {
        (self.mixed_block && self.original.is_empty()).then(|| self.names.join(", "))
    }

    /// Tags used on other hosts that this host does not have, starting with `prefix` (any
    /// case), in config order.
    #[must_use]
    pub fn suggestions(&self, prefix: &str) -> Vec<String> {
        let prefix = prefix.trim().to_lowercase();
        self.known
            .iter()
            .filter(|t| t.key.starts_with(&prefix))
            .filter(|t| !self.tags.iter().any(|x| x.to_lowercase() == t.key))
            .map(|t| t.name.clone())
            .collect()
    }
}
