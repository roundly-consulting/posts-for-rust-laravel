use laravel::model::update;

use crate::data::SeoData;
use crate::error::PostsError;
use crate::models::Post;

/// Stores a post's SEO fields (the PHP `UpdatePostSeoAction`): the meta title and description go
/// to the current locale, the rest replaces the post's SEO bag.
#[derive(Debug, Clone, Copy, Default)]
pub struct UpdatePostSeo;

impl UpdatePostSeo {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Stores `data` on `post`; the post as stored.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, post: &Post, data: &SeoData) -> Result<Post, PostsError> {
        let mut changed = post.clone();
        changed.set_seo(data);
        let saved = post.clone();
        if !saved.exists() {
            return super::persist(&changed).await;
        }
        // The slug may come from a meta column (`POSTS_SLUGS_SOURCE`), so the write can race.
        super::slugged::<Post, _, _, _>(|| {
            let (mut saved, changed) = (saved.clone(), changed.clone());
            async move {
                update!(saved {
                    meta_title: changed.meta_title,
                    meta_description: changed.meta_description,
                    seo: changed.seo,
                })
                .await?;
                Ok(saved)
            }
        })
        .await
    }
}
