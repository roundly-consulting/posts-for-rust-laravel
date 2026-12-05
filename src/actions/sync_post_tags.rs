use laravel::model::create;
use package_toolkit_for_rust_laravel::locale;

use crate::data::TagInput;
use crate::error::PostsError;
use crate::keys::PostId;
use crate::models::{Post, Tag};

/// Syncs a post's tags (the PHP `SyncPostTagsAction`): a [`Tag`] is used as is; a name is matched
/// exactly against the live tags' names in the current locale and created when no tag has it.
/// Tags not listed are detached.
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
        let locale = locale::current();
        let mut ids: Vec<PostId> = Vec::new();
        for tag in tags {
            let id = match tag {
                TagInput::Tag(tag) => tag.id,
                TagInput::Name(name) => {
                    let existing = Tag::query()
                        .filter(Tag::named(&name, &locale) & Tag::kept())
                        .order_by(Tag::id.asc())
                        .first()
                        .await?;
                    if let Some(tag) = existing {
                        tag.id
                    } else {
                        let names = crate::translations::locale_map([(locale.as_str(), name.as_str())]);
                        super::slugged::<Tag, _, _, _>(|| {
                            let names = names.clone();
                            async move { create!(Tag { name: Some(names) }).await }
                        })
                        .await?
                        .id
                    }
                }
            };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        post.tags().sync(ids).await?;
        Ok(post.clone())
    }
}
