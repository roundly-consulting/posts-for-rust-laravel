use laravel::db::{Condition, col};
use laravel::model::{
    BelongsToMany, Changes, Draft, Faker, Hooks, IntoCreate, Relation, create, factory, join_row, model,
};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use serde::Deserialize;
use sluggable_for_rust_laravel::{ModelSlugs, SlugOptions, Sluggable};

use crate::config::PostsConfig;
use crate::data::{SeoBag, SeoData};
use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::keys::{self, AuthorId, PostId};
use crate::models::{Category, Tag};
use crate::translations::{Translatable, Translations};

/// A `category_post` row: when a post was put in a category.
#[join_row(table = "category_post")]
#[derive(PartialEq, Deserialize)]
pub struct CategoryPost {
    /// When the post was put in the category.
    pub created_at: Option<Timestamp>,
    /// When the row last changed.
    pub updated_at: Option<Timestamp>,
}

/// A `post_tag` row: when a post was tagged.
#[join_row(table = "post_tag")]
#[derive(PartialEq, Deserialize)]
pub struct PostTag {
    /// When the post was tagged.
    pub created_at: Option<Timestamp>,
    /// When the row last changed.
    pub updated_at: Option<Timestamp>,
}

/// A blog post (`posts`): a publishing status and date, per-locale title, slug, perex, content
/// and meta fields, a non-translatable SEO bag, and an optional author (any host model).
///
/// Posts are soft-deleted, like the PHP twin's. Laravel Rust has no global scopes, so
/// `Post::query()` sees every row, trashed ones included: filter with [`Post::kept`] (the PHP
/// default) or [`Post::only_trashed`]. The package's own reads (the API's `query()`,
/// `published()`, `find_by_slug()`, the taxonomy filters and the listeners) always apply
/// [`Post::kept`]. [`Post::trash`] is PHP's `delete()`; the generated `delete()` removes the row for
/// good (PHP's `forceDelete()`).
///
/// Write lifecycle changes through the API (`posts().await?.publish(&post, None)`, or
/// [`Post::publish`]): they are decided against the stored status under a row lock and fire the
/// events. Stored under the morph name `post`: likes, reports and media rows point at it with it.
#[model(hooks, table = "posts", morph = "post")]
#[derive(Deserialize, PartialEq)]
pub struct Post {
    /// The key.
    pub id: PostId,
    /// Where it is in its lifecycle.
    #[default]
    pub status: PostStatus,
    /// When it goes (or went) live.
    pub published_at: Option<Timestamp>,
    /// The title per locale.
    pub title: Translations,
    /// The slug per locale.
    pub slug: Translations,
    /// The teaser per locale.
    pub perex: Translations,
    /// The body HTML per locale, stored and rendered as written.
    pub content: Translations,
    /// The meta title per locale.
    pub meta_title: Translations,
    /// The meta description per locale.
    pub meta_description: Translations,
    /// The non-translatable SEO fields.
    pub seo: Option<SeoBag>,
    /// The author's morph name.
    pub author_type: Option<String>,
    /// The author's key.
    pub author_id: Option<AuthorId>,
    /// When it was created.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was deleted (soft).
    pub deleted_at: Option<Timestamp>,

    /// Its categories.
    #[belongs_to_many(foreign_join_key = "post_id", related_join_key = "category_id")]
    #[serde(skip)]
    pub categories: BelongsToMany<Category, CategoryPost>,
    /// Its tags.
    #[belongs_to_many(foreign_join_key = "post_id", related_join_key = "tag_id")]
    #[serde(skip)]
    pub tags: BelongsToMany<Tag, PostTag>,
}

impl Hooks for Post {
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
impl package_toolkit_for_rust_laravel::database::SoftDeletable for Post {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

impl Sluggable for Post {
    fn slug_options() -> SlugOptions<Self> {
        let settings = PostsConfig::current();
        let source = match settings.slug_source().unwrap_or("title") {
            "perex" => Self::perex,
            "content" => Self::content,
            "meta_title" => Self::meta_title,
            "meta_description" => Self::meta_description,
            _ => Self::title,
        };
        let lock = settings.slugs_lock_when_published;
        SlugOptions::new([crate::slugs::definition(Self::slug, source, Self::deleted_at)
            .keep_history(settings.slug_history)
            .lock_when(move |row| lock && row.get(Self::status) == Some(&PostStatus::Published))
            .route_key(settings.slugs_route_binding)])
    }
}

impl Translatable for Post {
    const TRANSLATABLE: &'static [&'static str] =
        &["title", "slug", "perex", "content", "meta_title", "meta_description"];

