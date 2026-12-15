//! A slug race between two writers: the loser runs again with the next free slug (sluggable's
//! collision retry, which the PHP twin's `HasSlug` wraps around every insert) instead of failing
//! on the unique index. PostgreSQL and MySQL only: SQLite serialises writers, so it has no race.

mod common;

use approvals_for_rust_laravel::ApprovalsServiceProvider;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use likes_for_rust_laravel::LikesServiceProvider;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use posts_for_rust_laravel::{
    Category, Post, PostStatus, PostsConfig, PostsServiceProvider, Tag, Translatable, locale_map, posts,
};
use reports_for_rust_laravel::ReportsServiceProvider;
use reports_for_rust_laravel::{Decision, report, reports};
use sluggable_for_rust_laravel::{SluggableManager, SluggableServiceProvider};

/// A database of its own the tasks share (no per-test transaction).
fn create_shared() -> Application {
    shared("posts_race")
}

/// The shared database `name`, one per test so the tests can run in parallel.
fn shared(name: &str) -> Application {
    let mut envs = common::environment(&[]);
    if let Some((_, url)) = envs.iter_mut().find(|(key, _)| key == "DATABASE_URL")
        && let Some(slash) = url.rfind('/')
        && !common::on_sqlite()
    {
        *url = format!("{}/{name}", &url[..slash]);
    }
    testing_for_rust_laravel::app::configure(common::DIR, MediaLibraryServiceProvider::default().model::<Post>())
        .with_providers(|providers| {
            providers.add(SluggableServiceProvider);
            providers.add(ApprovalsServiceProvider::new());
            providers.add(LikesServiceProvider);
            providers.add(ReportsServiceProvider::new().reportable::<Post>());
            providers.add(PostsServiceProvider::new().author::<common::Author>());
        })
        .with_envs(envs)
        .with_migrations(common::fixture_migrations())
        .create()
}

#[laravel::test(app = create_shared)]
async fn a_post_that_loses_a_slug_race_takes_the_next_slug(app: Application) -> laravel::Result<()> {
    if common::on_sqlite() {
        return Ok(());
    }
    app.command("migrate:fresh --force").await.assert_successful();
    // The rival holds "race" in an open transaction: the post's slug check can't see it, so its
    // insert waits on the unique index and fails once the rival commits.
    let rival = laravel::task::spawn(async {
        laravel::db::transaction(async |_tx| {
            SluggableManager
                .without_generation(async {
                    create!(Post {
                        title: Some(locale_map([("en", "Race")])),
                        slug: Some(locale_map([("en", "race")])),
                        perex: None,
                        content: None,
                        meta_title: None,
                        meta_description: None,
                    })
                    .await
                })
                .await?;
            laravel::task::sleep(600.milliseconds()).await;
            Ok(())
        })
        .await
    });
    laravel::task::sleep(150.milliseconds()).await;
    let post = posts().await?.draft().title("en", "Race").save().await?;
    rival.await??;
    assert_eq!(post.translation("slug", "en", false), "race-2");
    assert_eq!(Post::query().count().await?, 2);
    Ok(())
}

/// The rival holds `post`'s row under a lock in an open transaction while `work` runs.
async fn while_held<T>(
    rival: impl Future<Output = laravel::Result<()>> + Send + 'static,
    work: impl Future<Output = T>,
) -> laravel::Result<T> {
    let rival = laravel::task::spawn(async move {
        laravel::db::transaction(async move |_tx| {
            rival.await?;
            laravel::task::sleep(600.milliseconds()).await;
            Ok(())
        })
        .await
    });
    laravel::task::sleep(150.milliseconds()).await;
    let done = work.await;
    rival.await??;
    Ok(done)
}

fn shared_moderation() -> Application {
    shared("posts_race_moderation")
}

