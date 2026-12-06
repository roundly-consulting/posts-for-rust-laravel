//! The package settings (`POSTS_*`), with the PHP twin's strict readers.

// One flag per PHP setting: the twin's config keys, not a state machine.
#![allow(clippy::struct_excessive_bools)]

use std::future::Future;

use laravel::config::Section;
use laravel::context::Context;
use package_toolkit_for_rust_laravel::config::{ConfigError, ensure_one_of};

use crate::keys;

tokio::task_local! {
    static SCOPED: PostsConfig;
}

/// The package's settings, read from the environment (the PHP twin's `config/posts.php`).
///
/// Settings the PHP twin keeps in its config file without an env variable read `POSTS_<KEY>`
/// here (`POSTS_SLUGS_UNIQUE`, `POSTS_MEDIA_INLINE_ON_MISSING`, …); hosts may also change them in
/// code with `config.section_mut::<PostsConfig>()`, or for one piece of work with
/// [`PostsConfig::scope`]. A blank value is not set, so the default applies. Every value is
/// checked when the application boots, so a typo stops it instead of quietly picking a side.
#[derive(Clone, Debug, Section)]
pub struct PostsConfig {
    /// Run the package migrations (`POSTS_RUN_MIGRATIONS`); off when the host copies them.
    #[env("POSTS_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The author models' key type (`POSTS_KEY_TYPE`): `bigint`, `uuid` or `ulid`, matching the
    /// build (the `uuid-keys` / `ulid-keys` features).
    #[env("POSTS_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// The posts tables' own key type (`POSTS_PRIMARY_KEY_TYPE`): `bigint`, `uuid` or `ulid`,
    /// matching the build (the `uuid-ids` / `ulid-ids` features).
    #[env("POSTS_PRIMARY_KEY_TYPE", default = "bigint")]
    pub primary_key_type: String,

    /// Whether a post may exist without an author (`POSTS_AUTHOR_NULLABLE`); read when the
    /// migration runs.
    #[env("POSTS_AUTHOR_NULLABLE", default = true)]
    pub author_nullable: bool,

    /// The locale a translation falls back to (`POSTS_FALLBACK_LOCALE`); blank: the app's.
    #[env("POSTS_FALLBACK_LOCALE", default = "")]
    pub fallback_locale: String,

    /// The translatable package's fallback locale (`TRANSLATABLE_FALLBACK_LOCALE`), which wins
    /// over [`fallback_locale`](Self::fallback_locale) as in the PHP twin.
    #[env("TRANSLATABLE_FALLBACK_LOCALE", default = "")]
    pub translatable_fallback_locale: String,

    /// The column post slugs are generated from (`POSTS_SLUGS_SOURCE`): `title`, `perex`,
    /// `content`, `meta_title` or `meta_description`.
    #[env("POSTS_SLUGS_SOURCE", default = "title")]
    pub slugs_source: String,

    /// The slug word separator (`POSTS_SLUGS_SEPARATOR`).
    #[env("POSTS_SLUGS_SEPARATOR", default = "-")]
    pub slugs_separator: String,

    /// Suffix colliding slugs per locale, backed by unique indexes built at migrate time
    /// (`POSTS_SLUGS_UNIQUE`).
    #[env("POSTS_SLUGS_UNIQUE", default = true)]
    pub slugs_unique: bool,

    /// `{post}` binds by slug (`POSTS_SLUGS_ROUTE_BINDING`); see [`RoutedPost`](crate::RoutedPost).
    #[env("POSTS_SLUGS_ROUTE_BINDING", default = true)]
    pub slugs_route_binding: bool,

    /// Remember retired post slugs and answer old URLs with a redirect (`POSTS_SLUG_HISTORY`).
    #[env("POSTS_SLUG_HISTORY", default = false)]
    pub slug_history: bool,

    /// Freeze a published post's slugs (`POSTS_SLUGS_LOCK_WHEN_PUBLISHED`).
    #[env("POSTS_SLUGS_LOCK_WHEN_PUBLISHED", default = false)]
    pub slugs_lock_when_published: bool,

    /// The `og:site_name` default (`POSTS_SITE_NAME`).
    #[env("POSTS_SITE_NAME", default = "")]
    pub seo_site_name: String,

    /// The `twitter:site` default (`POSTS_TWITTER_SITE`).
    #[env("POSTS_TWITTER_SITE", default = "")]
    pub seo_twitter_site: String,

