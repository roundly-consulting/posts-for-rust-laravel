use laravel::time::Timestamp;

use crate::actions::transition_post::TransitionPost;
use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::events::PostPublished;
use crate::models::Post;

/// Publishes a post (the PHP `PublishPostAction`) and dispatches [`PostPublished`]. A post that
/// is already published is left as it is (its date kept, no event), so a repeated call, or a
/// second `publish_due()` run racing the first, never re-dates it.
#[derive(Debug, Clone, Copy, Default)]
pub struct PublishPost;

impl PublishPost {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Publishes `post` at `at` (now when `None`); the post as stored.
    ///
    /// # Errors
    ///
    /// [`PostsError::InvalidTransition`] for an archived post, or a database error.
    pub async fn execute(&self, post: &Post, at: Option<Timestamp>) -> Result<Post, PostsError> {
        let at = at.unwrap_or_else(super::now);
        let moved = TransitionPost
            .execute(post, PostStatus::Published, Some(at), false)
            .await?;
        if moved.moved {
            PostPublished { post_id: moved.post.id }.dispatch().await?;
        }
        Ok(moved.post)
    }
}
