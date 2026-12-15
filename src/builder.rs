use std::sync::Arc;

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::contract::PostsApi;

use crate::data::{CreatePost, CreatePostTranslation, SeoData, TagInput};
use crate::error::PostsError;
use crate::models::Post;

/// A post being written (the PHP `PendingPost`, from [`PostsApi::draft`](crate::PostsApi::draft)):
/// collect per-locale fields, the author, tags and SEO, then finish with [`save`](Self::save)
/// (a draft), [`publish`](Self::publish) or [`schedule`](Self::schedule).
///
/// Every terminal goes through the API it came from (create, then sync the tags, then publish or
/// schedule; [`posts()`](crate::posts) for a builder made with [`new`](Self::new)), so a fake
/// records each step and nothing is written.
#[derive(Clone, Default)]
pub struct PendingPost {
    api: Option<Arc<dyn PostsApi>>,
    translations: Vec<CreatePostTranslation>,
    author: Option<ModelRef>,
    tags: Vec<TagInput>,
    seo: Option<SeoData>,
}

impl std::fmt::Debug for PendingPost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingPost")
            .field("translations", &self.translations)
            .field("author", &self.author)
            .field("tags", &self.tags)
            .field("seo", &self.seo)
            .finish_non_exhaustive()
    }
}

/// Two builders are equal when they would write the same post, whichever API runs them.
impl PartialEq for PendingPost {
    fn eq(&self, other: &Self) -> bool {
        self.translations == other.translations
            && self.author == other.author
            && self.tags == other.tags
            && self.seo == other.seo
    }
}

impl PendingPost {
    /// An empty post, written through [`posts()`](crate::posts).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty post, written through `api` (the PHP `new PendingPost($manager)`): what an
    /// implementation's [`PostsApi::draft`] returns so the builder runs against it.
    #[must_use]
    pub fn via(api: Arc<dyn PostsApi>) -> Self {
        Self {
            api: Some(api),
            ..Self::default()
        }
    }

    async fn api(&self) -> Result<Arc<dyn PostsApi>, PostsError> {
        match &self.api {
            Some(api) => Ok(Arc::clone(api)),
            None => Ok(Arc::from(crate::posts().await?)),
        }
    }

    fn locale(&mut self, locale: &str) -> &mut CreatePostTranslation {
        if let Some(index) = self.translations.iter().position(|fields| fields.locale == locale) {
            return &mut self.translations[index];
        }
        self.translations.push(CreatePostTranslation::new(locale));
        let last = self.translations.len() - 1;
        &mut self.translations[last]
    }

    /// The title in `locale`.
    #[must_use]
    pub fn title(mut self, locale: &str, title: impl Into<String>) -> Self {
        self.locale(locale).title = Some(title.into());
        self
    }

    /// A manual slug in `locale`; it is normalised and made unique. Omit it to generate one.
    #[must_use]
    pub fn slug(mut self, locale: &str, slug: impl Into<String>) -> Self {
        self.locale(locale).slug = Some(slug.into());
        self
    }

    /// The teaser in `locale`.
    #[must_use]
    pub fn perex(mut self, locale: &str, perex: impl Into<String>) -> Self {
        self.locale(locale).perex = Some(perex.into());
        self
    }

    /// The body HTML in `locale`, stored and rendered as written: sanitise untrusted input first.
    #[must_use]
    pub fn content(mut self, locale: &str, content: impl Into<String>) -> Self {
        self.locale(locale).content = Some(content.into());
        self
    }

    /// The meta title in `locale`.
    #[must_use]
    pub fn meta_title(mut self, locale: &str, meta_title: impl Into<String>) -> Self {
        self.locale(locale).meta_title = Some(meta_title.into());
        self
    }

    /// The meta description in `locale`.
    #[must_use]
    pub fn meta_description(mut self, locale: &str, meta_description: impl Into<String>) -> Self {
        self.locale(locale).meta_description = Some(meta_description.into());
        self
    }

    /// The author (any host model).
    #[must_use]
    pub fn by(mut self, author: ModelRef) -> Self {
        self.author = Some(author);
        self
    }

    /// Tags to attach: [`Tag`](crate::Tag)s, or names found or created in the current locale.
    #[must_use]
    pub fn tags<T: Into<TagInput>>(mut self, tags: impl IntoIterator<Item = T>) -> Self {
        self.tags.extend(tags.into_iter().map(Into::into));
        self
    }

    /// The SEO fields.
    #[must_use]
    pub fn seo(mut self, seo: SeoData) -> Self {
        self.seo = Some(seo);
        self
    }

    /// The data the builder would create, for a queued job or
    /// [`PostsApi::create`](crate::PostsApi::create).
    #[must_use]
    pub fn data(&self) -> CreatePost {
        CreatePost {
            translations: self.translations.clone(),
            author: self.author.clone(),
            seo: self.seo.clone(),
            ..CreatePost::default()
        }
    }

    /// Saves the post as a draft.
    ///
    /// # Errors
    ///
    /// See [`PostsApi::create`](crate::PostsApi::create) and
    /// [`PostsApi::sync_tags`](crate::PostsApi::sync_tags).
    pub async fn save(self) -> Result<Post, PostsError> {
        let api = self.api().await?;
        let post = api.create(self.data()).await?;
        if self.tags.is_empty() {
            return Ok(post);
        }
        api.sync_tags(&post, self.tags).await
    }

    /// Saves the post and publishes it at `at` (now when `None`).
    ///
    /// # Errors
    ///
    /// See [`save`](Self::save) and [`PostsApi::publish`](crate::PostsApi::publish).
    pub async fn publish(self, at: Option<Timestamp>) -> Result<Post, PostsError> {
        let api = self.api().await?;
        let post = Box::pin(self.save()).await?;
        api.publish(&post, at).await
    }

    /// Saves the post and schedules it to go live at `at`.
    ///
    /// # Errors
    ///
    /// See [`save`](Self::save) and [`PostsApi::schedule`](crate::PostsApi::schedule).
    pub async fn schedule(self, at: Timestamp) -> Result<Post, PostsError> {
        let api = self.api().await?;
        let post = Box::pin(self.save()).await?;
        api.schedule(&post, at).await
    }
}
