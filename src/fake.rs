use std::sync::{Arc, Mutex};

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;

use crate::builder::PendingPost;
use crate::contract::PostsApi;
use crate::data::{CreatePost, SeoData, TagInput};
use crate::error::PostsError;
use crate::manager::PostsManager;
use crate::models::Post;

/// One call the fake recorded: the post it targeted, and the date, SEO data or tags it carried
/// (the PHP `RecordedPostCall`).
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedPostCall {
    /// The post.
    pub post: Post,
    /// The date passed (publish, schedule).
    pub at: Option<Timestamp>,
    /// The SEO data passed.
    pub seo: Option<SeoData>,
    /// The tags passed.
    pub tags: Vec<TagInput>,
}

impl RecordedPostCall {
    fn new(post: &Post) -> Self {
        Self {
            post: post.clone(),
            at: None,
            seo: None,
            tags: Vec::new(),
        }
    }

    /// Whether it targeted `post`: the same stored row, or (unsaved) an identical post.
    #[must_use]
    pub fn targets(&self, post: &Post) -> bool {
        if self.post.exists() && post.exists() {
            return self.post.id == post.id;
        }
        self.post == *post
    }

    fn at_matches(&self, at: Option<Timestamp>) -> bool {
        at.is_none_or(|at| self.at.is_some_and(|recorded| recorded.as_second() == at.as_second()))
    }

    /// Whether the synced tags name exactly `names` (tags by their current-locale name), in any
    /// order.
    fn tagged(&self, names: Option<&[&str]>) -> bool {
        let Some(names) = names else {
            return true;
        };
        let mut synced: Vec<String> = self.tags.iter().map(TagInput::name).collect();
        let mut wanted: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        synced.sort();
        wanted.sort();
        synced == wanted
    }
}

#[derive(Debug, Default)]
struct Recorded {
    created: Vec<CreatePost>,
    published: Vec<RecordedPostCall>,
    scheduled: Vec<RecordedPostCall>,
    archived: Vec<RecordedPostCall>,
    unpublished: Vec<RecordedPostCall>,
    seo: Vec<RecordedPostCall>,
    tagged: Vec<RecordedPostCall>,
    publish_due: usize,
}

/// A test double for the API (the PHP `Posts::fake()`): it records every write instead of running
/// it, whether it comes through the helper, the `draft()` builder, the model's lifecycle methods,
/// the moderation listeners or `posts:publish-scheduled`. Nothing is written and no event fires:
/// `create` returns the unsaved post, the other writes return the post untouched. Reads
/// (`find_by_slug`, `published`, `query`) still hit the database.
///
/// ```ignore
/// let fake = Arc::new(PostsFake::default());
/// app.swap_as(fake.clone() as Arc<dyn PostsApi>);
/// // … run the code under test …
/// fake.assert_published(&post, None);
/// ```
///
/// A clone shares the recordings, so `fake.draft()` records on `fake`.
#[derive(Debug, Default, Clone)]
pub struct PostsFake {
    recorded: Arc<Mutex<Recorded>>,
}

impl PostsFake {
    fn record(&self, write: impl FnOnce(&mut Recorded)) {
        if let Ok(mut recorded) = self.recorded.lock() {
            write(&mut recorded);
        }
    }

    fn read<T>(&self, read: impl FnOnce(&Recorded) -> T) -> T
    where
        T: Default,
    {
        self.recorded
            .lock()
            .map_or_else(|_| T::default(), |recorded| read(&recorded))
    }

    /// The posts created so far, as their data.
    #[must_use]
    pub fn created(&self) -> Vec<CreatePost> {
        self.read(|recorded| recorded.created.clone())
    }

    /// The publish calls so far.
    #[must_use]
    pub fn published(&self) -> Vec<RecordedPostCall> {
        self.read(|recorded| recorded.published.clone())
    }