    /// The `twitter:card` default (`POSTS_SEO_DEFAULT_CARD`): `summary`, `summary_large_image`,
    /// `app` or `player`.
    #[env("POSTS_SEO_DEFAULT_CARD", default = "summary_large_image")]
    pub seo_default_card: String,

    /// The robots default (`POSTS_SEO_DEFAULT_ROBOTS`).
    #[env("POSTS_SEO_DEFAULT_ROBOTS", default = "index,follow")]
    pub seo_default_robots: String,

    /// The schema.org `@type` (`POSTS_JSON_LD_TYPE`): `BlogPosting` or `Article`.
    #[env("POSTS_JSON_LD_TYPE", default = "BlogPosting")]
    pub json_ld_type: String,

    /// The author field the JSON-LD author name is read from (`POSTS_JSON_LD_AUTHOR_ATTRIBUTE`).
    #[env("POSTS_JSON_LD_AUTHOR_ATTRIBUTE", default = "name")]
    pub json_ld_author_attribute: String,

    /// The JSON-LD publisher name (`POSTS_PUBLISHER_NAME`); blank: no publisher.
    #[env("POSTS_PUBLISHER_NAME", default = "")]
    pub publisher_name: String,

    /// The JSON-LD publisher logo URL (`POSTS_PUBLISHER_LOGO`).
    #[env("POSTS_PUBLISHER_LOGO", default = "")]
    pub publisher_logo: String,

    /// The single-file featured image bucket (`POSTS_MEDIA_FEATURED_BUCKET`).
    #[env("POSTS_MEDIA_FEATURED_BUCKET", default = "featured")]
    pub media_featured_bucket: String,

    /// The gallery bucket (`POSTS_MEDIA_GALLERY_BUCKET`).
    #[env("POSTS_MEDIA_GALLERY_BUCKET", default = "gallery")]
    pub media_gallery_bucket: String,

    /// The bucket inline `[media:UUID]` tokens resolve against (`POSTS_MEDIA_CONTENT_BUCKET`).
    #[env("POSTS_MEDIA_CONTENT_BUCKET", default = "content")]
    pub media_content_bucket: String,

    /// The disk of the post's media (`POSTS_MEDIA_DISK`); blank: the media library's default.
    #[env("POSTS_MEDIA_DISK", default = "")]
    pub media_disk: String,

    /// The URL `featured_image_url` returns without a featured image
    /// (`POSTS_MEDIA_FEATURED_FALLBACK`); blank: `""`.
    #[env("POSTS_MEDIA_FEATURED_FALLBACK", default = "")]
    pub media_featured_fallback_url: String,

    /// The responsive widths (`POSTS_MEDIA_RESPONSIVE_WIDTHS`): a comma list of positive
    /// integers, `none` for no variants; blank: the media library's ladder.
    #[env("POSTS_MEDIA_RESPONSIVE_WIDTHS", default = "")]
    pub media_responsive_widths: String,

    /// Fall back the `og:image` to the featured image (`POSTS_MEDIA_SEO_OG_IMAGE`).
    #[env("POSTS_MEDIA_SEO_OG_IMAGE", default = true)]
    pub media_seo_og_image: bool,

    /// The featured image variant used as the `og:image` (`POSTS_MEDIA_OG_VARIANT`); blank: the
    /// original.
    #[env("POSTS_MEDIA_OG_VARIANT", default = "")]
    pub media_og_variant: String,

    /// Queue variant generation for the post's media when it is published
    /// (`POSTS_MEDIA_WARM_ON_PUBLISH`).
    #[env("POSTS_MEDIA_WARM_ON_PUBLISH", default = true)]
    pub media_warm_on_publish: bool,

    /// Render inline `[media:UUID]` tokens (`POSTS_MEDIA_INLINE_ENABLED`).
    #[env("POSTS_MEDIA_INLINE_ENABLED", default = true)]
    pub media_inline_enabled: bool,

    /// The variant a token renders by default (`POSTS_MEDIA_INLINE_DEFAULT_VARIANT`); blank: a
    /// responsive `<img>` with a `srcset` over the media's variants.
    #[env("POSTS_MEDIA_INLINE_DEFAULT_VARIANT", default = "")]
    pub media_inline_default_variant: String,

    /// `strip` or `keep` a token whose media is missing (`POSTS_MEDIA_INLINE_ON_MISSING`).
    #[env("POSTS_MEDIA_INLINE_ON_MISSING", default = "strip")]
    pub media_inline_on_missing: String,

