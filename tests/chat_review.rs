//! Findings from the claude.ai chat review (2026-12-15), each pinned by the scenario that showed it.

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use posts_for_rust_laravel::data::{CreatePost, CreatePostTranslation};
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
        assert_eq!(posts[0].seo.clone().unwrap_or_default(), Default::default(), "{scalar}");
    }
    Ok(())
}
