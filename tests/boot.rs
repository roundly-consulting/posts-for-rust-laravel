//! The settings and wiring the application refuses to boot with.

mod common;

use posts_for_rust_laravel::PostsServiceProvider;

#[laravel::test]
async fn the_defaults_boot() {
    common::create().boot().await.unwrap_or_else(|error| panic!("{error}"));
}

#[laravel::test]
async fn an_invalid_setting_stops_the_boot() {
    for (key, value) in [
        ("POSTS_KEY_TYPE", "uuid"),
        ("POSTS_PRIMARY_KEY_TYPE", "ulid"),
        ("POSTS_SLUGS_SOURCE", "body"),
        ("POSTS_SEO_DEFAULT_CARD", "huge"),
        ("POSTS_JSON_LD_TYPE", "Recipe"),
        ("POSTS_MEDIA_RESPONSIVE_WIDTHS", "320,wide"),
        ("POSTS_MEDIA_INLINE_ON_MISSING", "drop"),
        ("POSTS_MODERATION_ON_RESOLVED", "delete"),
    ] {
        let booted = common::configure_with(&[(key, value)]).create().boot().await;
        assert!(booted.is_err(), "{key}={value} booted");
    }
}

#[laravel::test]
async fn posts_need_registering_with_the_media_library() {
    let booted = testing_for_rust_laravel::app::configure(
        common::DIR,
        media_library_for_rust_laravel::MediaLibraryServiceProvider::default(),
    )
    .with_providers(|providers| {
        providers.add(sluggable_for_rust_laravel::SluggableServiceProvider);
        providers.add(approvals_for_rust_laravel::ApprovalsServiceProvider::new());
        providers.add(likes_for_rust_laravel::LikesServiceProvider);
        providers.add(reports_for_rust_laravel::ReportsServiceProvider::new());
        providers.add(PostsServiceProvider::new());
    })
    .with_envs(common::environment(&[]))
    .create()
    .boot()
    .await;
    let error = booted.err().map_or_else(String::new, |error| error.to_string());
    assert!(error.contains("MediaLibraryServiceProvider"), "{error}");
}

#[tokio::test]
async fn posts_outside_an_application_is_an_error() {
    let error = posts_for_rust_laravel::posts()
        .await
        .err()
        .map(|error| error.to_string());
    assert!(
        error
            .as_deref()
            .is_some_and(|error| error.contains("needs a running Laravel Rust application")),
        "{error:?}"
    );
}

#[test]
fn a_factory_author_whose_key_doesnt_fit_is_an_error() {
    use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
    let author = ModelRef::new("user", RefKey::String("not-a-key".to_owned()));
    let refused = posts_for_rust_laravel::Post::factory().for_author(&author);
    if posts_for_rust_laravel::author_key_type() == "bigint" {
        assert!(matches!(
            refused,
            Err(posts_for_rust_laravel::PostsError::UnsupportedKey(_))
        ));
    }
}
