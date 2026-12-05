//! A slug race between two writers: the loser runs again with the next free slug (sluggable's
//! collision retry, which the PHP twin's `HasSlug` wraps around every insert) instead of failing
//! on the unique index. PostgreSQL and MySQL only: SQLite serialises writers, so it has no race.

mod common;

use approvals_for_rust_laravel::ApprovalsServiceProvider;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use likes_for_rust_laravel::LikesServiceProvider;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use posts_for_rust_laravel::{Post, PostsServiceProvider, Translatable, locale_map, posts};
use reports_for_rust_laravel::ReportsServiceProvider;
use sluggable_for_rust_laravel::{SluggableManager, SluggableServiceProvider};

/// A database of its own the tasks share (no per-test transaction).
fn create_shared() -> Application {
    let mut envs = common::environment(&[]);
    if let Some((_, url)) = envs.iter_mut().find(|(key, _)| key == "DATABASE_URL")
        && let Some(slash) = url.rfind('/')
        && !common::on_sqlite()
    {
        *url = format!("{}/posts_race", &url[..slash]);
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