    /// The schedule calls so far.
    #[must_use]
    pub fn scheduled(&self) -> Vec<RecordedPostCall> {
        self.read(|recorded| recorded.scheduled.clone())
    }

    /// The archive calls so far.
    #[must_use]
    pub fn archived(&self) -> Vec<RecordedPostCall> {
        self.read(|recorded| recorded.archived.clone())
    }

    /// The unpublish calls so far.
    #[must_use]
    pub fn unpublished(&self) -> Vec<RecordedPostCall> {
        self.read(|recorded| recorded.unpublished.clone())
    }

    /// The SEO updates so far.
    #[must_use]
    pub fn seo_updates(&self) -> Vec<RecordedPostCall> {
        self.read(|recorded| recorded.seo.clone())
    }

    /// The tag syncs so far.
    #[must_use]
    pub fn tagged(&self) -> Vec<RecordedPostCall> {
        self.read(|recorded| recorded.tagged.clone())
    }

    /// How often due posts were published.
    #[must_use]
    pub fn publish_due_calls(&self) -> usize {
        self.read(|recorded| recorded.publish_due)
    }

    /// Asserts a post was created (one passing `matches`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_created(&self, matches: Option<&dyn Fn(&CreatePost) -> bool>) {
        let created = self.created();
        let found = match matches {
            Some(matches) => created.iter().any(matches),
            None => !created.is_empty(),
        };
        assert!(
            found,
            "{}",
            if matches.is_some() {
                "Expected a post matching the callback to be created."
            } else {
                "Expected a post to be created."
            }
        );
    }

    /// Asserts no post was created.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_created(&self) {
        let count = self.created().len();
        assert!(count == 0, "Expected no post to be created, but {count} were.");
    }

    /// Asserts `post` was published (at `at`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_published(&self, post: &Post, at: Option<Timestamp>) {
        let found = self
            .published()
            .iter()
            .any(|call| call.targets(post) && call.at_matches(at));
        assert!(found, "Expected the post to be published{}.", describe(at));
    }

    /// Asserts nothing was published.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_published(&self) {
        assert!(self.published().is_empty(), "Expected no post to be published.");
    }

    /// Asserts `post` was scheduled (for `at`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_scheduled(&self, post: &Post, at: Option<Timestamp>) {
        let found = self
            .scheduled()
            .iter()
            .any(|call| call.targets(post) && call.at_matches(at));
        assert!(found, "Expected the post to be scheduled{}.", describe(at));
    }

    /// Asserts nothing was scheduled.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_scheduled(&self) {
        assert!(self.scheduled().is_empty(), "Expected no post to be scheduled.");
    }

    /// Asserts `post` was archived.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_archived(&self, post: &Post) {
        let found = self.archived().iter().any(|call| call.targets(post));
        assert!(found, "Expected the post to be archived.");
    }

    /// Asserts nothing was archived.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_archived(&self) {
        assert!(self.archived().is_empty(), "Expected no post to be archived.");
    }

    /// Asserts `post` was moved back to draft.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_unpublished(&self, post: &Post) {
        let found = self.unpublished().iter().any(|call| call.targets(post));
        assert!(found, "Expected the post to be unpublished.");
    }

    /// Asserts nothing was moved back to draft.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_unpublished(&self) {
        assert!(self.unpublished().is_empty(), "Expected no post to be unpublished.");
    }

    /// Asserts `post`'s SEO was updated (with data passing `matches`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_seo_updated(&self, post: &Post, matches: Option<&dyn Fn(&SeoData) -> bool>) {
        let found = self
            .seo_updates()
            .iter()
            .any(|call| call.targets(post) && matches.is_none_or(|matches| call.seo.as_ref().is_some_and(matches)));
        assert!(
            found,
            "Expected the post SEO to be updated{}.",
            if matches.is_some() { " with matching data" } else { "" }
        );
    }

    /// Asserts no SEO was updated.
    ///
    /// # Panics
    ///
    /// When some was.
    #[track_caller]
    pub fn assert_nothing_seo_updated(&self) {
        assert!(self.seo_updates().is_empty(), "Expected no post SEO to be updated.");
    }

    /// Asserts `post`'s tags were synced (to exactly `names`, by current-locale name, when given).
    ///
    /// # Panics
    ///
    /// When they weren't.
    #[track_caller]
    pub fn assert_tagged(&self, post: &Post, names: Option<&[&str]>) {
        let found = self
            .tagged()
            .iter()
            .any(|call| call.targets(post) && call.tagged(names));
        assert!(
            found,
            "Expected the post tags to be synced{}.",
            names.map_or_else(String::new, |names| format!(" to [{}]", names.join(", ")))
        );
    }

    /// Asserts no tags were synced.
    ///
    /// # Panics
    ///
    /// When some were.
    #[track_caller]
    pub fn assert_nothing_tagged(&self) {
        assert!(self.tagged().is_empty(), "Expected no post tags to be synced.");
    }

    /// Asserts due posts were published.
    ///
    /// # Panics
    ///
    /// When they weren't.
    #[track_caller]
    pub fn assert_published_due(&self) {
        assert!(self.publish_due_calls() > 0, "Expected due posts to be published.");
    }

    /// Asserts due posts weren't published.
    ///
    /// # Panics
    ///
    /// When they were.
    #[track_caller]
    pub fn assert_nothing_published_due(&self) {
        assert!(self.publish_due_calls() == 0, "Expected due posts not to be published.");
    }
}

