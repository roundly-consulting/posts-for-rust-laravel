//! The recording fake: every write is recorded instead of run, reads still hit the database.

mod common;

use std::sync::Arc;

use laravel::event;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use posts_for_rust_laravel::data::{CreatePost, CreatePostTranslation, SeoData};
use posts_for_rust_laravel::events::PostPublished;
use posts_for_rust_laravel::{Post, PostStatus, PostsApi, PostsFake, posts};

fn at(text: &str) -> Timestamp {
    text.parse().expect("a timestamp")
}

#[laravel::test(app = common::create)]
async fn the_fake_records_every_write(app: Application) -> laravel::Result<()> {
    let stored = Post::factory().published().create().await?;
    let fake = Arc::new(PostsFake::default());
    app.swap_as(fake.clone() as Arc<dyn PostsApi>);
    let events = event::fake();
    fake.assert_nothing_created();
    fake.assert_nothing_published();
    fake.assert_nothing_scheduled();
    fake.assert_nothing_archived();
    fake.assert_nothing_unpublished();
    fake.assert_nothing_seo_updated();
    fake.assert_nothing_tagged();
    fake.assert_nothing_published_due();

    let api = posts().await?;
    let draft = api
        .draft()
        .title("en", "Faked")
        .tags(["php", "rust"])
        .publish(Some(at("2026-01-01T00:00:00Z")))
        .await?;
    assert!(!draft.exists(), "nothing is written");
    assert_eq!(draft.translated_title(), "Faked");
    fake.assert_created(None);
    fake.assert_created(Some(&|data: &CreatePost| {
        data.translations[0].title.as_deref() == Some("Faked")
    }));
    fake.assert_tagged(&draft, Some(&["rust", "php"]));
    fake.assert_tagged(&draft, None);
    fake.assert_published(&draft, Some(at("2026-01-01T00:00:00Z")));
    fake.assert_published(&draft, None);

    let scheduled = api
        .draft()
        .title("en", "Later")
        .schedule(at("2026-02-01T00:00:00Z"))
        .await?;
    fake.assert_scheduled(&scheduled, Some(at("2026-02-01T00:00:00Z")));
    stored.archive().await?;
    fake.assert_archived(&stored);
    stored.unpublish().await?;
    fake.assert_unpublished(&stored);
    api.seo(
        &stored,
        SeoData {
            robots: Some("noindex".to_owned()),
            ..SeoData::default()
        },
    )
    .await?;
    fake.assert_seo_updated(&stored, None);
    fake.assert_seo_updated(&stored, Some(&|seo: &SeoData| seo.robots.as_deref() == Some("noindex")));
    stored.sync_tags(vec!["x".into()]).await?;
    fake.assert_tagged(&stored, Some(&["x"]));
    assert_eq!(api.publish_due().await?, 0);
    app.command("posts:publish-scheduled").await.assert_successful();
    fake.assert_published_due();
    assert_eq!(fake.publish_due_calls(), 2);
    assert_eq!(fake.created().len(), 2);
    assert_eq!(fake.published().len(), 1);
    assert_eq!(fake.scheduled().len(), 1);
    assert_eq!(fake.archived().len(), 1);
    assert_eq!(fake.unpublished().len(), 1);
    assert_eq!(fake.seo_updates().len(), 1);
    assert_eq!(fake.tagged().len(), 2);
    assert!(fake.published()[0].targets(&draft));
    events.assert_not_dispatched::<PostPublished>();

    // Reads still hit the database.
    assert_eq!(api.query().count().await?, 1);
    assert_eq!(api.published().count().await?, 1);
    assert!(api.find_by_slug(&stored.current_slug(), None).await?.is_some());
    assert_eq!(
        Post::query()
            .filter(Post::id.eq(stored.id))
            .first()
            .await?
            .map(|post| post.status),
        Some(PostStatus::Published)
    );
    Ok(())
}

#[laravel::test(app = common::create)]
#[should_panic(expected = "Expected the post to be published")]
async fn a_missing_call_fails_the_assertion(app: Application) {
    let _ = &app;
    let fake = PostsFake::default();
    let post = fake
        .create(CreatePost::new([CreatePostTranslation::new("en").title("x")]))
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    fake.assert_published(&post, None);
}

#[laravel::test(app = common::create)]
#[should_panic(expected = "Expected no post to be created")]
async fn an_unexpected_call_fails_the_assertion(app: Application) {
    let _ = &app;
    let fake = PostsFake::default();
    let _ = fake.create(CreatePost::new([])).await;
    fake.assert_nothing_created();
}

#[laravel::test(app = common::create)]
async fn the_fake_records_then_refuses_what_the_manager_refuses(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fake = PostsFake::default();
    // As PHP's fake: the call is recorded, then the hydration refuses it.
    assert!(
        fake.create(CreatePost::new([]).status(PostStatus::Scheduled))
            .await
            .is_err()
    );
    assert_eq!(fake.created().len(), 1);
    Ok(())
}
