use laravel::db::Builder;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::builder::PendingPost;
use crate::data::{CreatePost, SeoData, TagInput};
use crate::error::PostsError;
use crate::models::Post;

/// Everything the package offers an application (the PHP `Posts` facade). Resolve it with
/// [`posts()`](crate::posts); a test swaps in [`PostsFake`](crate::PostsFake). The `draft()`
/// builder, the model's lifecycle methods, the moderation listeners and `posts:publish-scheduled`
/// all go through it.
#[async_trait]
pub trait PostsApi: Send + Sync {
    /// Creates a post; see [`actions::CreatePost`](crate::actions::CreatePost).
    async fn create(&self, data: CreatePost) -> Result<Post, PostsError>;

    /// Starts a post; finish it with [`save`](PendingPost::save),
    /// [`publish`](PendingPost::publish) or [`schedule`](PendingPost::schedule).
    fn draft(&self) -> PendingPost {
        PendingPost::new()
    }

    /// Publishes the post at `at` (now when `None`); see
    /// [`actions::PublishPost`](crate::actions::PublishPost).
    async fn publish(&self, post: &Post, at: Option<Timestamp>) -> Result<Post, PostsError>;

    /// Schedules the post to go live at `at`; see
    /// [`actions::SchedulePost`](crate::actions::SchedulePost).
    async fn schedule(&self, post: &Post, at: Timestamp) -> Result<Post, PostsError>;

    /// Archives the post; see [`actions::ArchivePost`](crate::actions::ArchivePost).
    async fn archive(&self, post: &Post) -> Result<Post, PostsError>;

    /// Moves the post back to draft; see [`actions::UnpublishPost`](crate::actions::UnpublishPost).
    async fn unpublish(&self, post: &Post) -> Result<Post, PostsError>;

    /// Stores the post's SEO fields; see [`actions::UpdatePostSeo`](crate::actions::UpdatePostSeo).
    async fn seo(&self, post: &Post, data: SeoData) -> Result<Post, PostsError>;

    /// Syncs the post's tags; names are found or created in the current locale. See
    /// [`actions::SyncPostTags`](crate::actions::SyncPostTags).
    async fn sync_tags(&self, post: &Post, tags: Vec<TagInput>) -> Result<Post, PostsError>;

    /// Publishes every scheduled post whose time has come; how many. See
    /// [`actions::PublishDuePosts`](crate::actions::PublishDuePosts).
    async fn publish_due(&self) -> Result<u64, PostsError>;

    /// The live post with this slug: in `locale` only when given, else the current locale's
    /// match, then the fallback locale's, then any locale's.
    async fn find_by_slug(&self, slug: &str, locale: Option<&str>) -> Result<Option<Post>, PostsError>;

    /// Live posts that are published and whose publish date has passed.
    fn published(&self) -> Builder<Post> {
        self.query().filter(Post::published())
    }

    /// A query on the live posts (trashed ones are filtered out; add more filters with
    /// `.filter(..)`).
    fn query(&self) -> Builder<Post> {
        Post::query().filter(Post::kept())
    }

    /// The live posts written by `author` (the PHP host `posts()` relation).
    ///
    /// # Errors
    ///
    /// [`PostsError::UnsupportedKey`] for a key that doesn't fit the author key type.
    fn by(&self, author: &ModelRef) -> Result<Builder<Post>, PostsError> {
        Ok(self.query().filter(Post::by(author)?))
    }
}
