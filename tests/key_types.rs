//! The posts flow under whichever key types this build stores (run it with `--features
//! sqlite,uuid-ids`, `ulid-ids`, `uuid-keys` or `ulid-keys` too): ids, pivots, the author morph
//! key, slug routing and the due run. Self-contained, as the other suites' fixtures are bigint.

use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use posts_for_rust_laravel::{
    Category, Post, PostStatus, PostsError, PostsServiceProvider, Tag, author_key_type, posts, primary_key_type,
};
use sluggable_for_rust_laravel::SluggableServiceProvider;

fn configure(envs: &[(&str, &str)]) -> ApplicationBuilder {
    let mut all = vec![
        (
            "DB_CONNECTION".to_owned(),
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL".to_owned(),
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
        ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
        ("SLUGGABLE_SUPPORTED_LOCALES".to_owned(), "en,sk".to_owned()),
        ("POSTS_PRIMARY_KEY_TYPE".to_owned(), primary_key_type().to_owned()),
        ("POSTS_KEY_TYPE".to_owned(), author_key_type().to_owned()),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    testing_for_rust_laravel::app::configure(
        env!("CARGO_MANIFEST_DIR"),
        MediaLibraryServiceProvider::default().model::<Post>(),
    )
    .with_providers(|providers| {
        providers.add(SluggableServiceProvider);
        providers.add(approvals_for_rust_laravel::ApprovalsServiceProvider::new());
        providers.add(likes_for_rust_laravel::LikesServiceProvider);
        providers.add(reports_for_rust_laravel::ReportsServiceProvider::new());
        providers.add(PostsServiceProvider::new());
    })
    .with_envs(all)
    .refresh_database()
}

async fn show(laravel::routing::Bound(post): laravel::routing::Bound<posts_for_rust_laravel::RoutedPost>) -> String {
    post.translated_title()
}

fn create() -> Application {
    configure(&[])
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/posts/{post}", show);
            });
        })
        .create()
}

/// An author key of this build's type: a canonical integer string on bigint (`"05"` is refused).
fn author_key() -> &'static str {
    match author_key_type() {
        "uuid" => "0192f5d2-8c3a-7b1e-9f4d-2a6b8c0d1e2f",
        // PHP's `HasUlids` spelling.
        "ulid" => "01arz3ndektsv4rrffq69g5fav",
        _ => "5",
    }
}

#[laravel::test(app = create)]
async fn the_flow_runs_on_this_builds_keys(app: Application) -> laravel::Result<()> {
    app.travel_to(
        "2026-09-28T12:00:00Z"
            .parse::<laravel::time::Timestamp>()
            .map_err(|error| laravel::Error::msg(error.to_string()))?,
    );
    let author = ModelRef::new("author", author_key());
    let api = posts().await?;
    let post = api
        .draft()
        .title("en", "Keyed")
        .by(author.clone())
        .tags(["one"])
        .schedule(
            "2026-09-28T11:00:00Z"
                .parse()
                .map_err(|_| laravel::Error::msg("date"))?,
        )
        .await?;
    let stored = post.author().ok_or_else(|| laravel::Error::msg("no author"))?;
    assert_eq!(stored.id.to_string(), author_key());
    assert_eq!(api.by(&author)?.count().await?, 1);
    assert!(matches!(
        api.by(&ModelRef::new("author", "not a key")),
        Err(PostsError::UnsupportedKey(_))
    ));
    if author_key_type() == "bigint" {
        // "05" would alias author 5: refused, not normalised.
        assert!(matches!(
            api.by(&ModelRef::new("author", "05")),
            Err(PostsError::UnsupportedKey(_))
        ));
    }

    let parent = Category::factory().create().await?;
    let child = Category::factory().child_of(&parent).create().await?;
    post.categories().attach(child.id).await?;
    assert_eq!(child.ancestors().await?.len(), 1);
    assert_eq!(post.live_categories().await?.len(), 1);
    let tag = Tag::query()
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no tag"))?;
    assert_eq!(tag.live_posts().await?.len(), 1);
    assert!(post.tags().joined().find(tag.id).await?.is_some());

    assert_eq!(api.publish_due().await?, 1);
    let live = api
        .find_by_slug("keyed", None)
        .await?
        .ok_or_else(|| laravel::Error::msg("not found"))?;
    assert_eq!(live.status, PostStatus::Published);
    app.get("/posts/keyed").await.assert_ok().assert_see("Keyed");
    Ok(())
}

#[laravel::test]
async fn the_settings_must_name_the_compiled_key_types() {
    for (key, value) in [("POSTS_PRIMARY_KEY_TYPE", "other"), ("POSTS_KEY_TYPE", "other")] {
        let booted = configure(&[(key, value)]).create().boot().await;
        assert!(booted.is_err(), "{key}={value} booted");
    }
}

#[cfg(any(feature = "ulid-ids", feature = "ulid-keys"))]
#[laravel::test(app = create)]
async fn ulids_are_stored_lower_case_and_read_in_either_case(_app: Application) -> laravel::Result<()> {
    let author = ModelRef::new("author", author_key());
    let api = posts().await?;
    let post = api.draft().title("en", "Lower").by(author).save().await?;
    // PHP's `HasUlids` spelling, so rows either twin wrote match on PostgreSQL and SQLite.
    let lower = |texts: Vec<String>| texts.iter().all(|text| *text == text.to_ascii_lowercase());
    if primary_key_type() == "ulid" {
        let ids: Vec<String> = laravel::db::table("posts").select(["id"]).pluck("id").await?;
        assert!(lower(ids.clone()), "{ids:?}");
        assert_eq!(ids, vec![post.id.to_string()]);
    }
    if author_key_type() == "ulid" {
        let authors: Vec<String> = laravel::db::table("posts")
            .select(["author_id"])
            .pluck("author_id")
            .await?;
        assert_eq!(authors, vec![author_key().to_ascii_lowercase()]);
        for spelling in [author_key().to_ascii_lowercase(), author_key().to_ascii_uppercase()] {
            assert_eq!(
                api.by(&ModelRef::new("author", spelling.as_str()))?.count().await?,
                1,
                "{spelling}"
            );
        }
        // One author never answers to many spellings: mixed case is refused.
        let mixed = ModelRef::new("author", "01arz3ndektsv4rrffq69g5faV");
        assert!(api.by(&mixed).is_err());
    }
    Ok(())
}
