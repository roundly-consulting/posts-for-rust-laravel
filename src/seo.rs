//! SEO for posts: the resolved meta fields (the PHP `Post::seo()`), the schema.org JSON-LD (the
//! PHP `JsonLdBuilder`) and the rendered `posts::meta` / `posts::json-ld` views.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

use laravel::time::Timestamp;
use laravel::view::{Html, data, view};
use package_toolkit_for_rust_laravel::locale;
use serde_json::{Map, Value, json};

use crate::authors::Authors;
use crate::config::PostsConfig;
use crate::data::SeoData;
use crate::error::PostsError;
use crate::models::Post;
use crate::translations::Translatable;

/// `at` as PHP's `toIso8601String()` writes it (UTC, Laravel Rust's only clock zone).
#[must_use]
pub fn iso8601(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string()
}

/// JSON as the PHP view encodes it inside `<script>`: `JSON_HEX_TAG | JSON_HEX_AMP |
/// JSON_HEX_APOS | JSON_HEX_QUOT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE`, so a stored
/// title can never close the element or open a comment.
#[must_use]
pub fn script_json(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => out.push_str(&number.to_string()),
        Value::String(text) => write_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (index, (key, item)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(item, out);
            }
            out.push('}');
        }
    }
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\u0022"),
            '\\' => out.push_str("\\\\"),
            '<' => out.push_str("\\u003C"),
            '>' => out.push_str("\\u003E"),
            '&' => out.push_str("\\u0026"),
            '\'' => out.push_str("\\u0027"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // PHP escapes the line terminators even with JSON_UNESCAPED_UNICODE.
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

impl Post {
    /// The SEO fields, resolved (the PHP `seo()`): the meta title and description from the
    /// current locale (meta field, else title / perex, then the same pair along the fallback
    /// chain), the stored bag, then the defaults: `og:title` / `og:description` from the meta
    /// fields, the featured image as `og:image` (`POSTS_MEDIA_SEO_OG_IMAGE`), `og:type` `article`,
    /// and the configured card, `twitter:site`, robots and site name.
    ///
    /// # Errors
    ///
    /// A database or media error, or an invalid `POSTS_SEO_DEFAULT_CARD`.
    pub async fn seo_data(&self) -> Result<SeoData, PostsError> {
        let settings = PostsConfig::current();
        let base = SeoData::from_bag(
            &self.seo_bag(),
            self.seo_text("meta_title", "title"),
            self.seo_text("meta_description", "perex"),
        );
        let og_image = match base.og_image.clone() {
            Some(image) => Some(image),
            None => self.fallback_og_image(&settings).await?,
        };
        Ok(SeoData {
            og_title: base.og_title.clone().or_else(|| base.meta_title.clone()),
            og_description: base.og_description.clone().or_else(|| base.meta_description.clone()),
            og_image,
            og_type: base.og_type.clone().or_else(|| Some("article".to_owned())),
            twitter_card: match base.twitter_card.clone() {
                Some(card) => Some(card),
                None => Some(settings.default_card()?),
            },
            twitter_site: base.twitter_site.clone().or_else(|| settings.twitter_site()),
            robots: base.robots.clone().or_else(|| Some(settings.default_robots())),
            og_site_name: base.og_site_name.clone().or_else(|| settings.site_name()),
            ..base
        })
    }

    /// A meta field with the same fallback `title()` uses: the current locale's meta value, else
    /// its `content` value (meta title → title), then the same pair along the fallback chain.
    fn seo_text(&self, meta: &str, content: &str) -> Option<String> {
        let locale = locale::current();
        [
            self.translation(meta, &locale, false),
            self.translation(content, &locale, false),
            self.translation(meta, &locale, true),
            self.translation(content, &locale, true),
        ]
        .into_iter()
        .find(|value| !value.is_empty())
    }

    /// The featured image URL as the `og:image` fallback, or `None` when unavailable or off.
    async fn fallback_og_image(&self, settings: &PostsConfig) -> Result<Option<String>, PostsError> {
        if !settings.media_seo_og_image {
            return Ok(None);
        }
        let url = self.featured_image_url(&settings.og_variant()).await?;
        Ok((!url.is_empty()).then_some(url))
    }

    /// The schema.org `BlogPosting` / `Article` (`POSTS_JSON_LD_TYPE`) structured data (the PHP
    /// `toJsonLd()`), in the PHP twin's key order: headline, description, image, dates, author
    /// (from a registered author model), publisher, canonical page, keywords from the live tags
    /// and sections from the live categories.
    ///
    /// # Errors
    ///
    /// A database or media error, or an invalid setting.
    pub async fn to_json_ld(&self) -> Result<Map<String, Value>, PostsError> {
        let settings = PostsConfig::current();
        let locale = locale::current();
        let seo = self.seo_data().await?;
        let mut data = Map::new();
        data.insert("@context".to_owned(), json!("https://schema.org"));
        data.insert("@type".to_owned(), json!(settings.json_ld_type()?));
        data.insert("headline".to_owned(), json!(self.translation("title", &locale, true)));
        data.insert(
            "description".to_owned(),
            json!(seo.meta_description.clone().unwrap_or_default()),
        );
        if let Some(image) = seo.og_image.as_ref().filter(|image| !image.is_empty()) {
            data.insert("image".to_owned(), json!(image));
        }
        if let Some(at) = self.published_at {
            data.insert("datePublished".to_owned(), json!(iso8601(at)));
        }
        if let Some(at) = self.updated_at {
            data.insert("dateModified".to_owned(), json!(iso8601(at)));
        }
        if let Some(name) = self.author_name(&settings).await? {
            data.insert("author".to_owned(), json!({ "@type": "Person", "name": name }));
        }
        if let Some(name) = settings.publisher_name() {
            let mut publisher = Map::new();
            publisher.insert("@type".to_owned(), json!("Organization"));
            publisher.insert("name".to_owned(), json!(name));
            if let Some(logo) = settings.publisher_logo() {
                publisher.insert("logo".to_owned(), json!({ "@type": "ImageObject", "url": logo }));
            }
            data.insert("publisher".to_owned(), Value::Object(publisher));
        }
        if let Some(canonical) = &seo.canonical {
            data.insert(
                "mainEntityOfPage".to_owned(),
                json!({ "@type": "WebPage", "@id": canonical }),
            );
        }
        let keywords: Vec<String> = self
            .live_tags()
            .await?
            .iter()
            .map(|tag| tag.translation("name", &locale, true))
            .filter(|name| !name.is_empty())
            .collect();
        if !keywords.is_empty() {
            data.insert("keywords".to_owned(), json!(keywords));
        }
        let sections: Vec<String> = self
            .live_categories()
            .await?
            .iter()
            .map(|category| category.translation("name", &locale, true))
            .filter(|name| !name.is_empty())
            .collect();
        if !sections.is_empty() {
            data.insert("articleSection".to_owned(), json!(sections));
        }
        Ok(data)
    }

    /// The author's `POSTS_JSON_LD_AUTHOR_ATTRIBUTE` field, when the author's model is registered
    /// with the provider and the field holds a non-empty string.
    async fn author_name(&self, settings: &PostsConfig) -> Result<Option<String>, PostsError> {
        let Some(author) = self.author() else {
            return Ok(None);
        };
        let authors = match laravel::resolve::<Authors>().await {
            Ok(authors) => Arc::new((*authors).clone()),
            Err(_) => return Ok(None),
        };
        let Some(fields) = authors.load(&author).await? else {
            return Ok(None);
        };
        Ok(fields
            .get(&settings.json_ld_author_attribute())
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned))
    }

    /// The `<title>` and `<meta>` / `<link>` tags of [`seo`](Self::seo), as the `posts::meta`
    /// view renders them (override it at `resources/views/vendor/posts/meta.html`).
    ///
    /// # Errors
    ///
    /// See [`seo`](Self::seo), or a view error.
    pub async fn render_meta_tags(&self) -> Result<String, PostsError> {
        let seo = self.seo_data().await?;
        let fields: BTreeMap<&str, Option<String>> = BTreeMap::from([
            ("meta_title", seo.meta_title),
            ("meta_description", seo.meta_description),
            ("robots", seo.robots),
            ("canonical", seo.canonical),
            ("og_title", seo.og_title),
            ("og_description", seo.og_description),
            ("og_type", seo.og_type),
            ("og_image", seo.og_image),
            ("og_site_name", seo.og_site_name),
            ("twitter_card", seo.twitter_card),
            ("twitter_site", seo.twitter_site),
            ("twitter_creator", seo.twitter_creator),
        ]);
        // Escaped here as PHP's `e()` does (the template engine escapes `/` and `'` differently),
        // then passed as markup; an empty value renders no tag.
        let mut page = view("posts::meta", data! {});
        for (name, value) in fields {
            let value = value.filter(|value| !value.is_empty()).unwrap_or_default();
            page = page.with_html(name, Html::raw(crate::media::e(&value)));
        }
        Ok(page.render()?.into_string())
    }

    /// The `<script type="application/ld+json">` tag of [`to_json_ld`](Self::to_json_ld), as the
    /// `posts::json-ld` view renders it (override it at `resources/views/vendor/posts/json-ld.html`).
    ///
    /// # Errors
    ///
    /// See [`to_json_ld`](Self::to_json_ld), or a view error.
    pub async fn render_json_ld(&self) -> Result<String, PostsError> {
        let json = script_json(&Value::Object(self.to_json_ld().await?));
        Ok(view("posts::json-ld", data! {})
            .with_html("json", Html::raw(json))
            .render()?
            .into_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_json_matches_php_flags() {
        let value = json!({ "name": "Roundly & Co </script> 'x' \"y\" a/b č\n\u{1}" });
        assert_eq!(
            script_json(&value),
            // PHP's json_encode with the view's HEX_TAG | HEX_AMP | HEX_APOS | HEX_QUOT |
            // UNESCAPED_SLASHES | UNESCAPED_UNICODE flags.
            r#"{"name":"Roundly \u0026 Co \u003C/script\u003E \u0027x\u0027 \u0022y\u0022 a/b č\n\u0001"}"#
        );
    }
}
