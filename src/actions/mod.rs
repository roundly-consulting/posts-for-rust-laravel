//! The use cases, one struct each. The manager runs them; hosts may too.

mod archive_post;
mod create_post;
mod publish_due_posts;
mod publish_post;
mod schedule_post;
mod sync_post_tags;
pub(crate) mod transition_post;
mod unpublish_post;
mod update_post_seo;

use laravel::db;
use laravel::time::Timestamp;

pub use archive_post::ArchivePost;
pub use create_post::CreatePost;
pub(crate) use create_post::{hydrate, persist};
pub use publish_due_posts::PublishDuePosts;
pub use publish_post::PublishPost;
pub use schedule_post::SchedulePost;
pub use sync_post_tags::SyncPostTags;
pub use unpublish_post::UnpublishPost;
pub use update_post_seo::UpdatePostSeo;

use crate::error::{PostsError, framework};

/// Runs `work` in a transaction (a savepoint inside the caller's).
pub(crate) async fn transaction<T>(work: impl AsyncFnOnce() -> Result<T, PostsError>) -> Result<T, PostsError> {
    // Boxed once here: 0.3's transaction futures are large enough to trip `large_futures` at
    // every action that awaits this helper.
    Box::pin(db::transaction(async move |_tx| work().await.map_err(framework)))
        .await
        .map_err(PostsError::lift)
}

/// Runs `write` (a `create!` or `update!` of `M`) through sluggable's collision retry, as the PHP
/// twin's `HasSlug` wraps every insert and update: a write that loses a slug race to a concurrent
/// one runs again with the next free slug instead of failing on the unique index.
pub(crate) async fn slugged<M, T, F, Fut>(write: F) -> Result<T, PostsError>
where
    M: sluggable_for_rust_laravel::Sluggable,
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = laravel::Result<T>>,
{
    sluggable_for_rust_laravel::retrying::<M, T, F, Fut>(write)
        .await
        .map_err(|error| match error {
            // The write's own error (a hook's refusal, a database failure): lift what it carries.
            sluggable_for_rust_laravel::SluggableError::Framework(inner) => PostsError::lift(inner),
            other => PostsError::from(other),
        })
}

/// Now, truncated to the whole second (the PHP twin's `timestamp` columns).
pub(crate) fn now() -> Timestamp {
    second(laravel::now().timestamp())
}

/// `at`, truncated to the whole second, as PHP stores a date.
pub(crate) fn second(at: Timestamp) -> Timestamp {
    Timestamp::from_second(at.as_second()).unwrap_or(at)
}
