//! Findings from the claude.ai chat review (2026-12-15), each pinned by the scenario that showed it.

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use posts_for_rust_laravel::data::{CreatePost, CreatePostTranslation, SeoBag};
use posts_for_rust_laravel::events::{PostArchived, PostPublished, PostScheduled};
use posts_for_rust_laravel::{Post, PostStatus, PostsApi, PostsFake, Tag, posts};

#[laravel::test(app = common::create)]
async fn a_fakes_draft_builder_records_on_that_fake(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fake = PostsFake::default();
    let post = fake.draft().title("en", "Faked").tags(["php"]).save().await?;
    assert!(!post.exists(), "nothing is written");
    assert_eq!(Post::query().count().await?, 0);
    assert_eq!(fake.created().len(), 1);
    fake.assert_tagged(&post, Some(&["php"]));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_scalar_seo_value_reads_as_an_empty_bag(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = Post::factory().create().await?;
    for scalar in ["\"x\"", "5", "[]", "null"] {
        laravel::db::table("posts")
            .filter(laravel::db::col("id").eq(post.id))
            .update(laravel::db::values! { seo: laravel::db::Json(serde_json::from_str::<serde_json::Value>(scalar)?) })
            .await?;
        let posts = Post::query().get().await?;
        assert_eq!(posts.len(), 1, "{scalar}");
        assert_eq!(posts[0].seo.clone().unwrap_or_default(), SeoBag::default(), "{scalar}");
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn tags_synced_on_an_unsaved_post_store_the_post_first(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let unsaved = PostsFake::default()
        .create(CreatePost::new([CreatePostTranslation::new("en").title("Later")]))
        .await?;
    assert!(!unsaved.exists());
    let post = posts().await?.sync_tags(&unsaved, vec!["rust".into()]).await?;
    assert!(post.exists(), "the post is stored by its first write");
    let tags: Vec<Tag> = post.tags().get().await?;
    assert_eq!(tags.len(), 1);
    assert_eq!(laravel::db::table("post_tag").count().await?, 1);
    let stray = laravel::db::table("post_tag")
        .filter(laravel::db::col("post_id").ne(post.id))
        .count()
        .await?;
    assert_eq!(stray, 0, "no pivot row points at a key the post doesn't have");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_hard_deleted_post_is_not_published(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = Post::factory().draft().create().await?;
    laravel::db::table("posts")
        .filter(laravel::db::col("id").eq(post.id))
        .delete()
        .await?;
    let events = event::fake();
    let result = posts().await?.publish(&post, None).await?;
    assert_eq!(result.status, PostStatus::Draft, "nothing moved");
    posts().await?.schedule(&post, laravel::now().timestamp()).await?;
    posts().await?.archive(&post).await?;
    events.assert_not_dispatched::<PostPublished>();
    events.assert_not_dispatched::<PostScheduled>();
    events.assert_not_dispatched::<PostArchived>();
    Ok(())
}
