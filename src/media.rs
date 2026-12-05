//! First-class media for posts (the PHP `HasPostMedia`), built on the media library: a
//! single-file `featured` image, a `gallery` and a `content` bucket for inline media, with readers
//! for the featured image, the gallery and an inline `[media:UUID]` content renderer (the PHP
//! `ContentMediaRenderer` and `MediaUrl`).
//!
//! Register posts with the media library's provider so it knows the buckets:
//! `MediaLibraryServiceProvider::default().model::<Post>()`. The buckets are built from the
//! `POSTS_MEDIA_*` settings once the configuration is final.

use std::collections::BTreeMap;

use laravel::config::Config;
use media_library_for_rust_laravel::{HasMedia, Media, MediaBucket, MediaBuckets, ModelRegistry, media_library};

use crate::config::{OnMissing, PostsConfig};
use crate::error::PostsError;
use crate::models::Post;
use crate::tokens;
use crate::translations::Translatable;

/// Web image formats the featured and gallery buckets accept.
pub const IMAGE_MIME_TYPES: [&str; 5] = ["image/jpeg", "image/png", "image/webp", "image/gif", "image/avif"];

/// PHP's `e()`: `htmlspecialchars($value, ENT_QUOTES)`.
pub(crate) fn e(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#039;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn configure(bucket: MediaBucket, settings: &PostsConfig) -> MediaBucket {
    let bucket = match settings.media_disk() {
        Some(disk) => bucket.use_disk(disk),
        None => bucket,
    };
    // `None` leaves the media library's own ladder; an explicit list overrides it. The settings
    // were checked when the application booted; a bad value reads the ladder.
    bucket.responsive_widths(settings.responsive_widths().ok().flatten())
}

impl HasMedia for Post {
    fn register_media_buckets_with(buckets: &mut MediaBuckets, config: &Config) {
        let settings = config.get::<PostsConfig>().cloned().unwrap_or_default();
        let mut featured = MediaBucket::new(settings.featured_bucket())
            .single_file()
            .accepts_mime_types(IMAGE_MIME_TYPES);
        if let Some(fallback) = settings.featured_fallback_url() {
            featured = featured.use_fallback_url(fallback);
        }
        buckets.add(configure(featured, &settings));
        buckets.add(configure(
            MediaBucket::new(settings.gallery_bucket()).accepts_mime_types(IMAGE_MIME_TYPES),
            &settings,
        ));
        // Inline media of any type (images render responsively, other files as links), so the
        // content bucket stays mime-open.
        buckets.add(configure(MediaBucket::new(settings.content_bucket()), &settings));
    }
}

/// `media`'s URL for `variant` once that variant was generated, else the original's (the PHP
/// `MediaUrl::of`): variants are warmed on a queue, and an author's `|typo` must not fail a page.
async fn url_of(media: &Media, variant: &str) -> Result<String, PostsError> {
    let variant = if !variant.is_empty() && media.has_generated_variant(variant) {
        variant
    } else {
        ""
    };
    Ok(media_library().await?.url(media, variant).await?)
}

impl Post {
    /// The featured bucket's name.
    #[must_use]
    pub fn featured_bucket() -> String {
        PostsConfig::current().featured_bucket()
    }

    /// The gallery bucket's name.
    #[must_use]
    pub fn gallery_bucket() -> String {
        PostsConfig::current().gallery_bucket()
    }

    /// The content bucket's name.
    #[must_use]
    pub fn content_bucket() -> String {
        PostsConfig::current().content_bucket()
    }