#[laravel::test(app = shared_moderation)]
async fn moderation_never_revives_a_post_archived_meanwhile(app: Application) -> laravel::Result<()> {
    if common::on_sqlite() {
        return Ok(());
    }
    app.command("migrate:fresh --force").await.assert_successful();
    let post = Post::factory().published().create().await?;
    let reader = common::reader("Ada").await?;
    let report = report(post.model_ref())
        .by(common::r(&reader))
        .reason("spam")
        .create()
        .await?;
    let mut settings = PostsConfig::current();
    settings.moderation_on_resolved = "draft".to_owned();
    let held = post.clone();
    while_held(
        async move {
            posts().await?.archive(&held).await?;
            Ok(())
        },
        settings.scope(async { reports().await?.resolve(&report, Decision::new()).await }),
    )
    .await??;
    let stored = Post::query().filter(Post::id.eq(post.id)).first().await?;
    assert_eq!(stored.map(|post| post.status), Some(PostStatus::Archived));
    Ok(())
}

fn shared_publish() -> Application {
    shared("posts_race_publish")
}

#[laravel::test(app = shared_publish)]
async fn a_publish_that_loses_a_slug_race_takes_the_next_slug(app: Application) -> laravel::Result<()> {
    if common::on_sqlite() {
        return Ok(());
    }
    app.command("migrate:fresh --force").await.assert_successful();
    let bare = SluggableManager
        .without_generation(async {
            create!(Post {
                title: Some(locale_map([("en", "Gap")])),
                slug: None,
                perex: None,
                content: None,
                meta_title: None,
                meta_description: None,
            })
            .await
        })
        .await?;
    let published = while_held(
        async {
            SluggableManager
                .without_generation(async {
                    create!(Post {
                        title: Some(locale_map([("en", "Other")])),
                        slug: Some(locale_map([("en", "gap")])),
                        perex: None,
                        content: None,
                        meta_title: None,
                        meta_description: None,
                    })
                    .await
                })
                .await?;
            Ok(())
        },
        async { posts().await?.publish(&bare, None).await },
    )
    .await??;
    let stored = Post::query().filter(Post::id.eq(published.id)).first().await?;
    assert_eq!(
        stored.map(|post| post.translation("slug", "en", false)),
        Some("gap-2".to_owned())
    );
    Ok(())
}

fn shared_categories() -> Application {
    shared("posts_race_categories")
}

#[laravel::test(app = shared_categories)]
async fn concurrent_parent_moves_never_close_a_loop(app: Application) -> laravel::Result<()> {
    if common::on_sqlite() {
        return Ok(());
    }
    app.command("migrate:fresh --force").await.assert_successful();
    let a = Category::factory().create().await?;
    let b = Category::factory().create().await?;
    let (rival_a, b_id) = (a.clone(), b.id);
    let moved = while_held(
        async move {
            let mut a = rival_a;
            update!(a { parent_id: Some(b_id) }).await?;
            Ok(())
        },
        async {
            let mut b = b.clone();
            update!(b { parent_id: Some(a.id) }).await
        },
    )
    .await?;
    let error = moved.expect_err("the second move would close a loop");
    assert!(
        error.to_string().to_lowercase().contains("cycle") || error.to_string().contains("parent"),
        "{error}"
    );
    Ok(())
}

fn shared_tags() -> Application {
    shared("posts_race_tags")
}

#[laravel::test(app = shared_tags)]
async fn concurrent_syncs_of_a_new_name_share_one_tag(app: Application) -> laravel::Result<()> {
    if common::on_sqlite() {
        return Ok(());
    }
    app.command("migrate:fresh --force").await.assert_successful();
    let first = Post::factory().create().await?;
    let second = Post::factory().create().await?;
    while_held(
        async move {
            posts().await?.sync_tags(&first, vec!["fresh".into()]).await?;
            Ok(())
        },
        async { posts().await?.sync_tags(&second, vec!["fresh".into()]).await },
    )
    .await??;
    assert_eq!(Tag::query().count().await?, 1, "one tag, not fresh + fresh-2");
    Ok(())
}