    /// What an upheld report does to a live post (`POSTS_MODERATION_ON_RESOLVED`): `archive`,
    /// `draft`, or `off` (PHP's `null`).
    #[env("POSTS_MODERATION_ON_RESOLVED", default = "archive")]
    pub moderation_on_resolved: String,

    /// Archive a post that crosses the reports threshold (`POSTS_MODERATION_AUTO_UNPUBLISH`).
    #[env("POSTS_MODERATION_AUTO_UNPUBLISH", default = true)]
    pub moderation_auto_unpublish: bool,
}

/// What an inline token whose media is missing renders as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnMissing {
    /// Nothing.
    Strip,
    /// The token itself.
    Keep,
}

/// What an upheld report does to a live post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnResolved {
    /// Archive it.
    Archive,
    /// Move it back to draft.
    Draft,
}

/// The columns a post slug may be generated from.
pub const SLUG_SOURCES: [&str; 5] = ["title", "perex", "content", "meta_title", "meta_description"];

fn blank(value: &str) -> bool {
    value.trim().is_empty()
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if blank(value) { default } else { value }
}

fn optional(value: &str) -> Option<String> {
    (!blank(value)).then(|| value.to_owned())
}

impl PostsConfig {
    /// The settings in force: the [`scope`](Self::scope)d ones, else the running
    /// application's, else the defaults (a unit test, a raw Tokio task), never a panic.
    #[must_use]
    pub fn current() -> Self {
        if let Ok(scoped) = SCOPED.try_with(Clone::clone) {
            return scoped;
        }
        Context::current()
            .and_then(|_| laravel::config().get::<Self>().cloned())
            .unwrap_or_default()
    }

    /// Runs `work` with `self` as the settings, as PHP's `config()->set('posts.…')` does for the
    /// rest of a request. Only `work` (and what it awaits in place) sees them: a queued job or a
    /// spawned task reads the application's settings.
    pub async fn scope<F: Future>(self, work: F) -> F::Output {
        SCOPED.scope(self, work).await
    }

    /// Checks every setting, as the PHP twin's strict readers do one by one.
    ///
    /// # Errors
    ///
    /// The first problem: a key type the build doesn't store, an unknown slug source, card,
    /// schema type, strategy or moderation action, or a junk width.
    pub fn validate(&self) -> Result<(), ConfigError> {
        key_type(
            "posts.key_type",
            &self.key_type,
            keys::author_key_type(),
            "uuid-keys / ulid-keys",
        )?;
        key_type(
            "posts.primary_key_type",
            &self.primary_key_type,
            keys::primary_key_type(),
            "uuid-ids / ulid-ids",
        )?;
        if self.slug_history && keys::primary_key_type() != "bigint" {
            // Sluggable's history table keys its rows by an integer `sluggable_id`.
            return Err(ConfigError::invalid(
                "posts.slugs.history",
                "true",
                format!(
                    "false on a {} key build: slug history stores integer keys only",
                    keys::primary_key_type()
                ),
            ));
        }
        self.slug_source()?;
        self.default_card()?;
        self.json_ld_type()?;
        self.responsive_widths()?;
        self.inline_on_missing()?;
        self.on_resolved()?;
        Ok(())
    }

