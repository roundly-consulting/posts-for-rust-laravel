use laravel::model::update;
use laravel::time::Timestamp;

use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::models::Post;

/// Moves a post to a status and stores it (the PHP `TransitionPostAction`): an archived post may
/// only go back to draft (or stay archived); every other move is allowed. The lifecycle actions
/// compose it and fire their own event, so it is a building block and not on the API.
///
/// The decision is made against the STORED status, read under a row lock in the same transaction
/// as the write, so a stale copy can neither publish a post a moderator archived meanwhile nor
/// publish one twice. Moving a post to the status it already has is a no-op, except Scheduled,
/// where it moves the date. A stored post whose row is gone (hard-deleted) doesn't move.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TransitionPost;

/// Where a transition left the post.
#[derive(Debug, Clone)]
pub(crate) struct Transitioned {
    /// The post as stored.
    pub post: Post,
    /// Whether it moved; false when it already had the status (nothing written, no event).
    pub moved: bool,
}

impl TransitionPost {
    /// Moves `post` to `status`, writing `published_at` unless `keep_date`.
    ///
    /// # Errors
    ///
    /// [`PostsError::InvalidTransition`] out of an archived post, or a database error.
    pub(crate) async fn execute(
        self,
        post: &Post,
        status: PostStatus,
        published_at: Option<Timestamp>,
        keep_date: bool,
    ) -> Result<Transitioned, PostsError> {
        let mut post = post.clone();
        let published_at = published_at.map(super::second);
        super::transaction(async move || {
            if post.exists() {
                // Every row, trashed ones included (the PHP `newQueryWithoutScopes()`).
                let stored = Post::query()
                    .filter(Post::id.eq(post.id))
                    .lock_for_update()
                    .first()
                    .await?;
                let Some(stored) = stored else {
                    // Deleted meanwhile: nothing to move (the PHP `StoredPostState::lock` false).
                    return Ok(Transitioned { post, moved: false });
                };
                post.status = stored.status;
                post.published_at = stored.published_at;
            }
            if post.status == PostStatus::Archived && !matches!(status, PostStatus::Draft | PostStatus::Archived) {
                return Err(PostsError::InvalidTransition {
                    from: post.status,
                    to: status,
                });
            }
            if post.status == status && status != PostStatus::Scheduled {
                return Ok(Transitioned { post, moved: false });
            }
            let date = if keep_date { post.published_at } else { published_at };
            if !post.exists() {
                post.status = status;
                post.published_at = date;
                let post = super::persist(&post).await?;
                return Ok(Transitioned { post, moved: true });
            }
            // Sluggable's updating hook fills missing slugs on any save, so the write can race.
            // Boxed: the retry's future is large, and every lifecycle action awaits this one.
            let post = Box::pin(super::slugged::<Post, _, _, _>(|| {
                let mut post = post.clone();
                async move {
                    update!(post {
                        status: status,
                        published_at: date,
                    })
                    .await?;
                    Ok(post)
                }
            }))
            .await?;
            Ok(Transitioned { post, moved: true })
        })
        .await
    }
}
