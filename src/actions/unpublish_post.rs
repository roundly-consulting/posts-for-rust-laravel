use crate::actions::transition_post::TransitionPost;
use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::events::PostDrafted;
use crate::models::Post;

/// Moves a post back to draft from any status, clearing its publish date (the PHP
/// `UnpublishPostAction`), and dispatches [`PostDrafted`]. A draft is left as it is and fires
/// nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnpublishPost;

impl UnpublishPost {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Moves `post` back to draft; the post as stored.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, post: &Post) -> Result<Post, PostsError> {
        let moved = TransitionPost.execute(post, PostStatus::Draft, None, false).await?;
        if moved.moved {
            PostDrafted { post_id: moved.post.id }.dispatch().await?;
        }
        Ok(moved.post)
    }
}