    /// The column post slugs are generated from.
    ///
    /// # Errors
    ///
    /// A column that isn't one of [`SLUG_SOURCES`].
    pub fn slug_source(&self) -> Result<&'static str, ConfigError> {
        let value = or(&self.slugs_source, "title");
        SLUG_SOURCES
            .into_iter()
            .find(|source| *source == value)
            .ok_or_else(|| ConfigError::not_one_of("posts.slugs.source", value, &SLUG_SOURCES))
    }

    /// The slug separator; blank reads `-`.
    #[must_use]
    pub fn slug_separator(&self) -> String {
        or(&self.slugs_separator, "-").to_owned()
    }

    /// The fallback locale: `POSTS_FALLBACK_LOCALE`, else the app's, else `en` (the PHP
    /// `PostsConfig::fallbackLocale`, used by the slug lookups).
    #[must_use]
    pub fn slug_fallback_locale(&self) -> String {
        optional(&self.fallback_locale)
            .or_else(|| optional(&package_toolkit_for_rust_laravel::locale::config().fallback_locale))
            .unwrap_or_else(|| "en".to_owned())
    }

    /// The fallback locale a translation read tries: `TRANSLATABLE_FALLBACK_LOCALE`, else
    /// `POSTS_FALLBACK_LOCALE`, else the app's; `None` when none is set.
    #[must_use]
    pub fn translation_fallback_locale(&self) -> Option<String> {
        optional(&self.translatable_fallback_locale)
            .or_else(|| optional(&self.fallback_locale))
            .or_else(|| {
                Context::current()
                    .and_then(|_| optional(&package_toolkit_for_rust_laravel::locale::config().fallback_locale))
            })
    }

    /// The default `twitter:card`.
    ///
    /// # Errors
    ///
    /// Anything but one of X's card types.
    pub fn default_card(&self) -> Result<String, ConfigError> {
        let value = or(&self.seo_default_card, "summary_large_image");
        ensure_one_of(
            "posts.seo.default-card",
            value,
            &["summary", "summary_large_image", "app", "player"],
        )?;
        Ok(value.to_owned())
    }

    /// The default robots directive.
    #[must_use]
    pub fn default_robots(&self) -> String {
        or(&self.seo_default_robots, "index,follow").to_owned()
    }

    /// The site name, if set.
    #[must_use]
    pub fn site_name(&self) -> Option<String> {
        optional(&self.seo_site_name)
    }

    /// The `twitter:site`, if set.
    #[must_use]
    pub fn twitter_site(&self) -> Option<String> {
        optional(&self.seo_twitter_site)
    }

    /// The schema.org `@type`.
    ///
    /// # Errors
    ///
    /// Anything but `BlogPosting` or `Article`.
    pub fn json_ld_type(&self) -> Result<String, ConfigError> {
        let value = or(&self.json_ld_type, "BlogPosting");
        ensure_one_of("posts.json-ld.type", value, &["BlogPosting", "Article"])?;
        Ok(value.to_owned())
    }

    /// The author field the JSON-LD author name comes from.
    #[must_use]
    pub fn json_ld_author_attribute(&self) -> String {
        or(&self.json_ld_author_attribute, "name").to_owned()
    }

    /// The publisher name, if set.
    #[must_use]
    pub fn publisher_name(&self) -> Option<String> {
        optional(&self.publisher_name)
    }

    /// The publisher logo, if set.
    #[must_use]
    pub fn publisher_logo(&self) -> Option<String> {
        optional(&self.publisher_logo)
    }

    /// The featured bucket.
    #[must_use]
    pub fn featured_bucket(&self) -> String {
        or(&self.media_featured_bucket, "featured").to_owned()
    }

    /// The gallery bucket.
    #[must_use]
    pub fn gallery_bucket(&self) -> String {
        or(&self.media_gallery_bucket, "gallery").to_owned()
    }

    /// The content bucket.
    #[must_use]
    pub fn content_bucket(&self) -> String {
        or(&self.media_content_bucket, "content").to_owned()
    }

    /// The media disk, or `None` for the media library's default.
    #[must_use]
    pub fn media_disk(&self) -> Option<String> {
        optional(&self.media_disk)
    }

    /// The featured fallback URL, if set.
    #[must_use]
    pub fn featured_fallback_url(&self) -> Option<String> {
        optional(&self.media_featured_fallback_url)
    }

    /// The responsive widths, deduplicated in order (`Some(vec![])` declares no variants), or
    /// `None` for the media library's ladder.
    ///
    /// # Errors
    ///
    /// A width that isn't a positive integer.
    pub fn responsive_widths(&self) -> Result<Option<Vec<u32>>, ConfigError> {
        let value = self.media_responsive_widths.trim();
        if value.is_empty() {
            return Ok(None);
        }
        if value.eq_ignore_ascii_case("none") || value == "[]" {
            return Ok(Some(Vec::new()));
        }
        let mut widths: Vec<u32> = Vec::new();
        for part in value.split(',') {
            let part = part.trim();
            let width = part
                .parse::<u32>()
                .ok()
                .filter(|width| *width >= 1 && part.bytes().all(|byte| byte.is_ascii_digit()))
                .ok_or_else(|| {
                    ConfigError::invalid("posts.media.responsive_widths", part, "a list of positive integers")
                })?;
            if !widths.contains(&width) {
                widths.push(width);
            }
        }
        Ok(Some(widths))
    }

    /// The `og:image` variant (`""`: the original).
    #[must_use]
    pub fn og_variant(&self) -> String {
        self.media_og_variant.trim().to_owned()
    }

    /// The variant an inline token renders by default (`""`: the original).
    #[must_use]
    pub fn inline_default_variant(&self) -> String {
        self.media_inline_default_variant.trim().to_owned()
    }

    /// What an inline token whose media is missing renders as.
    ///
    /// # Errors
    ///
    /// Anything but `strip` or `keep`.
    pub fn inline_on_missing(&self) -> Result<OnMissing, ConfigError> {
        let value = or(&self.media_inline_on_missing, "strip");
        ensure_one_of("posts.media.inline.on_missing", value, &["strip", "keep"])?;
        Ok(if value == "keep" {
            OnMissing::Keep
        } else {
            OnMissing::Strip
        })
    }

    /// What an upheld report does, or `None` when the path is off.
    ///
    /// # Errors
    ///
    /// Anything but `archive`, `draft`, `off`, `false` or blank.
    pub fn on_resolved(&self) -> Result<Option<OnResolved>, ConfigError> {
        let value = self.moderation_on_resolved.trim();
        if blank(value) || value.eq_ignore_ascii_case("off") || value.eq_ignore_ascii_case("false") {
            return Ok(None);
        }
        ensure_one_of("posts.moderation.on_resolved", value, &["archive", "draft"])?;
        Ok(Some(if value == "draft" {
            OnResolved::Draft
        } else {
            OnResolved::Archive
        }))
    }
}

