use laravel::time::Timestamp;

use crate::actions::transition_post::TransitionPost;
use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::events::PostScheduled;
use crate::models::Post;

/// Schedules a post (the PHP `SchedulePostAction`) and dispatches [`PostScheduled`];
/// `posts:publish-scheduled` (or `publish_due()`) publishes it once that time has passed.
/// Scheduling always moves the date, so it always fires.
#[derive(Debug, Clone, Copy, Default)]
pub struct SchedulePost;

impl SchedulePost {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Schedules `post` for `at`; the post as stored.
    ///
    /// # Errors
    ///
    /// [`PostsError::InvalidTransition`] for an archived post, or a database error.
    pub async fn execute(&self, post: &Post, at: Timestamp) -> Result<Post, PostsError> {
        let moved = TransitionPost
            .execute(post, PostStatus::Scheduled, Some(at), false)
            .await?;
        // Scheduling always moves the date, so it fires unless the row is gone.
        if moved.moved {
            PostScheduled { post_id: moved.post.id }.dispatch().await?;
        }
        Ok(moved.post)
    }
}