    fn translation_column(&self, key: &str) -> Option<&Translations> {
        match key {
            "title" => Some(&self.title),
            "slug" => Some(&self.slug),
            "perex" => Some(&self.perex),
            "content" => Some(&self.content),
            "meta_title" => Some(&self.meta_title),
            "meta_description" => Some(&self.meta_description),
            _ => None,
        }
    }

    fn translation_column_mut(&mut self, key: &str) -> Option<&mut Translations> {
        match key {
            "title" => Some(&mut self.title),
            "slug" => Some(&mut self.slug),
            "perex" => Some(&mut self.perex),
            "content" => Some(&mut self.content),
            "meta_title" => Some(&mut self.meta_title),
            "meta_description" => Some(&mut self.meta_description),
            _ => None,
        }
    }
}

/// The posts query filters (the PHP scopes) and the post's own readers.
impl Post {
    /// Live rows: `deleted_at IS NULL` (the PHP `SoftDeletes` scope).
    #[must_use]
    pub fn kept() -> Condition {
        col("posts.deleted_at").is_null()
    }

    /// Deleted rows only (the PHP `onlyTrashed()`).
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("posts.deleted_at").is_not_null()
    }

    /// Published posts whose publish date has passed (the PHP `published` scope).
    #[must_use]
    pub fn published() -> Condition {
        Self::status.eq(PostStatus::Published) & Self::published_at.le(Some(crate::actions::now()))
    }

    /// Drafts.
    #[must_use]
    pub fn drafts() -> Condition {
        Self::status.eq(PostStatus::Draft)
    }

    /// Posts waiting to go live: scheduled, or published with a future date.
    #[must_use]
    pub fn scheduled() -> Condition {
        Self::status.eq(PostStatus::Scheduled)
            | (Self::status.eq(PostStatus::Published) & Self::published_at.gt(Some(crate::actions::now())))
    }

    /// Archived posts.
    #[must_use]
    pub fn archived() -> Condition {
        Self::status.eq(PostStatus::Archived)
    }

    /// Posts written by `author`.
    ///
    /// # Errors
    ///
    /// [`PostsError::UnsupportedKey`] for a key that doesn't fit the author key type.
    pub fn by(author: &ModelRef) -> Result<Condition, PostsError> {
        let id = keys::author_id(author)?;
        Ok(Self::author_type.eq(Some(author.kind.clone())) & Self::author_id.eq(Some(id)))
    }

    /// Posts in `category` (a live one), matched by its key.
    #[must_use]
    pub fn in_category(category: &Category) -> Condition {
        Self::categories.exists_where(Category::id.eq(category.id) & Category::kept())
    }

    /// Posts in the categories a slug names, at its best locale along sluggable's chain: the
    /// current locale's matches, else the fallback's, else the next locale's (the level `{category}`
    /// binding prefers), never a category that only uses the same slug in a later locale.
    ///
    /// The levels are resolved when the condition is built.
    ///
    /// # Errors
    ///
    /// A failing query or an invalid slug definition.
    pub async fn in_category_slug(slug: &str) -> Result<Condition, PostsError> {
        let ids = best_slug_level::<Category>(slug, Category::kept()).await?;
        Ok(Self::categories.exists_where(Category::id.is_in(ids) & Category::kept()))
    }

    /// Posts carrying `tag` (a live one), matched by its key.
    #[must_use]
    pub fn with_tag(tag: &Tag) -> Condition {
        Self::tags.exists_where(Tag::id.eq(tag.id) & Tag::kept())
    }

    /// Posts carrying the tags a slug names, at its best locale along the chain (see
    /// [`in_category_slug`](Self::in_category_slug)).
    ///
    /// # Errors
    ///
    /// A failing query or an invalid slug definition.
    pub async fn with_tag_slug(slug: &str) -> Result<Condition, PostsError> {
        let ids = best_slug_level::<Tag>(slug, Tag::kept()).await?;
        Ok(Self::tags.exists_where(Tag::id.is_in(ids) & Tag::kept()))
    }

    /// Whether it was deleted (soft).
    #[must_use]
    pub fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Whether it has been stored.
    #[must_use]
    pub fn exists(&self) -> bool {
        self.id != crate::keys::unsaved_id()
    }

