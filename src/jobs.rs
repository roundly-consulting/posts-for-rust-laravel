//! The package's queued work.

use laravel::queue::{Queueable, job};
use media_library_for_rust_laravel::HasMedia;
use media_library_for_rust_laravel::jobs::GenerateVariantsJob;

use crate::config::PostsConfig;
use crate::keys::PostId;
use crate::models::Post;

/// (Re)warms a published post's media variants (the PHP queued `WarmPostMediaVariants`
/// listener): one media library `GenerateVariantsJob` per media across the featured, gallery and
/// content buckets, so responsive derivatives are ready when the post goes live. A no-op when
/// `POSTS_MEDIA_WARM_ON_PUBLISH` is off, the post is gone, or it carries no media.
#[derive(Debug, Clone, Queueable)]
pub struct WarmPostMediaVariants {
    /// The post's key.
    pub post_id: PostId,
}

#[job(name = "posts.warm-media-variants")]
impl WarmPostMediaVariants {
    async fn handle(self) -> laravel::Result<()> {
        if !PostsConfig::current().media_warm_on_publish {
            return Ok(());
        }
        let Some(post) = Post::query()
            .filter(Post::id.eq(self.post_id) & Post::kept())
            .first()
            .await?
        else {
            return Ok(());
        };
        for bucket in [Post::featured_bucket(), Post::gallery_bucket(), Post::content_bucket()] {
            for media in post.media().get(&bucket).await? {
                let variant_names = Post::variant_names(&media).await;
                if variant_names.is_empty() {
                    continue;
                }
                GenerateVariantsJob {
                    media_id: media.id,
                    variant_names,
                }
                .dispatch()
                .await?;
            }
        }
        Ok(())
    }
}
