//! `{post}` route binding (the PHP `Route::model('post', …)` with sluggable's binding).

use laravel::routing::RouteModel;
use sluggable_for_rust_laravel::{ModelSlugs, SluggableError};

use crate::config::PostsConfig;
use crate::keys;
use crate::models::Post;

/// The live post a `{post}` route segment names. Take it as `Bound<RoutedPost>`.
///
/// With `POSTS_SLUGS_ROUTE_BINDING` on (the default) the segment is a slug: the current locale's
/// match, else the fallback locale's, else any locale's; with `POSTS_SLUG_HISTORY` on, a retired
/// slug answers with a redirect to the current one. With it off, the segment is the post's key.
/// Anything else is a 404.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutedPost(pub Post);

impl RoutedPost {
    /// The post.
    #[must_use]
    pub fn into_inner(self) -> Post {
        self.0
    }
}

impl std::ops::Deref for RoutedPost {
    type Target = Post;

    fn deref(&self) -> &Post {
        &self.0
    }
}

impl RouteModel for RoutedPost {
    const PARAMETER: &'static str = "post";

    type Key = String;

    async fn find(key: String) -> laravel::Result<Option<Self>> {
        if PostsConfig::current().slugs_route_binding {
            return match ModelSlugs::<Post>::new().resolve_route(&key).await {
                Ok(post) => Ok(Some(Self(post))),
                Err(SluggableError::NotFound { .. }) => Ok(None),
                Err(error) => Err(error.into()),
            };
        }
        let Some(id) = keys::post_id(&key) else {
            return Ok(None);
        };
        Ok(Post::query()
            .filter(Post::id.eq(id) & Post::kept())
            .first()
            .await?
            .map(Self))
    }
}
