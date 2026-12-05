//! Reports take a post off the site (upheld reports and the threshold); likes give it reactions.

mod common;

use approvals_for_rust_laravel::ApprovalRule;
use laravel::event;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use likes_for_rust_laravel::{GivesLikes, HasLikes};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use posts_for_rust_laravel::events::{PostArchived, PostDrafted};
use posts_for_rust_laravel::{Post, PostStatus, PostsConfig, PostsError, posts};
use reports_for_rust_laravel::{Decision, Report, moderate, report, reports};

use common::r;

async fn status(post: &Post) -> laravel::Result<(PostStatus, Option<Timestamp>)> {
    let fresh = Post::query()
        .filter(Post::id.eq(post.id))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("gone"))?;
    Ok((fresh.status, fresh.published_at))
}

async fn report_by(subject: ModelRef, name: &str) -> laravel::Result<Report> {
    let reader = common::reader(name).await?;
    Ok(report(subject).by(r(&reader)).reason("spam").create().await?)
}

async fn uphold(post: &Post) -> laravel::Result<()> {
    let report = report_by(post.model_ref(), "Ada").await?;
    reports().await?.resolve(&report, Decision::new()).await?;
    Ok(())
}

async fn with<T>(change: impl FnOnce(&mut PostsConfig), work: impl Future<Output = T>) -> T {
    let mut settings = PostsConfig::current();
    change(&mut settings);
    settings.scope(work).await
}

async fn live() -> laravel::Result<Post> {
    Post::factory().published().create().await
}

#[laravel::test(app = common::create)]
async fn an_upheld_report_archives_a_live_post(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<PostArchived>();
    let post = live().await?;
    uphold(&post).await?;
    assert_eq!(status(&post).await?.0, PostStatus::Archived);
    events.assert_dispatched_times::<PostArchived>(1);

    // Already archived: nothing moves twice.
    uphold(&post).await?;
    events.assert_dispatched_times::<PostArchived>(1);

    // A draft is left alone.
    let draft = Post::factory().draft().create().await?;
    uphold(&draft).await?;
    assert_eq!(status(&draft).await?.0, PostStatus::Draft);

    // A scheduled post is taken off the schedule.
    let scheduled = Post::factory().scheduled().create().await?;
    uphold(&scheduled).await?;
    assert_eq!(status(&scheduled).await?.0, PostStatus::Archived);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_resolved_action_follows_the_settings(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<PostDrafted>();
    let post = live().await?;
    with(
        |settings| settings.moderation_on_resolved = "draft".to_owned(),
        uphold(&post),
    )
    .await?;
    assert_eq!(status(&post).await?, (PostStatus::Draft, None));
    events.assert_dispatched_times::<PostDrafted>(1);

    let scheduled = Post::factory().scheduled().create().await?;
    with(
        |settings| settings.moderation_on_resolved = "draft".to_owned(),
        uphold(&scheduled),
    )
    .await?;
    assert_eq!(
        status(&scheduled).await?,
        (PostStatus::Draft, None),
        "drafting clears the date"
    );

    let kept = live().await?;
    with(
        |settings| settings.moderation_on_resolved = "off".to_owned(),
        uphold(&kept),
    )
    .await?;
    assert_eq!(status(&kept).await?.0, PostStatus::Published);

    let refused = live().await?;
    let error = with(
        |settings| settings.moderation_on_resolved = "archvie".to_owned(),
        uphold(&refused),
    )
    .await
    .expect_err("a typo refuses");
    assert!(error.to_string().contains("posts.moderation.on_resolved"), "{error}");
    assert_eq!(status(&refused).await?.0, PostStatus::Published);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn other_subjects_and_trashed_posts_are_ignored(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let reader = common::reader("Subject").await?;
    let about_reader = report_by(r(&reader), "Ada").await?;
    reports().await?.resolve(&about_reader, Decision::new()).await?;

    let mut trashed = live().await?;
    trashed.trash().await?;
    uphold(&trashed).await?;
    assert_eq!(status(&trashed).await?.0, PostStatus::Published);

    Ok(())
}

fn create_with_threshold() -> Application {
    common::create_with(&[("REPORTS_THRESHOLD", "2")])
}

#[laravel::test(app = create_with_threshold)]
async fn the_threshold_archives_a_post(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = live().await?;
    report_by(post.model_ref(), "Ada").await?;
    assert_eq!(status(&post).await?.0, PostStatus::Published);
    report_by(post.model_ref(), "Bob").await?;
    assert_eq!(status(&post).await?.0, PostStatus::Archived);

    let scheduled = Post::factory().scheduled().create().await?;
    report_by(scheduled.model_ref(), "Cy").await?;
    report_by(scheduled.model_ref(), "Di").await?;
    assert_eq!(status(&scheduled).await?.0, PostStatus::Archived);

    let kept = live().await?;
    with(|settings| settings.moderation_auto_unpublish = false, async {
        report_by(kept.model_ref(), "Ed").await?;
        report_by(kept.model_ref(), "Flo").await
    })
    .await?;
    assert_eq!(status(&kept).await?.0, PostStatus::Published);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_multi_moderator_sign_off_archives_once_the_quorum_is_met(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = live().await?;
    let report = report_by(post.model_ref(), "Ada").await?;
    let alice = common::reader("Alice").await?;
    let bob = common::reader("Bob").await?;
    moderate(&report)
        .requiring([r(&alice), r(&bob)])
        .rule(ApprovalRule::Quorum)
        .quorum(2)
        .open()
        .await?;
    reports().await?.resolve(&report, Decision::new().by(r(&alice))).await?;
    assert_eq!(status(&post).await?.0, PostStatus::Published, "one of two");
    reports().await?.resolve(&report, Decision::new().by(r(&bob))).await?;
    assert_eq!(status(&post).await?.0, PostStatus::Archived);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_post_is_likeable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = live().await?;
    let reader = common::reader("Ada").await?;
    let guest = post.like_state(None).await?;
    assert_eq!((guest.count, guest.liked, guest.reaction), (0, false, None));
    assert!(reader.like(&post, None).await?);
    assert_eq!(post.likes_count(None).await?, 1);
    let state = post.like_state(Some(r(&reader))).await?;
    assert!(state.liked);
    assert_eq!(state.count, 1);
    let payload = serde_json::to_value(&state).map_err(|error| laravel::Error::msg(error.to_string()))?;
    testing_for_rust_laravel::json::assert_no_class_names(&payload);
    assert!(!reader.unlike(&post, None).await?);
    assert_eq!(post.likes_count(None).await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_report_failure_surfaces_as_a_posts_error(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = live().await?;
    let report = report_by(post.model_ref(), "Ada").await?;
    let error = PostsError::from(moderate(&report).open().await.expect_err("no moderators"));
    assert!(matches!(error, PostsError::Framework(_)), "{error:?}");
    let _ = posts().await?;
    Ok(())
}
