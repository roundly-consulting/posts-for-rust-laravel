//! The publishing lifecycle: create, publish, schedule, archive, unpublish, the due run (safe
//! under overlapping runs and racing moderators), the events, the builder and the command.

mod common;

use laravel::event;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use posts_for_rust_laravel::actions::{
    ArchivePost, CreatePost, PublishDuePosts, PublishPost, SchedulePost, SyncPostTags, UnpublishPost, UpdatePostSeo,
};
use posts_for_rust_laravel::data::{self, CreatePostTranslation, SeoData};
use posts_for_rust_laravel::events::{PostArchived, PostDrafted, PostPublished, PostScheduled};
use posts_for_rust_laravel::{HasPosts, Post, PostStatus, PostsError, Tag, Translatable, posts};

fn at(text: &str) -> Timestamp {
    text.parse().expect("a timestamp")
}

async fn find(id: i64) -> laravel::Result<Post> {
    Post::query()
        .filter(Post::id.eq(id))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("the post is gone"))
}

async fn draft(title: &str) -> Result<Post, PostsError> {
    posts().await?.draft().title("en", title).save().await
}

#[laravel::test(app = common::create)]
async fn a_post_moves_through_its_lifecycle(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-09-28T12:00:00.750Z"));
    let events = event::fake();
    let post = draft("Hello").await?;
    assert_eq!(post.status, PostStatus::Draft);
    assert!(post.published_at.is_none());
    assert!(!post.status.is_public());

    let published = post.publish(None).await?;
    // Stored to the whole second, as PHP's timestamp columns hold it.
    assert_eq!(published.published_at, Some(at("2026-09-28T12:00:00Z")));
    assert!(published.status.is_public());
    events.assert_dispatched_times::<PostPublished>(1);

    let again = post.publish(Some(at("2026-10-01T00:00:00Z"))).await?;
    assert_eq!(
        again.published_at,
        Some(at("2026-09-28T12:00:00Z")),
        "a repeat keeps the date"
    );
    events.assert_dispatched_times::<PostPublished>(1);

    let archived = post.archive().await?;
    assert_eq!(archived.status, PostStatus::Archived);
    assert_eq!(
        archived.published_at,
        Some(at("2026-09-28T12:00:00Z")),
        "archiving keeps the date"
    );
    post.archive().await?;
    events.assert_dispatched_times::<PostArchived>(1);

    for refused in [
        post.publish(None).await.map(|_| ()),
        post.schedule(at("2026-10-01T00:00:00Z")).await.map(|_| ()),
    ] {
        assert!(matches!(
            refused,
            Err(PostsError::InvalidTransition {
                from: PostStatus::Archived,
                ..
            })
        ));
    }

    let drafted = post.unpublish().await?;
    assert_eq!((drafted.status, drafted.published_at), (PostStatus::Draft, None));
    post.unpublish().await?;
    events.assert_dispatched_times::<PostDrafted>(1);

    let scheduled = post.schedule(at("2026-10-01T00:00:00Z")).await?;
    assert_eq!(scheduled.status, PostStatus::Scheduled);
    post.schedule(at("2026-10-02T00:00:00Z")).await?;
    events.assert_dispatched_times::<PostScheduled>(2);
    assert_eq!(find(post.id).await?.published_at, Some(at("2026-10-02T00:00:00Z")));
    events.assert_dispatched_where::<PostScheduled>(|event| event.post_id == post.id);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn creating_dispatches_by_status(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-09-28T12:00:00Z"));
    let events = event::fake();
    let api = posts().await?;
    let published = api
        .create(data::CreatePost::new([CreatePostTranslation::new("en").title("Live")]).status(PostStatus::Published))
        .await?;
    assert_eq!(published.published_at, Some(at("2026-09-28T12:00:00Z")), "dated now");
    let scheduled = api
        .create(
            data::CreatePost::new([CreatePostTranslation::new("en").title("Later")])
                .status(PostStatus::Scheduled)
                .published_at(at("2026-09-29T12:00:00Z")),
        )
        .await?;
    assert_eq!(scheduled.status, PostStatus::Scheduled);
    let archived = api
        .create(data::CreatePost::new([CreatePostTranslation::new("en").title("Old")]).status(PostStatus::Archived))
        .await?;
    assert!(archived.published_at.is_none());
    events.assert_dispatched_times::<PostPublished>(1);
    events.assert_dispatched_times::<PostScheduled>(1);
    events.assert_not_dispatched::<PostArchived>();
    assert!(matches!(
        api.create(data::CreatePost::new([]).status(PostStatus::Scheduled))
            .await,
        Err(PostsError::ScheduledWithoutDate)
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn every_field_lands_on_its_locale(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let author = common::author("Jane").await?;
    let post = posts()
        .await?
        .draft()
        .title("en", "Hello")
        .slug("en", "My Slug!")
        .perex("en", "Intro")
        .content("en", "<p>Body</p>")
        .meta_title("en", "Meta")
        .meta_description("sk", "Popis")
        .title("sk", "Ahoj")
        .by(common::r(&author))
        .seo(SeoData {
            meta_title: Some("Overridden".to_owned()),
            canonical: Some("https://example.com".to_owned()),
            ..SeoData::default()
        })
        .save()
        .await?;
    assert_eq!(post.translations("title").len(), 2);
    assert_eq!(post.translation("slug", "en", false), "my-slug");
    assert_eq!(post.translation("slug", "sk", false), "ahoj");
    assert_eq!(
        post.translation("meta_title", "en", false),
        "Meta",
        "a per-locale value wins"
    );
    assert_eq!(post.translation("meta_description", "sk", false), "Popis");
    assert_eq!(post.seo_bag().canonical.as_deref(), Some("https://example.com"));
    assert_eq!(
        post.author().map(|author| author.kind),
        Some("AuthorTestModel".to_owned())
    );
    assert_eq!(post.translated_title(), "Hello");
    assert!(!post.trashed());
    assert_eq!(post.model_ref().kind, "post");
    assert_eq!(author.posts().await?.count().await?, 1);
    assert_eq!(posts().await?.by(&common::r(&author))?.count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_actions_run_on_their_own(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-09-28T12:00:00Z"));
    let post = CreatePost::new()
        .execute(data::CreatePost::new([CreatePostTranslation::new("en").title("Raw")]))
        .await?;
    let post = SchedulePost::new().execute(&post, at("2026-09-28T11:00:00Z")).await?;
    assert_eq!(PublishDuePosts::new().execute().await?, 1);
    let post = PublishPost::new().execute(&find(post.id).await?, None).await?;
    assert_eq!(post.published_at, Some(at("2026-09-28T11:00:00Z")));
    let post = ArchivePost::new().execute(&post).await?;
    let post = UnpublishPost::new().execute(&post).await?;
    assert_eq!(post.status, PostStatus::Draft);
    let post = UpdatePostSeo::new()
        .execute(
            &post,
            &SeoData {
                robots: Some("noindex".to_owned()),
                ..SeoData::default()
            },
        )
        .await?;
    assert_eq!(find(post.id).await?.seo_bag().robots.as_deref(), Some("noindex"));
    SyncPostTags::new().execute(&post, vec!["one".into()]).await?;
    assert_eq!(post.live_tags().await?.len(), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_unsaved_post_is_stored_by_its_first_write(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fake = posts_for_rust_laravel::PostsFake::default();
    // The fake hands back the unsaved post the data describes.
    let unsaved = posts_for_rust_laravel::PostsApi::create(
        &fake,
        data::CreatePost::new([CreatePostTranslation::new("en").title("Memory")]),
    )
    .await?;
    assert!(!unsaved.exists());
    let published = posts().await?.publish(&unsaved, None).await?;
    assert!(published.exists());
    assert_eq!(published.status, PostStatus::Published);
    let seo = UpdatePostSeo::new()
        .execute(
            &unsaved,
            &SeoData {
                canonical: Some("https://x.test".to_owned()),
                ..SeoData::default()
            },
        )
        .await?;
    assert!(seo.exists());
    assert_eq!(Post::query().count().await?, 2);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_due_run_publishes_at_the_scheduled_time(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-09-28T12:00:00Z"));
    let api = posts().await?;
    let due = api
        .draft()
        .title("en", "Due")
        .schedule(at("2026-09-28T11:00:00Z"))
        .await?;
    let later = api
        .draft()
        .title("en", "Later")
        .schedule(at("2026-09-29T11:00:00Z"))
        .await?;
    let mut trashed = api
        .draft()
        .title("en", "Gone")
        .schedule(at("2026-09-28T10:00:00Z"))
        .await?;
    trashed.trash().await?;
    assert!(find(trashed.id).await?.trashed());
    assert_eq!(api.query().filter(Post::scheduled()).count().await?, 2);

    assert_eq!(api.publish_due().await?, 1);
    let published = find(due.id).await?;
    assert_eq!(
        (published.status, published.published_at),
        (PostStatus::Published, Some(at("2026-09-28T11:00:00Z")))
    );
    assert_eq!(find(later.id).await?.status, PostStatus::Scheduled);
    assert_eq!(
        find(trashed.id).await?.status,
        PostStatus::Scheduled,
        "trashed posts stay off"
    );
    trashed.restore().await?;
    assert!(!find(trashed.id).await?.trashed());

    app.command("posts:publish-scheduled")
        .await
        .assert_successful()
        .assert_output_contains("Published 1 scheduled post(s).");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn overlapping_due_runs_publish_each_post_once(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-09-28T12:00:00Z"));
    let api = posts().await?;
    for title in ["a", "b", "c", "d"] {
        api.draft()
            .title("en", title)
            .schedule(at("2026-09-28T11:00:00Z"))
            .await?;
    }
    let events = event::fake();
    let (first, second) = tokio::join!(api.publish_due(), api.publish_due());
    assert_eq!(first? + second?, 4);
    events.assert_dispatched_times::<PostPublished>(4);
    assert_eq!(api.publish_due().await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_stale_copy_never_overrides_the_stored_state(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-09-28T12:00:00Z"));
    let api = posts().await?;
    let stale = api.draft().title("en", "Raced").publish(None).await?;
    api.archive(&find(stale.id).await?).await?;
    assert!(matches!(
        api.publish(&stale, None).await,
        Err(PostsError::InvalidTransition { .. })
    ));

    // Rescheduled meanwhile: the due run uses the stored date, not the loaded one.
    let loaded = api
        .draft()
        .title("en", "Moved")
        .schedule(at("2026-09-28T11:00:00Z"))
        .await?;
    let mut moved = find(loaded.id).await?;
    update!(moved {
        published_at: Some(at("2026-09-28T11:30:00Z"))
    })
    .await?;
    assert_eq!(api.publish_due().await?, 1);
    assert_eq!(find(loaded.id).await?.published_at, Some(at("2026-09-28T11:30:00Z")));

    // Drafted meanwhile: a stale scheduled copy is no longer due.
    let pending = api
        .draft()
        .title("en", "Pulled")
        .schedule(at("2026-09-28T11:00:00Z"))
        .await?;
    api.unpublish(&pending).await?;
    assert_eq!(api.publish_due().await?, 0);

    // Concurrent moderators archive once.
    let live = api.draft().title("en", "Busy").publish(None).await?;
    let events = event::fake();
    let (one, two) = tokio::join!(api.archive(&live), api.archive(&live));
    one?;
    two?;
    events.assert_dispatched_times::<PostArchived>(1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn tags_are_found_or_created_by_their_current_locale_name(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = posts().await?;
    let post = api
        .draft()
        .title("en", "Tagged")
        .tags(["php", "php", "rust"])
        .save()
        .await?;
    assert_eq!(post.live_tags().await?.len(), 2);
    let rust = Tag::query()
        .filter(Tag::named("rust", "en"))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no tag"))?;
    assert_eq!(rust.translated_name(), "rust");
    package_toolkit_for_rust_laravel::locale::set("sk");
    post.sync_tags(vec![(&rust).into(), "novinky".into()]).await?;
    package_toolkit_for_rust_laravel::locale::set("en");
    let names: Vec<String> = post.live_tags().await?.iter().map(Tag::translated_name).collect();
    assert_eq!(names, ["rust", "novinky"], "the sk-only name falls back");
    assert_eq!(rust.live_posts().await?.len(), 1);
    Ok(())
}

/// Trashes the other due post while the due run publishes the first (after it listed both).
fn trashing_the_next_due_post() -> Application {
    common::configure()
        .with_events(|events, _config| {
            events.listen(async |e: laravel::event::Event<PostPublished>| {
                laravel::db::table("posts")
                    .filter(
                        laravel::db::col("id").ne(e.post_id)
                            & laravel::db::col("status").eq("scheduled")
                            & laravel::db::col("deleted_at").is_null(),
                    )
                    .update(laravel::db::values! { deleted_at: laravel::now().timestamp() })
                    .await?;
                Ok(())
            });
        })
        .create()
}

#[laravel::test(app = trashing_the_next_due_post)]
async fn the_due_run_skips_a_post_trashed_after_it_listed_it(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-09-28T12:00:00Z"));
    let api = posts().await?;
    for title in ["First", "Second"] {
        api.draft()
            .title("en", title)
            .schedule(at("2026-09-28T11:00:00Z"))
            .await?;
    }
    assert_eq!(api.publish_due().await?, 1);
    let trashed: Vec<PostStatus> = Post::query().filter(Post::only_trashed()).pluck(Post::status).await?;
    assert_eq!(trashed, [PostStatus::Scheduled]);
    Ok(())
}

/// A queue that can't take the warm-up job: the `database` queue without its jobs table.
fn create_with_a_broken_queue() -> Application {
    common::create_with(&[("QUEUE_CONNECTION", "database")])
}

#[laravel::test(app = create_with_a_broken_queue)]
async fn a_failed_warm_up_push_never_fails_a_publish(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = posts().await?;
    let post = api.draft().title("en", "Live").save().await?;
    let published = post.publish(None).await?;
    assert_eq!(published.status, PostStatus::Published);
    Ok(())
}
