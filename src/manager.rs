use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;
use sluggable_for_rust_laravel::ModelSlugs;

use crate::actions::{
    ArchivePost, CreatePost, PublishDuePosts, PublishPost, SchedulePost, SyncPostTags, UnpublishPost, UpdatePostSeo,
};
use crate::contract::PostsApi;
use crate::data::{self, SeoData, TagInput};
use crate::error::PostsError;
use crate::models::Post;

/// The package's API: thin methods that run an action each (the PHP `PostsManager`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PostsManager;

#[async_trait]
impl PostsApi for PostsManager {
    async fn create(&self, data: data::CreatePost) -> Result<Post, PostsError> {
        CreatePost::new().execute(data).await
    }

    async fn publish(&self, post: &Post, at: Option<Timestamp>) -> Result<Post, PostsError> {
        PublishPost::new().execute(post, at).await
    }

    async fn schedule(&self, post: &Post, at: Timestamp) -> Result<Post, PostsError> {
        SchedulePost::new().execute(post, at).await
    }

    async fn archive(&self, post: &Post) -> Result<Post, PostsError> {
        ArchivePost::new().execute(post).await
    }

    async fn unpublish(&self, post: &Post) -> Result<Post, PostsError> {
        UnpublishPost::new().execute(post).await
    }

    async fn seo(&self, post: &Post, data: SeoData) -> Result<Post, PostsError> {
        UpdatePostSeo::new().execute(post, &data).await
    }

    async fn sync_tags(&self, post: &Post, tags: Vec<TagInput>) -> Result<Post, PostsError> {
        SyncPostTags::new().execute(post, tags).await
    }

    async fn publish_due(&self) -> Result<u64, PostsError> {
        PublishDuePosts::new().execute().await
    }

    async fn find_by_slug(&self, slug: &str, locale: Option<&str>) -> Result<Option<Post>, PostsError> {
        Ok(ModelSlugs::<Post>::new().find_by_slug(slug, None, locale).await?)
    }
}
