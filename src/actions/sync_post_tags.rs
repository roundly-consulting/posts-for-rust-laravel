use laravel::model::create;
use package_toolkit_for_rust_laravel::locale;

use crate::data::TagInput;
use crate::error::PostsError;
use crate::keys::PostId;
use crate::models::{Post, Tag};

/// Syncs a post's tags (the PHP `SyncPostTagsAction`): a [`Tag`] is used as is; a name is matched
/// exactly against the live tags' names in the current locale and created when no tag has it.
/// Tags not listed are detached. An unsaved post is stored first, as the other writes store it.
///
/// Two syncs creating the same new name at once share one tag: the one that loses the slug race
/// reads the winner's tag instead of creating a second one with the next suffix.
#[derive(Debug, Clone, Copy, Default)]
pub struct SyncPostTags;

impl SyncPostTags {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Syncs `post`'s tags to `tags`; the post.
    ///
    /// # Errors
    ///
    /// A slug or database error.
    pub async fn execute(&self, post: &Post, tags: Vec<TagInput>) -> Result<Post, PostsError> {
        let post = if post.exists() {
            post.clone()
        } else {
            super::persist(post).await?
        };
        let locale = locale::current();
        let mut ids: Vec<PostId> = Vec::new();
        for tag in tags {
            let id = match tag {
                TagInput::Tag(tag) => tag.id,
                TagInput::Name(name) => {
                    if let Some(id) = named(&name, &locale, false).await? {
                        id
                    } else {
                        find_or_create(&name, &locale).await?
                    }
                }
            };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        post.tags().sync(ids).await?;
        Ok(post)
    }
}

/// The oldest live tag named `name` in `locale`; `locking` reads past a MySQL snapshot to the row
/// a concurrent sync just committed.
async fn named(name: &str, locale: &str, locking: bool) -> Result<Option<PostId>, PostsError> {
    let query = Tag::query()
        .filter(Tag::named(name, locale) & Tag::kept())
        .order_by(Tag::id.asc());
    let query = if locking { query.lock_for_update() } else { query };
    Ok(query.first().await?.map(|tag| tag.id))
}

/// Creates the tag. When the first insert loses a slug race (a concurrent sync created the same
/// name), the winner's tag is used; only a different name holding the slug gets the next suffix.
async fn find_or_create(name: &str, locale: &str) -> Result<PostId, PostsError> {
    let names = crate::translations::locale_map([(locale, name)]);
    let first = {
        let names = names.clone();
        laravel::db::transaction(async move |_tx| create!(Tag { name: Some(names) }).await).await
    };
    match first {
        Ok(tag) => return Ok(tag.id),
        Err(error) if !laravel::db::is_unique_violation(&error) => return Err(PostsError::lift(error)),
        Err(_) => {}
    }
    if let Some(id) = named(name, locale, true).await? {
        return Ok(id);
    }
    Ok(super::slugged::<Tag, _, _, _>(|| {
        let names = names.clone();
        async move { create!(Tag { name: Some(names) }).await }
    })
    .await?
    .id)
}
