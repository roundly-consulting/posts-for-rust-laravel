//! The package's closed sets, with the PHP twin's values.

use enums_for_rust_laravel::Helpers;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// Where a post is in its publishing lifecycle (the PHP `PostStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum PostStatus {
    /// Being written.
    #[default]
    Draft,
    /// Waiting for its publish date.
    Scheduled,
    /// Live once its publish date has passed.
    Published,
    /// Taken down; only a move back to draft revives it.
    Archived,
}

impl PostStatus {
    /// The stored value (`draft`, `scheduled`, `published`, `archived`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Scheduled => "scheduled",
            Self::Published => "published",
            Self::Archived => "archived",
        }
    }

    /// Whether the status is public: published (the PHP `isPublic()`).
    #[must_use]
    pub const fn is_public(self) -> bool {
        matches!(self, Self::Published)
    }
}

impl std::fmt::Display for PostStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
