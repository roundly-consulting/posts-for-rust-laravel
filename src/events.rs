//! The package's events, with the PHP twin's names and payload (`postId` → `post_id`). Each runs
//! its listeners where it is dispatched, as PHP's synchronous events do, after the write commits.

use laravel::event::Event;

use crate::keys::PostId;

/// A post went live (or was created published).
#[derive(Debug, Clone, PartialEq, Event)]
#[event(at_dispatch)]
pub struct PostPublished {
    /// The post's key.
    pub post_id: PostId,
}

/// A post was scheduled (or rescheduled, or created scheduled).
#[derive(Debug, Clone, PartialEq, Event)]
#[event(at_dispatch)]
pub struct PostScheduled {
    /// The post's key.
    pub post_id: PostId,
}

/// A post was archived.
#[derive(Debug, Clone, PartialEq, Event)]
#[event(at_dispatch)]
pub struct PostArchived {
    /// The post's key.
    pub post_id: PostId,
}

/// A post was moved back to draft.
#[derive(Debug, Clone, PartialEq, Event)]
#[event(at_dispatch)]
pub struct PostDrafted {
    /// The post's key.
    pub post_id: PostId,
}