    /// The author, if it has one.
    #[must_use]
    pub fn author(&self) -> Option<ModelRef> {
        let kind = self.author_type.clone()?;
        let id = self.author_id?;
        Some(ModelRef::new(kind, RefKey::from(id)))
    }

    /// This post as a host-model reference (`post`, its key): what likes, reports and the media
    /// library store.
    #[must_use]
    pub fn model_ref(&self) -> ModelRef {
        ModelRef::new(<Self as laravel::model::Model>::META.morph, RefKey::from(self.id))
    }

    /// The title in the current locale, with fallback (PHP's `$post->title`).
    #[must_use]
    pub fn translated_title(&self) -> String {
        self.translate("title")
    }

    /// The slug in the current locale, with fallback (PHP's `$post->slug`).
    #[must_use]
    pub fn current_slug(&self) -> String {
        self.translate("slug")
    }

    /// The slug a route to this post uses: the current locale's slug with route binding on (and
    /// a slug present), else the key.
    #[must_use]
    pub fn route_key(&self) -> String {
        let slug = self.current_slug();
        if PostsConfig::current().slugs_route_binding && !slug.is_empty() {
            slug
        } else {
            keys::text(&self.id)
        }
    }

    /// The stored SEO bag (empty when it has none).
    #[must_use]
    pub fn seo_bag(&self) -> SeoBag {
        self.seo.clone().unwrap_or_default()
    }

    /// Stores `data` in memory, as PHP's `setSeo()`: the meta title and description go to the
    /// current locale, the rest replaces the SEO bag. [`PostsApi::seo`](crate::PostsApi::seo)
    /// saves it.
    pub fn set_seo(&mut self, data: &SeoData) -> &mut Self {
        let locale = package_toolkit_for_rust_laravel::locale::current();
        if let Some(title) = &data.meta_title {
            self.set_translation("meta_title", &locale, title);
        }
        if let Some(description) = &data.meta_description {
            self.set_translation("meta_description", &locale, description);
        }
        self.seo = Some(data.to_bag());
        self
    }

    /// Its live categories, by key.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn live_categories(&self) -> Result<Vec<Category>, PostsError> {
        Ok(self
            .categories()
            .query()
            .filter(Category::kept())
            .order_by(Category::id.asc())
            .get()
            .await?)
    }

    /// Its live tags, by key.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn live_tags(&self) -> Result<Vec<Tag>, PostsError> {
        Ok(self
            .tags()
            .query()
            .filter(Tag::kept())
            .order_by(Tag::id.asc())
            .get()
            .await?)
    }

    /// Deletes it softly (PHP's `delete()`): it keeps its row, slugs and relations, and every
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

    /// Brings a soft-deleted post back (PHP's `restore()`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn restore(&mut self) -> Result<(), PostsError> {
        laravel::model::update!(self { deleted_at: None }).await?;
        Ok(())
    }

    /// Publishes it at `at` (now when `None`), through the API so a fake records it; see
    /// [`PostsApi::publish`](crate::PostsApi::publish).
    ///
    /// # Errors
    ///
    /// See [`PostsApi::publish`](crate::PostsApi::publish).
    pub async fn publish(&self, at: Option<Timestamp>) -> Result<Self, PostsError> {
        crate::posts().await?.publish(self, at).await
    }

    /// Schedules it to go live at `at`; see [`PostsApi::schedule`](crate::PostsApi::schedule).
    ///
    /// # Errors
    ///
    /// See [`PostsApi::schedule`](crate::PostsApi::schedule).
    pub async fn schedule(&self, at: Timestamp) -> Result<Self, PostsError> {
        crate::posts().await?.schedule(self, at).await
    }

    /// Archives it; see [`PostsApi::archive`](crate::PostsApi::archive).
    ///
    /// # Errors
    ///
    /// See [`PostsApi::archive`](crate::PostsApi::archive).
    pub async fn archive(&self) -> Result<Self, PostsError> {
        crate::posts().await?.archive(self).await
    }

    /// Moves it back to draft; see [`PostsApi::unpublish`](crate::PostsApi::unpublish).
    ///
    /// # Errors
    ///
    /// See [`PostsApi::unpublish`](crate::PostsApi::unpublish).
    pub async fn unpublish(&self) -> Result<Self, PostsError> {
        crate::posts().await?.unpublish(self).await
    }

    /// Syncs its tags (tags, or names found or created in the current locale); see
    /// [`PostsApi::sync_tags`](crate::PostsApi::sync_tags).
    ///
    /// # Errors
    ///
    /// See [`PostsApi::sync_tags`](crate::PostsApi::sync_tags).
    pub async fn sync_tags(&self, tags: Vec<crate::data::TagInput>) -> Result<Self, PostsError> {
        crate::posts().await?.sync_tags(self, tags).await
    }

    /// Validation for a host form that accepts a slug map (`slug.en`, `slug.sk`, …): the same
    /// uniqueness check generation uses, ignoring `ignore` (the post being edited).
    #[must_use]
    pub fn slug_rule(ignore: Option<&Self>) -> sluggable_for_rust_laravel::UniqueSlug<Self> {
        let rule = sluggable_for_rust_laravel::UniqueSlug::<Self>::new();
        match ignore {
            Some(post) => rule.ignore(post.id),
            None => rule,
        }
    }
}

