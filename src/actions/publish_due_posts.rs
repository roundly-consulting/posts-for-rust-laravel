use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::models::Post;

/// Publishes every scheduled post whose time has come (the PHP `PublishDuePostsAction`), keeping
/// its scheduled time as the publish date.
///
/// Each post is claimed first: its row is locked and re-checked (still scheduled, still due) in a
/// transaction that also holds the publish, so two overlapping runs (or a run racing a
/// moderator) publish each post at most once and never publish one that was archived, drafted or
/// rescheduled after this run listed it. A claimed post is published through the API, so a fake
/// records each one.
#[derive(Debug, Clone, Copy, Default)]
pub struct PublishDuePosts;

fn due() -> laravel::db::Condition {
    Post::status.eq(PostStatus::Scheduled) & Post::published_at.le(Some(super::now()))
}

impl PublishDuePosts {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Publishes the due posts; how many were published.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self) -> Result<u64, PostsError> {
        let listed = Post::query()
            .filter(due() & Post::kept())
            .order_by(Post::id.asc())
            .pluck(Post::id)
            .await?;
        let mut published = 0;
        for id in listed {
            let claimed = super::transaction(async move || {
                let Some(post) = Post::query()
                    .filter(Post::id.eq(id) & due() & Post::kept())
                    .lock_for_update()
                    .first()
                    .await?
                else {
                    return Ok(false);
                };
                let at = post.published_at;
                post.publish(at).await?;
                Ok(true)
            })
            .await?;
            published += u64::from(claimed);
        }
        Ok(published)
    }
}
