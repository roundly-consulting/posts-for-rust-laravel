//! The API's input and output structs (the PHP twin's DTOs).

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::{Deserialize, Deserializer, Serialize};

use crate::enums::PostStatus;
use crate::models::Tag;

/// One locale's fields of a new post (the PHP `CreatePostTranslationData`). A `None` field is
/// left unset; an explicit `slug` is normalised and made unique, else one is generated.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CreatePostTranslation {
    /// The locale.
    pub locale: String,
    /// The title.
    pub title: Option<String>,
    /// A manual slug.
    pub slug: Option<String>,
    /// The teaser.
    pub perex: Option<String>,
    /// The body HTML, stored and rendered as written: sanitise untrusted input first.
    pub content: Option<String>,
    /// The meta title.
    pub meta_title: Option<String>,
    /// The meta description.
    pub meta_description: Option<String>,
}

impl CreatePostTranslation {
    /// The fields of `locale`, all unset.
    #[must_use]
    pub fn new(locale: impl Into<String>) -> Self {
        Self {
            locale: locale.into(),
            ..Self::default()
        }
    }

    /// With a title.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// With a manual slug.
    #[must_use]
    pub fn slug(mut self, slug: impl Into<String>) -> Self {
        self.slug = Some(slug.into());
        self
    }

    /// With a teaser.
    #[must_use]
    pub fn perex(mut self, perex: impl Into<String>) -> Self {
        self.perex = Some(perex.into());
        self
    }

    /// With a body.
    #[must_use]
    pub fn content(mut self, content: impl Into<String>) -> Self {
        self.content = Some(content.into());
        self
    }

    /// With a meta title.
    #[must_use]
    pub fn meta_title(mut self, meta_title: impl Into<String>) -> Self {
        self.meta_title = Some(meta_title.into());
        self
    }

    /// With a meta description.
    #[must_use]
    pub fn meta_description(mut self, meta_description: impl Into<String>) -> Self {
        self.meta_description = Some(meta_description.into());
        self
    }
}

/// A new post (the PHP `CreatePostData`): its translations, status, publish date, author and SEO
/// fields. A published post without a date is dated now; a scheduled one must have a date.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CreatePost {
    /// The per-locale fields.
    pub translations: Vec<CreatePostTranslation>,
    /// The status it is created in.
    pub status: PostStatus,
    /// When it goes live.
    pub published_at: Option<Timestamp>,
    /// The author.
    pub author: Option<ModelRef>,
    /// The SEO fields; the meta title and description land on the current locale, and an explicit
    /// per-locale value from the translations wins over them.
    pub seo: Option<SeoData>,
}

impl CreatePost {
    /// A draft with `translations`.
    #[must_use]
    pub fn new(translations: impl IntoIterator<Item = CreatePostTranslation>) -> Self {
        Self {
            translations: translations.into_iter().collect(),
            ..Self::default()
        }
    }

    /// In `status`.
    #[must_use]
    pub const fn status(mut self, status: PostStatus) -> Self {
        self.status = status;
        self
    }

    /// Going live at `at`.
    #[must_use]
    pub const fn published_at(mut self, at: Timestamp) -> Self {
        self.published_at = Some(at);
        self
    }

    /// Written by `author`.
    #[must_use]
    pub fn author(mut self, author: ModelRef) -> Self {
        self.author = Some(author);
        self
    }

    /// With SEO fields.
    #[must_use]
    pub fn seo(mut self, seo: SeoData) -> Self {
        self.seo = Some(seo);
        self
    }
}

/// A post's SEO fields (the PHP `SeoData`), resolved by [`Post::seo`](crate::Post::seo) or given
/// to [`PostsApi::seo`](crate::PostsApi::seo). It serializes with the PHP twin's camelCase keys.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeoData {
    /// The `<title>` (stored per locale as `meta_title`).
    pub meta_title: Option<String>,
    /// The meta description (stored per locale as `meta_description`).
    pub meta_description: Option<String>,
    /// The canonical URL.
    pub canonical: Option<String>,
    /// `og:title`.
    pub og_title: Option<String>,
    /// `og:description`.
    pub og_description: Option<String>,
    /// `og:image`.
    pub og_image: Option<String>,
    /// `og:type`.
    pub og_type: Option<String>,
    /// `twitter:card`.
    pub twitter_card: Option<String>,
    /// `twitter:site`.
    pub twitter_site: Option<String>,
    /// `twitter:creator`.
    pub twitter_creator: Option<String>,
    /// The robots directive.
    pub robots: Option<String>,
    /// `og:site_name`.
    pub og_site_name: Option<String>,
}

