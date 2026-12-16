use laravel::db::{Condition, col};
use laravel::model::{BelongsToMany, Changes, Draft, Faker, Hooks, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;
use sluggable_for_rust_laravel::{SlugOptions, Sluggable};

use crate::error::PostsError;
use crate::keys::PostId;
use crate::models::{Post, PostTag};
use crate::translations::{Translatable, Translations};

/// A post tag (`post_tags`): a per-locale name and slug.
///
/// Soft-deleted like the PHP twin's: `Tag::query()` sees every row; filter with [`Tag::kept`].
/// Stored under the morph name `post_tag`.
#[model(hooks, table = "post_tags", morph = "post_tag")]
#[derive(Deserialize, PartialEq)]
pub struct Tag {
    /// The key.
    pub id: PostId,
    /// The name per locale.
    pub name: Translations,
    /// The slug per locale.
    pub slug: Translations,
    /// When it was created.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was deleted (soft).
    pub deleted_at: Option<Timestamp>,

    /// Its posts.
    #[belongs_to_many(foreign_join_key = "tag_id", related_join_key = "post_id")]
    #[serde(skip)]
    pub posts: BelongsToMany<Post, PostTag>,
}

impl Hooks for Tag {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        sluggable_for_rust_laravel::creating(draft).await
    }

    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        sluggable_for_rust_laravel::updating(self, changes).await
    }
}

/// Soft-deleted (PHP `SoftDeletes`): the sluggable crate and the companions that require
/// [`SoftDeletable`](package_toolkit_for_rust_laravel::database::SoftDeletable) hide a trashed row
/// where PHP's scope would.
impl package_toolkit_for_rust_laravel::database::SoftDeletable for Tag {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

impl Sluggable for Tag {
    fn slug_options() -> SlugOptions<Self> {
        SlugOptions::new([crate::slugs::definition(Self::slug, Self::name, Self::deleted_at).route_key(true)])
    }
}

impl Translatable for Tag {
    const TRANSLATABLE: &'static [&'static str] = &["name", "slug"];

    fn translation_column(&self, key: &str) -> Option<&Translations> {
        match key {
            "name" => Some(&self.name),
            "slug" => Some(&self.slug),
            _ => None,
        }
    }

    fn translation_column_mut(&mut self, key: &str) -> Option<&mut Translations> {
        match key {
            "name" => Some(&mut self.name),
            "slug" => Some(&mut self.slug),
            _ => None,
        }
    }
}

impl Tag {
    /// Live rows: `deleted_at IS NULL`.
    #[must_use]
    pub fn kept() -> Condition {
        col("post_tags.deleted_at").is_null()
    }

    /// Deletes it softly (PHP's `delete()`): it keeps its row, slug and relations, and every
    /// package read skips it.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn trash(&mut self) -> Result<(), PostsError> {
        let now = crate::actions::now();
        laravel::model::update!(self { deleted_at: Some(now) }).await?;
        Ok(())
    }

    /// Brings a soft-deleted one back (PHP's `restore()`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn restore(&mut self) -> Result<(), PostsError> {
        laravel::model::update!(self { deleted_at: None }).await?;
        Ok(())
    }

    /// Deleted rows only.
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("post_tags.deleted_at").is_not_null()
    }

    /// Tags whose name in `locale` is exactly `name` (case-sensitive, as PHP's JSON path match).
    #[must_use]
    pub fn named(name: &str, locale: &str) -> Condition {
        Self::name.path(locale).eq(name.to_owned())
    }

    /// The name in the current locale, with fallback.
    #[must_use]
    pub fn translated_name(&self) -> String {
        self.translate("name")
    }

    /// Its live posts, by key.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn live_posts(&self) -> Result<Vec<Post>, PostsError> {
        Ok(self
            .posts()
            .query()
            .filter(Post::kept())
            .order_by(Post::id.asc())
            .get()
            .await?)
    }
}

/// Builds tags: an English one-word name (the PHP `TagFactory`).
#[factory(Tag)]
pub struct TagFactory;

impl TagFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Tag> {
        let name = fake.unique().word();
        create!(Tag {
            name: Some(crate::translations::locale_map([("en", name.as_str())])),
        })
    }
}