    /// The featured image.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn featured_image(&self) -> Result<Option<Media>, PostsError> {
        Ok(self.media().first(&Self::featured_bucket()).await?)
    }

    /// The featured image's URL: `variant`'s once it was generated, else the original's; without
    /// a featured image, the bucket's fallback URL (`POSTS_MEDIA_FEATURED_FALLBACK`), else `""`.
    /// Never fails for an unknown or not-yet-generated variant.
    ///
    /// # Errors
    ///
    /// A database or media error.
    pub async fn featured_image_url(&self, variant: &str) -> Result<String, PostsError> {
        match self.featured_image().await? {
            Some(media) => url_of(&media, variant).await,
            // The settings in force, as PHP's bucket reads `posts.media.featured_fallback_url` when the
            // post registers its buckets.
            None => Ok(PostsConfig::current().featured_fallback_url().unwrap_or_default()),
        }
    }

    /// The gallery, in order.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn gallery_images(&self) -> Result<Vec<Media>, PostsError> {
        Ok(self.media().get(&Self::gallery_bucket()).await?)
    }

    /// The gallery's URLs, in order: each `variant`'s once it was generated, else the original's.
    ///
    /// # Errors
    ///
    /// A database or media error.
    pub async fn gallery_image_urls(&self, variant: &str) -> Result<Vec<String>, PostsError> {
        let mut urls = Vec::new();
        for media in self.gallery_images().await? {
            urls.push(url_of(&media, variant).await?);
        }
        Ok(urls)
    }

    /// The body in `locale` (the current one when `None`, with fallback), its inline
    /// `[media:UUID]` / `[media:UUID|variant]` tokens expanded into responsive images and links
    /// from the post's own content bucket, never any other media.
    ///
    /// **The result is raw, unescaped HTML**: the stored body is returned as written, only the
    /// tokens are replaced (with escaped values). Print it only when the body is trusted (written
    /// by trusted editors) or was sanitised when it was saved; this package never sanitises.
    ///
    /// A missing UUID is stripped or kept (`POSTS_MEDIA_INLINE_ON_MISSING`); a token's variant (or
    /// `POSTS_MEDIA_INLINE_DEFAULT_VARIANT`) that is unknown or not generated renders the
    /// original. With `POSTS_MEDIA_INLINE_ENABLED` off the body comes back as it is.
    ///
    /// # Errors
    ///
    /// A database or media error, or an invalid `POSTS_MEDIA_INLINE_ON_MISSING`.
    pub async fn render_content(&self, locale: Option<&str>) -> Result<String, PostsError> {
        let locale = locale.map_or_else(package_toolkit_for_rust_laravel::locale::current, str::to_owned);
        let content = self.translation("content", &locale, true);
        let settings = PostsConfig::current();
        if !settings.media_inline_enabled {
            return Ok(content);
        }
        let found = tokens::tokens(&content);
        if found.is_empty() {
            return Ok(content);
        }
        let wanted = tokens::extract_uuids(&content);
        let media: Vec<Media> = self
            .media()
            .get(&Self::content_bucket())
            .await?
            .into_iter()
            .filter(|media| wanted.contains(&media.uuid.to_string()))
            .collect();
        let default_variant = settings.inline_default_variant();
        let on_missing = settings.inline_on_missing()?;
        let mut rendered = Vec::with_capacity(found.len());
        for token in &found {
            let variant = if token.variant.is_empty() {
                default_variant.as_str()
            } else {
                token.variant.as_str()
            };
            rendered.push(match media.iter().find(|media| media.uuid.to_string() == token.uuid) {
                Some(media) => render_media(media, variant).await?,
                None if on_missing == OnMissing::Keep => content[token.start..token.end].to_owned(),
                None => String::new(),
            });
        }
        let mut rendered = rendered.into_iter();
        Ok(tokens::replace(&content, |_| rendered.next().unwrap_or_default()))
    }

    /// The names of the variants `media` gets in its bucket (the PHP `Media::resolveVariants()`):
    /// the bucket's own, its responsive widths no wider than the original, then the model-level
    /// ones for the bucket.
    pub(crate) async fn variant_names(media: &Media) -> Vec<String> {
        let Ok(registry) = laravel::resolve::<ModelRegistry>().await else {
            return Vec::new();
        };
        let Some(definition) = registry.get(<Self as laravel::model::Model>::META.morph) else {
            return Vec::new();
        };
        let mut names = Vec::new();
        if let Some(bucket) = definition.bucket(&media.bucket_name).await {
            names.extend(bucket.variants().all().iter().map(|variant| variant.name.clone()));
            let original = media.width.filter(|width| *width > 0);
            for width in bucket.responsive_widths_list().unwrap_or_default() {
                if original.is_some_and(|original| i64::from(width) > original) {
                    continue;
                }
                names.push(format!("responsive-{width}"));
            }
        }
        names.extend(
            definition
                .variants
                .for_bucket(&media.bucket_name)
                .into_iter()
                .map(|variant| variant.name),
        );
        names
    }
}

async fn render_media(media: &Media, variant: &str) -> Result<String, PostsError> {
    if !media.is_image() {
        return Ok(format!(
            "<a href=\"{}\">{}</a>",
            e(&url_of(media, "").await?),
            e(&media.name)
        ));
    }
    // An unknown or not-yet-generated variant renders the original, never an error.
    if !variant.is_empty() {
        return Ok(format!(
            "<img src=\"{}\" alt=\"{}\">",
            e(&url_of(media, variant).await?),
            e(&media.name)
        ));
    }
    let attributes = BTreeMap::from([("alt".to_owned(), media.name.clone())]);
    Ok(media_library().await?.responsive_image(media, "", &attributes).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_like_php() {
        assert_eq!(
            e(r#"<a href="x">'&'</a>/"#),
            "&lt;a href=&quot;x&quot;&gt;&#039;&amp;&#039;&lt;/a&gt;/"
        );
    }
}