fn describe(at: Option<Timestamp>) -> String {
    at.map_or_else(String::new, |at| format!(" at [{}]", crate::seo::iso8601(at)))
}

#[async_trait]
impl PostsApi for PostsFake {
    fn draft(&self) -> PendingPost {
        PendingPost::via(Arc::new(self.clone()))
    }

    async fn create(&self, data: CreatePost) -> Result<Post, PostsError> {
        self.record(|recorded| recorded.created.push(data.clone()));
        crate::actions::hydrate(&data)
    }

    async fn publish(&self, post: &Post, at: Option<Timestamp>) -> Result<Post, PostsError> {
        let mut call = RecordedPostCall::new(post);
        call.at = at;
        self.record(|recorded| recorded.published.push(call));
        Ok(post.clone())
    }

    async fn schedule(&self, post: &Post, at: Timestamp) -> Result<Post, PostsError> {
        let mut call = RecordedPostCall::new(post);
        call.at = Some(at);
        self.record(|recorded| recorded.scheduled.push(call));
        Ok(post.clone())
    }

    async fn archive(&self, post: &Post) -> Result<Post, PostsError> {
        self.record(|recorded| recorded.archived.push(RecordedPostCall::new(post)));
        Ok(post.clone())
    }

    async fn unpublish(&self, post: &Post) -> Result<Post, PostsError> {
        self.record(|recorded| recorded.unpublished.push(RecordedPostCall::new(post)));
        Ok(post.clone())
    }

    async fn seo(&self, post: &Post, data: SeoData) -> Result<Post, PostsError> {
        let mut call = RecordedPostCall::new(post);
        call.seo = Some(data);
        self.record(|recorded| recorded.seo.push(call));
        Ok(post.clone())
    }

    async fn sync_tags(&self, post: &Post, tags: Vec<TagInput>) -> Result<Post, PostsError> {
        let mut call = RecordedPostCall::new(post);
        call.tags = tags;
        self.record(|recorded| recorded.tagged.push(call));
        Ok(post.clone())
    }

    async fn publish_due(&self) -> Result<u64, PostsError> {
        self.record(|recorded| recorded.publish_due += 1);
        // Nothing ran, so nothing was published.
        Ok(0)
    }

    async fn find_by_slug(&self, slug: &str, locale: Option<&str>) -> Result<Option<Post>, PostsError> {
        PostsManager.find_by_slug(slug, locale).await
    }
}
