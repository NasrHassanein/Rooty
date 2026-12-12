//! Host inventory built from a parsed SSH config: host extraction, tags, grouping by tag or
//! domain, fuzzy search and sorting (FR-003, FR-008–FR-012).
#![deny(missing_docs)]

pub mod grouping;
pub mod host;
pub mod search;
pub mod sort;
pub mod tag;
pub mod view_state;

pub use host::{Host, HostSource, Inventory, Tag};