/// The keys of the rows a slug names at the first locale of the slug chain that has any match
/// (the PHP `whereBestSlugMatch`): rows sharing the slug in a later locale never widen an earlier
/// match, while every row of the winning level is kept (several, with `POSTS_SLUGS_UNIQUE` off).
async fn best_slug_level<M>(slug: &str, kept: Condition) -> Result<Vec<PostId>, PostsError>
where
    M: Sluggable + laravel::model::Model<Key = PostId>,
{
    let slugs = ModelSlugs::<M>::new();
    let definition = slugs.definition(None)?;
    let locales = crate::slugs::locales().await;
    let current = package_toolkit_for_rust_laravel::locale::current();
    for locale in definition.chain(locales.as_ref(), Some(&current)) {
        let level = slugs.where_slug(slug, None, Some(&locale)).await?;
        let ids = package_toolkit_for_rust_laravel::database::query::<M>()
            .filter(level & kept.clone())
            .pluck(M::META.key)
            .await?;
        if !ids.is_empty() {
            return Ok(ids);
        }
    }
    Ok(Vec::new())
}

/// Builds posts: drafts with an English title, perex and body (the PHP `PostFactory`).
#[factory(Post)]
pub struct PostFactory;

impl PostFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Post> {
        let title = fake.sentence();
        create!(Post {
            status: PostStatus::Draft,
            title: Some(crate::translations::locale_map([("en", title.as_str())])),
            perex: Some(crate::translations::locale_map([("en", fake.sentence().as_str())])),
            content: Some(crate::translations::locale_map([("en", fake.paragraph().as_str())])),
            slug: Translations::None,
            meta_title: Translations::None,
            meta_description: Translations::None,
        })
    }

    /// A draft, without a publish date.
    #[must_use]
    pub fn draft(self) -> Self {
        self.state(|post, _| post.status(PostStatus::Draft).published_at(None::<Timestamp>))
    }

    /// Published now.
    #[must_use]
    pub fn published(self) -> Self {
        self.state(|post, _| {
            post.status(PostStatus::Published)
                .published_at(Some(crate::actions::now()))
        })
    }

    /// Scheduled for a day from now.
    #[must_use]
    pub fn scheduled(self) -> Self {
        self.state(|post, _| {
            let tomorrow = crate::actions::now() + std::time::Duration::from_hours(24);
            post.status(PostStatus::Scheduled).published_at(Some(tomorrow))
        })
    }

    /// Archived.
    #[must_use]
    pub fn archived(self) -> Self {
        self.state(|post, _| post.status(PostStatus::Archived))
    }

    /// Written by `author`.
    ///
    /// # Errors
    ///
    /// [`PostsError::UnsupportedKey`] when the reference's key doesn't fit the author key type.
    pub fn for_author(self, author: &ModelRef) -> Result<Self, PostsError> {
        let kind = author.kind.clone();
        let id = keys::author_id(author)?;
        Ok(self.state(move |post, _| post.author_type(Some(kind.clone())).author_id(Some(id))))
    }

    /// With these titles, by locale.
    #[must_use]
    pub fn with_titles<const N: usize>(self, titles: [(&str, &str); N]) -> Self {
        let titles = crate::translations::locale_map(titles);
        self.state(move |post, _| post.title(Some(titles.clone())))
    }
}
