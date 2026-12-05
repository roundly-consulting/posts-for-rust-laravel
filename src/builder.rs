use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::{CreatePost, CreatePostTranslation, SeoData, TagInput};
use crate::error::PostsError;
use crate::models::Post;

/// A post being written (the PHP `PendingPost`, from [`PostsApi::draft`](crate::PostsApi::draft)):
/// collect per-locale fields, the author, tags and SEO, then finish with [`save`](Self::save)
/// (a draft), [`publish`](Self::publish) or [`schedule`](Self::schedule).
///
/// Every terminal goes through the API (create, then sync the tags, then publish or schedule), so
/// a fake records each step and nothing is written.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PendingPost {
    translations: Vec<CreatePostTranslation>,
    author: Option<ModelRef>,
    tags: Vec<TagInput>,
    seo: Option<SeoData>,
}

impl PendingPost {
    /// An empty post.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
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
        let api = crate::posts().await?;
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
        let post = Box::pin(self.save()).await?;
        crate::posts().await?.publish(&post, at).await
    }

    /// Saves the post and schedules it to go live at `at`.
    ///
    /// # Errors
    ///
    /// See [`save`](Self::save) and [`PostsApi::schedule`](crate::PostsApi::schedule).
    pub async fn schedule(self, at: Timestamp) -> Result<Post, PostsError> {
        let post = Box::pin(self.save()).await?;
        crate::posts().await?.schedule(&post, at).await
    }
}
