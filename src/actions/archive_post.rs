use crate::actions::transition_post::TransitionPost;
use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::events::PostArchived;
use crate::models::Post;

/// Archives a post, keeping its publish date (the PHP `ArchivePostAction`), and dispatches
/// [`PostArchived`]. An archived post can only go back to draft; archiving it again is a no-op
/// that fires nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct ArchivePost;

impl ArchivePost {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Archives `post`; the post as stored.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, post: &Post) -> Result<Post, PostsError> {
        let moved = TransitionPost.execute(post, PostStatus::Archived, None, true).await?;
        if moved.moved {
            PostArchived { post_id: moved.post.id }.dispatch().await?;
        }
        Ok(moved.post)
    }
}
