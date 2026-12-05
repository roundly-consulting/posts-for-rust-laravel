use laravel::model::create;

use crate::data;
use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::events::{PostPublished, PostScheduled};
use crate::keys;
use crate::models::Post;
use crate::translations::Translatable;

/// Creates a post (the PHP `CreatePostAction`). A post created published (dated now when no date
/// is given) dispatches [`PostPublished`]; one created scheduled dispatches [`PostScheduled`].
#[derive(Debug, Clone, Copy, Default)]
pub struct CreatePost;

impl CreatePost {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Creates the post `data` describes; the post as stored.
    ///
    /// # Errors
    ///
    /// [`PostsError::ScheduledWithoutDate`], [`PostsError::UnsupportedKey`] for an author key
    /// that doesn't fit, a slug error, or a database error.
    pub async fn execute(&self, data: data::CreatePost) -> Result<Post, PostsError> {
        let post = persist(&hydrate(&data)?).await?;
        match post.status {
            PostStatus::Published => {
                PostPublished { post_id: post.id }.dispatch().await?;
            }
            PostStatus::Scheduled => {
                PostScheduled { post_id: post.id }.dispatch().await?;
            }
            PostStatus::Draft | PostStatus::Archived => {}
        }
        Ok(post)
    }
}

/// The unsaved post `data` describes (the PHP `PostHydrator`), so the action and the fake return
/// the same shape.
///
/// # Errors
///
/// [`PostsError::ScheduledWithoutDate`], or [`PostsError::UnsupportedKey`].
pub(crate) fn hydrate(data: &data::CreatePost) -> Result<Post, PostsError> {
    if data.status == PostStatus::Scheduled && data.published_at.is_none() {
        return Err(PostsError::ScheduledWithoutDate);
    }
    let id = serde_json::to_value(keys::PostId::default()).unwrap_or_default();
    let mut post: Post = serde_json::from_value(serde_json::json!({ "id": id, "status": data.status }))
        .map_err(|error| PostsError::Framework(laravel::Error::msg(error.to_string())))?;
    post.published_at = match data.published_at {
        Some(at) => Some(super::second(at)),
        // A published post with no date would never match `published()` (published_at <= now).
        None if data.status == PostStatus::Published => Some(super::now()),
        None => None,
    };
    // SEO first: its meta title/description land on the current locale, and an explicit
    // per-locale value from the translations below wins over it.
    if let Some(seo) = &data.seo {
        post.set_seo(seo);
    }
    for translation in &data.translations {
        let locale = translation.locale.as_str();
        for (attribute, value) in [
            ("title", &translation.title),
            ("slug", &translation.slug),
            ("perex", &translation.perex),
            ("content", &translation.content),
            ("meta_title", &translation.meta_title),
            ("meta_description", &translation.meta_description),
        ] {
            if let Some(value) = value {
                post.set_translation(attribute, locale, value);
            }
        }
    }
    if let Some(author) = &data.author {
        post.author_type = Some(author.kind.clone());
        post.author_id = Some(keys::author_id(author)?);
    }
    Ok(post)
}

/// Inserts an unsaved post; the post as stored.
///
/// # Errors
///
/// A slug or database error.
pub(crate) async fn persist(post: &Post) -> Result<Post, PostsError> {
    super::slugged::<Post, _, _, _>(|| {
        let post = post.clone();
        async move {
            create!(Post {
                status: post.status,
                published_at: post.published_at,
                title: post.title,
                slug: post.slug,
                perex: post.perex,
                content: post.content,
                meta_title: post.meta_title,
                meta_description: post.meta_description,
                seo: post.seo,
                author_type: post.author_type,
                author_id: post.author_id,
            })
            .await
        }
    })
    .await
}