impl SeoData {
    /// The fields from a stored bag (the PHP `fromBag`), with the meta title and description
    /// given separately: an empty value reads as unset.
    #[must_use]
    pub fn from_bag(bag: &SeoBag, meta_title: Option<String>, meta_description: Option<String>) -> Self {
        let value = |field: &Option<String>| field.clone().filter(|value| !value.is_empty());
        Self {
            meta_title,
            meta_description,
            canonical: value(&bag.canonical),
            og_title: value(&bag.og_title),
            og_description: value(&bag.og_description),
            og_image: value(&bag.og_image),
            og_type: value(&bag.og_type),
            twitter_card: value(&bag.twitter_card),
            twitter_site: value(&bag.twitter_site),
            twitter_creator: value(&bag.twitter_creator),
            robots: value(&bag.robots),
            og_site_name: value(&bag.og_site_name),
        }
    }

    /// The non-translatable fields, as the post's `seo` column stores them (the PHP `toBag`).
    #[must_use]
    pub fn to_bag(&self) -> SeoBag {
        SeoBag {
            canonical: self.canonical.clone(),
            og_title: self.og_title.clone(),
            og_description: self.og_description.clone(),
            og_image: self.og_image.clone(),
            og_type: self.og_type.clone(),
            twitter_card: self.twitter_card.clone(),
            twitter_site: self.twitter_site.clone(),
            twitter_creator: self.twitter_creator.clone(),
            robots: self.robots.clone(),
            og_site_name: self.og_site_name.clone(),
        }
    }
}

/// The post's stored `seo` column: the non-translatable SEO fields, every key written (`null`
/// when unset), in the PHP twin's order. A value that isn't a string reads as unset, and a column
/// that isn't a JSON object (`"x"`, `5`, `[]`) reads as an empty bag, as PHP reads it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, laravel::db::Json)]
pub struct SeoBag {
    /// The canonical URL.
    pub canonical: Option<String>,
    /// `og:title`.
    pub og_title: Option<String>,
    /// `og:description`.
    pub og_description: Option<String>,
    /// `og:image`.
    pub og_image: Option<String>,
    /// `og:type`.
    pub og_type: Option<String>,
    /// `twitter:card`.
    pub twitter_card: Option<String>,
    /// `twitter:site`.
    pub twitter_site: Option<String>,
    /// `twitter:creator`.
    pub twitter_creator: Option<String>,
    /// The robots directive.
    pub robots: Option<String>,
    /// `og:site_name`.
    pub og_site_name: Option<String>,
}

/// The bag's fields, read from a JSON object.
#[derive(Deserialize)]
struct StoredSeoBag {
    #[serde(default, deserialize_with = "text")]
    canonical: Option<String>,
    #[serde(default, deserialize_with = "text")]
    og_title: Option<String>,
    #[serde(default, deserialize_with = "text")]
    og_description: Option<String>,
    #[serde(default, deserialize_with = "text")]
    og_image: Option<String>,
    #[serde(default, deserialize_with = "text")]
    og_type: Option<String>,
    #[serde(default, deserialize_with = "text")]
    twitter_card: Option<String>,
    #[serde(default, deserialize_with = "text")]
    twitter_site: Option<String>,
    #[serde(default, deserialize_with = "text")]
    twitter_creator: Option<String>,
    #[serde(default, deserialize_with = "text")]
    robots: Option<String>,
    #[serde(default, deserialize_with = "text")]
    og_site_name: Option<String>,
}

impl<'de> Deserialize<'de> for SeoBag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        if !value.is_object() {
            return Ok(Self::default());
        }
        let stored = StoredSeoBag::deserialize(value).map_err(serde::de::Error::custom)?;
        Ok(Self {
            canonical: stored.canonical,
            og_title: stored.og_title,
            og_description: stored.og_description,
            og_image: stored.og_image,
            og_type: stored.og_type,
            twitter_card: stored.twitter_card,
            twitter_site: stored.twitter_site,
            twitter_creator: stored.twitter_creator,
            robots: stored.robots,
            og_site_name: stored.og_site_name,
        })
    }
}

/// A string, or `None` for any other JSON value (the PHP `stringOrNull`).
fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(value) => Some(value),
        _ => None,
    })
}

/// A tag to sync: a [`Tag`], or a name found (exactly, in the current locale) or created.
#[derive(Debug, Clone, PartialEq)]
pub enum TagInput {
    /// An existing tag, used as is.
    Tag(Box<Tag>),
    /// A name in the current locale.
    Name(String),
}

impl TagInput {
    /// The name the fake compares: a tag's current-locale name, or the name itself.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Tag(tag) => tag.translated_name(),
            Self::Name(name) => name.clone(),
        }
    }
}

impl From<Tag> for TagInput {
    fn from(tag: Tag) -> Self {
        Self::Tag(Box::new(tag))
    }
}

impl From<&Tag> for TagInput {
    fn from(tag: &Tag) -> Self {
        Self::Tag(Box::new(tag.clone()))
    }
}

impl From<&str> for TagInput {
    fn from(name: &str) -> Self {
        Self::Name(name.to_owned())
    }
}

impl From<String> for TagInput {
    fn from(name: String) -> Self {
        Self::Name(name)
    }
}
