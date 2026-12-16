use std::collections::HashSet;

use laravel::db::{Condition, col};
use laravel::model::{BelongsToMany, Changes, Draft, Faker, Hooks, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;
use sluggable_for_rust_laravel::{SlugOptions, Sluggable};

use crate::error::{PostsError, framework};
use crate::keys::{self, PostId};
use crate::models::{CategoryPost, Post};
use crate::translations::{Translatable, Translations};

/// A post category (`post_categories`): a per-locale name and slug, a position, and a parent,
/// making a tree that never loops: a parent that is the category itself or one of its
/// descendants (trashed ones included) is refused before anything is written.
///
/// Soft-deleted like the PHP twin's: `Category::query()` sees every row; filter with
/// [`Category::kept`]. Stored under the morph name `post_category`.
#[model(hooks, table = "post_categories", morph = "post_category")]
#[derive(Deserialize, PartialEq)]
pub struct Category {
    /// The key.
    pub id: PostId,
    /// The parent category.
    pub parent_id: Option<PostId>,
    /// The name per locale.
    pub name: Translations,
    /// The slug per locale.
    pub slug: Translations,
    /// The order among siblings.
    #[default]
    pub position: i64,
    /// When it was created.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was deleted (soft).
    pub deleted_at: Option<Timestamp>,

    /// Its posts.
    #[belongs_to_many(foreign_join_key = "category_id", related_join_key = "post_id")]
    #[serde(skip)]
    pub posts: BelongsToMany<Post, CategoryPost>,
}

impl Hooks for Category {
    async fn creating(draft: &mut Draft<Self>) -> laravel::Result<()> {
        if let Some(Some(parent)) = draft.get(Self::parent_id).copied() {
            let own = draft.get(Self::id).copied();
            guard_against_cycle(own.as_ref(), &parent).await.map_err(framework)?;
        }
        sluggable_for_rust_laravel::creating(draft).await
    }

    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        if changes.has(Self::parent_id)
            && let Some(parent) = *changes.new(Self::parent_id)
        {
            guard_against_cycle(Some(&self.id), &parent).await.map_err(framework)?;
        }
        sluggable_for_rust_laravel::updating(self, changes).await
    }
}

/// Walks up from the new parent, trashed rows included (a restore would close the loop): a
/// cycle exists when the walk reaches the category, or a category it has already passed.
async fn guard_against_cycle(own: Option<&PostId>, parent: &PostId) -> Result<(), PostsError> {
    let would_cycle = || PostsError::CategoryCycle {
        category: own.map_or_else(|| "?".to_owned(), keys::text),
        parent: keys::text(parent),
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut current = Some(*parent);
    while let Some(key) = current {
        if own == Some(&key) || !seen.insert(keys::text(&key)) {
            return Err(would_cycle());
        }
        // A locking read: a concurrent move of a category on the walk is waited for and seen, so
        // "A under B" and "B under A" can't both pass. The locks hold until the write commits when
        // it runs in a transaction (wrap concurrent moves in one; PostgreSQL and MySQL).
        current = Category::query()
            .filter(Category::id.eq(key))
            .lock_for_update()
            .pluck(Category::parent_id)
            .await?
            .into_iter()
            .next()
            .flatten();
    }
    Ok(())
}

/// Soft-deleted (PHP `SoftDeletes`): the sluggable crate and the companions that require
/// [`SoftDeletable`](package_toolkit_for_rust_laravel::database::SoftDeletable) hide a trashed row
/// where PHP's scope would.
impl package_toolkit_for_rust_laravel::database::SoftDeletable for Category {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

impl Sluggable for Category {
    fn slug_options() -> SlugOptions<Self> {
        SlugOptions::new([crate::slugs::definition(Self::slug, Self::name, Self::deleted_at).route_key(true)])
    }
}

impl Translatable for Category {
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

impl Category {
    /// Live rows: `deleted_at IS NULL`.
    #[must_use]
    pub fn kept() -> Condition {
        col("post_categories.deleted_at").is_null()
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
        col("post_categories.deleted_at").is_not_null()
    }

    /// The name in the current locale, with fallback.
    #[must_use]
    pub fn translated_name(&self) -> String {
        self.translate("name")
    }

    /// The parent, when it is live.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn parent(&self) -> Result<Option<Self>, PostsError> {
        match &self.parent_id {
            Some(parent) => Ok(Self::query()
                .filter(Self::id.eq(*parent) & Self::kept())
                .first()
                .await?),
            None => Ok(None),
        }
    }

    /// The live children, by position then key.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn children(&self) -> Result<Vec<Self>, PostsError> {
        Ok(Self::query()
            .filter(Self::parent_id.eq(Some(self.id)) & Self::kept())
            .order_by(Self::position.asc())
            .order_by(Self::id.asc())
            .get()
            .await?)
    }

    /// The chain of live parents, nearest first. Stops at a category it has already seen, so a
    /// cycle written past the model still ends.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn ancestors(&self) -> Result<Vec<Self>, PostsError> {
        let mut seen = HashSet::from([keys::text(&self.id)]);
        let mut ancestors = Vec::new();
        let mut parent = self.parent().await?;
        while let Some(category) = parent {
            if !seen.insert(keys::text(&category.id)) {
                break;
            }
            parent = category.parent().await?;
            ancestors.push(category);
        }
        Ok(ancestors)
    }

    /// Every live category below this one, depth first. Each is listed once and the walk never
    /// comes back up to this category, so a cycle written past the model still ends.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn descendants(&self) -> Result<Vec<Self>, PostsError> {
        let mut seen = HashSet::from([keys::text(&self.id)]);
        let mut descendants = Vec::new();
        // An explicit stack instead of recursion: async recursion needs boxing.
        let mut stack: Vec<std::vec::IntoIter<Self>> = vec![self.children().await?.into_iter()];
        while let Some(level) = stack.last_mut() {
            let Some(child) = level.next() else {
                stack.pop();
                continue;
            };
            if !seen.insert(keys::text(&child.id)) {
                continue;
            }
            let children = child.children().await?;
            descendants.push(child);
            stack.push(children.into_iter());
        }
        Ok(descendants)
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

/// Builds categories: an English two-word name, position 0 (the PHP `CategoryFactory`).
#[factory(Category)]
pub struct CategoryFactory;

impl CategoryFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Category> {
        let name = fake.words(2);
        create!(Category {
            name: Some(crate::translations::locale_map([("en", name.as_str())])),
            position: 0,
        })
    }

    /// A child of `parent`.
    #[must_use]
    pub fn child_of(self, parent: &Category) -> Self {
        let parent = parent.id;
        self.state(move |category, _| category.parent_id(Some(parent)))
    }
}