fn key_type(key: &str, value: &str, built: &str, features: &str) -> Result<(), ConfigError> {
    let value = or(value, "bigint");
    ensure_one_of(key, value, &["bigint", "uuid", "ulid"])?;
    if value != built {
        return Err(ConfigError::invalid(
            key,
            value,
            format!("{built}, the type this build stores (enable the {features} feature for another)"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        // The key types default to bigint, as PHP's; another build must name its own.
        let config = PostsConfig {
            key_type: keys::author_key_type().to_owned(),
            primary_key_type: keys::primary_key_type().to_owned(),
            ..PostsConfig::default()
        };
        assert!(config.validate().is_ok());
        assert_eq!(config.slug_source().ok(), Some("title"));
        assert_eq!(config.responsive_widths().ok(), Some(None));
        assert_eq!(config.on_resolved().ok(), Some(Some(OnResolved::Archive)));
        assert_eq!(config.slug_fallback_locale(), "en");
    }

    #[test]
    fn slug_history_needs_integer_post_keys() {
        let config = PostsConfig {
            key_type: keys::author_key_type().to_owned(),
            primary_key_type: keys::primary_key_type().to_owned(),
            slug_history: true,
            ..PostsConfig::default()
        };
        let refused = config.validate().err().map(|error| error.to_string());
        if keys::primary_key_type() == "bigint" {
            assert_eq!(refused, None);
        } else {
            assert!(refused.is_some_and(|message| message.contains("posts.slugs.history")));
        }
    }

    #[test]
    fn junk_is_refused() {
        let mut config = PostsConfig {
            media_responsive_widths: "640, 320,640".to_owned(),
            ..PostsConfig::default()
        };
        assert_eq!(config.responsive_widths().ok(), Some(Some(vec![640, 320])));
        config.media_responsive_widths = "none".to_owned();
        assert_eq!(config.responsive_widths().ok(), Some(Some(Vec::new())));
        config.media_responsive_widths = "0".to_owned();
        assert!(config.validate().is_err());
        config.media_responsive_widths = String::new();
        config.moderation_on_resolved = "archvie".to_owned();
        assert!(config.validate().is_err());
        config.moderation_on_resolved = "off".to_owned();
        assert_eq!(config.on_resolved().ok(), Some(None));
        config.moderation_on_resolved = "draft".to_owned();
        assert_eq!(config.on_resolved().ok(), Some(Some(OnResolved::Draft)));
        config.json_ld_type = "BlogPostng".to_owned();
        assert!(config.validate().is_err());
        config.json_ld_type = String::new();
        config.seo_default_card = "big".to_owned();
        assert!(config.validate().is_err());
        config.seo_default_card = String::new();
        config.slugs_source = "slug".to_owned();
        assert!(config.validate().is_err());
        config.slugs_source = String::new();
        config.media_inline_on_missing = "drop".to_owned();
        assert!(config.validate().is_err());
        config.media_inline_on_missing = "keep".to_owned();
        assert_eq!(config.inline_on_missing().ok(), Some(OnMissing::Keep));
        config.key_type = "uuid".to_owned();
        assert!(config.validate().is_err());
        config.key_type = "guid".to_owned();
        assert!(config.validate().is_err());
    }
}
