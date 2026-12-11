//! The notice registry behind the notice area (FR-034; data-model.md `Notice`).
//!
//! The set of notice kinds is closed. At most one notice per kind is live; raising a kind
//! again replaces its content. The registry reports when the screen reader must announce a
//! notice: when it first appears and when its content changes, never otherwise.

use std::time::SystemTime;

/// How serious a notice is; the notice area orders by this first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Shown first.
    Error,
    /// Shown after errors.
    Warning,
    /// Shown last.
    Info,
}

/// The 10 notice kinds of FR-034 (data-model.md `Notice.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoticeKind {
    /// OpenSSH missing or too old (FR-015a).
    OpenSshMissing,
    /// Host key changed, listing all affected hosts (FR-016b).
    HostKeyChanged,
    /// Reinstall required (FR-028d).
    ReinstallRequired,
    /// Metrics interval slowed down (FR-023a).
    MetricsSlowed,
    /// File reset because it was corrupt (FR-035).
    FileReset,
    /// Files need review after a failed tag rename (FR-013b).
    FilesNeedReview,
    /// Could not save a Rooty file (FR-035).
    CouldNotSave,
    /// Update rolled back (FR-028a).
    UpdateRolledBack,
    /// Update ready (FR-028).
    UpdateReady,
    /// Unknown alias or rejected link at launch (FR-033a).
    RejectedLink,
}

impl NoticeKind {
    /// Every kind.
    pub const ALL: [Self; 10] = [
        Self::OpenSshMissing,
        Self::HostKeyChanged,
        Self::ReinstallRequired,
        Self::MetricsSlowed,
        Self::FileReset,
        Self::FilesNeedReview,
        Self::CouldNotSave,
        Self::UpdateRolledBack,
        Self::UpdateReady,
        Self::RejectedLink,
    ];

    /// Fixed severity (data-model.md `Notice.severity`).
    #[must_use]
    pub const fn severity(self) -> Severity {
        match self {
            Self::OpenSshMissing | Self::HostKeyChanged | Self::ReinstallRequired => {
                Severity::Error
            }
            Self::MetricsSlowed
            | Self::FileReset
            | Self::FilesNeedReview
            | Self::CouldNotSave
            | Self::UpdateRolledBack => Severity::Warning,
            Self::UpdateReady | Self::RejectedLink => Severity::Info,
        }
    }

    /// Whether the user can dismiss it (data-model.md `Notice.dismissible`). The errors stay
    /// until their cause is resolved.
    #[must_use]
    pub const fn dismissible(self) -> bool {
        !matches!(self.severity(), Severity::Error)
    }
}

/// What a notice says: a Fluent message id and its arguments (data-model.md
/// `Notice.content`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeContent {
    /// Fluent message id.
    pub message: &'static str,
    /// Named arguments, in order.
    pub args: Vec<(&'static str, String)>,
}

impl NoticeContent {
    /// Content with no arguments.
    #[must_use]
    pub fn new(message: &'static str) -> Self {
        Self {
            message,
            args: Vec::new(),
        }
    }

    /// Adds an argument.
    #[must_use]
    pub fn arg(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.args.push((name, value.into()));
        self
    }
}

/// A live notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Kind (fixes severity and dismissibility).
    pub kind: NoticeKind,
    /// What it says.
    pub content: NoticeContent,
    /// Incremented on each content change; each revision is announced once.
    pub revision: u32,
    /// When it last appeared or changed.
    pub created_at: SystemTime,
    /// Dismissed by the user (in memory only; reset at every start).
    pub dismissed: bool,
    order: u64,
}

/// What [`NoticeRegistry::raise`] changed. Anything but `Unchanged` must be announced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// A new notice appeared (or a dismissed one reappeared with new content).
    Appeared,
    /// A visible notice's content changed.
    Changed,
    /// Same content as before; nothing to announce.
    Unchanged,
}

/// All live notices.
#[derive(Debug, Default)]
pub struct NoticeRegistry {
    notices: Vec<Notice>,
    counter: u64,
}

impl NoticeRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reports that the cause of `kind` exists with this content.
    ///
    /// The same content again changes nothing, and a dismissed notice stays dismissed. New
    /// content counts as the cause occurring again: the notice shows (again) and is
    /// announced.
    pub fn raise(&mut self, kind: NoticeKind, content: NoticeContent, now: SystemTime) -> Raised {
        self.counter += 1;
        let order = self.counter;
        if let Some(n) = self.notices.iter_mut().find(|n| n.kind == kind) {
            if n.content == content {
                return Raised::Unchanged;
            }
            let was_dismissed = n.dismissed;
            n.content = content;
            n.revision += 1;
            n.created_at = now;
            n.order = order;
            n.dismissed = false;
            return if was_dismissed {
                Raised::Appeared
            } else {
                Raised::Changed
            };
        }
        self.notices.push(Notice {
            kind,
            content,
            revision: 1,
            created_at: now,
            dismissed: false,
            order,
        });
        Raised::Appeared
    }

    /// The cause is gone: removes the notice. Returns whether there was one.
    pub fn clear(&mut self, kind: NoticeKind) -> bool {
        let before = self.notices.len();
        self.notices.retain(|n| n.kind != kind);
        self.notices.len() != before
    }

    /// Hides a dismissible notice until its content changes or Rooty quits. Returns false
    /// for kinds that cannot be dismissed or are not live.
    pub fn dismiss(&mut self, kind: NoticeKind) -> bool {
        match self.notices.iter_mut().find(|n| n.kind == kind) {
            Some(n) if kind.dismissible() && !n.dismissed => {
                n.dismissed = true;
                true
            }
            _ => false,
        }
    }

    /// The live notice of `kind`, dismissed or not.
    #[must_use]
    pub fn get(&self, kind: NoticeKind) -> Option<&Notice> {
        self.notices.iter().find(|n| n.kind == kind)
    }

    /// Notices to show: not dismissed, errors first, then warnings, then info; newest first
    /// within a severity.
    #[must_use]
    pub fn visible(&self) -> Vec<&Notice> {
        let mut out: Vec<&Notice> = self.notices.iter().filter(|n| !n.dismissed).collect();
        out.sort_by(|a, b| {
            a.kind
                .severity()
                .cmp(&b.kind.severity())
                .then(b.created_at.cmp(&a.created_at))
                .then(b.order.cmp(&a.order))
        });
        out
    }

    /// Whether the notice area is empty (it then leaves the focus cycle, FR-010a).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.notices.iter().all(|n| n.dismissed)
    }
}
