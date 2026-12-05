//! `{post}` route binding by slug (current locale, fallback, any locale, history redirects) or by
//! key, and the slug lookups.

mod common;

use laravel::model::update;
use laravel::routing::Bound;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::locale;
use posts_for_rust_laravel::{
    Category, Post, RoutedCategory, RoutedPost, RoutedTag, Tag, Translatable, locale_map, posts,
};

async fn show(Bound(post): Bound<RoutedPost>) -> laravel::Result<String> {
    Ok(format!("{}|{}", post.translated_title(), post.route_key()))
}

async fn show_category(Bound(category): Bound<RoutedCategory>) -> String {
    category.translated_name()
}

async fn show_tag(Bound(tag): Bound<RoutedTag>) -> String {
    tag.translate("name")
}

fn routed(envs: &[(&str, &str)]) -> Application {
    common::configure_with(envs)
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/posts/{post}", show);
                route.get("/categories/{category}", show_category);
                route.get("/tags/{tag}", show_tag);
            });
        })
        .create()
}

fn create_routed() -> Application {
    routed(&[])
}

fn create_with_history() -> Application {
    routed(&[("POSTS_SLUG_HISTORY", "true")])
}

fn create_by_key() -> Application {
    routed(&[("POSTS_SLUGS_ROUTE_BINDING", "false")])
}

#[laravel::test(app = create_routed)]
async fn a_post_binds_by_its_slug(app: Application) -> laravel::Result<()> {
    let api = posts().await?;
    let post = api
        .draft()
        .title("en", "Hello World")
        .title("sk", "Ahoj svet")
        .save()
        .await?;
    let english = api.draft().title("en", "Only English").save().await?;
    app.get("/posts/hello-world")
        .await
        .assert_ok()
        .assert_see("Hello World|hello-world");
    app.get("/posts/ahoj-svet").await.assert_ok().assert_see("Hello World");
    app.get("/posts/unknown").await.assert_status(404);
    app.get(format!("/posts/{}", post.id)).await.assert_status(404);
    locale::set("sk");
    assert_eq!(post.route_key(), "ahoj-svet");
    assert_eq!(english.route_key(), "only-english", "the fallback locale's slug");
    locale::set("en");

    let mut trashed = api.draft().title("en", "Trashed").save().await?;
    trashed.trash().await?;
    app.get("/posts/trashed").await.assert_status(404);
    Ok(())
}

#[laravel::test(app = create_routed)]
async fn a_numeric_slug_is_never_shadowed_by_a_key(app: Application) -> laravel::Result<()> {
    let api = posts().await?;
    let first = api.draft().title("en", "First").save().await?;
    let numeric = api.draft().title("en", first.id.to_string()).save().await?;
    app.get(format!("/posts/{}", first.id))
        .await
        .assert_ok()
        .assert_see(&format!("{}|", numeric.translated_title()));
    Ok(())
}

#[laravel::test(app = create_by_key)]
async fn without_slug_binding_the_key_binds(app: Application) -> laravel::Result<()> {
    let post = posts().await?.draft().title("en", "Keyed").save().await?;
    app.get(format!("/posts/{}", post.id))
        .await
        .assert_ok()
        .assert_see(&format!("Keyed|{}", post.id));
    app.get("/posts/keyed").await.assert_status(404);
    app.get("/posts/99999").await.assert_status(404);
    Ok(())
}

#[laravel::test(app = create_with_history)]
async fn a_retired_slug_redirects_with_history_on(app: Application) -> laravel::Result<()> {
    let mut post = posts().await?.draft().title("en", "Before").save().await?;
    update!(post {
        slug: Some(locale_map([("en", "after")]))
    })
    .await?;
    assert_eq!(post.translate("slug"), "after");
    app.get("/posts/after").await.assert_ok();
    app.get("/posts/before")
        .await
        .assert_status(301)
        .assert_redirect_to("/posts/after");
    Ok(())
}

#[laravel::test(app = create_routed)]
async fn a_retired_slug_is_gone_with_history_off(app: Application) -> laravel::Result<()> {
    let mut post = posts().await?.draft().title("en", "Before").save().await?;
    update!(post {
        slug: Some(locale_map([("en", "after")]))
    })
    .await?;
    app.get("/posts/before").await.assert_status(404);
    Ok(())
}

#[laravel::test(app = create_routed)]
async fn slugs_lock_once_published_when_asked(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = posts().await?.draft().title("en", "Locked").publish(None).await?;
    let mut changed = post.clone();
    let mut settings = posts_for_rust_laravel::PostsConfig::current();
    settings.slugs_lock_when_published = true;
    let result = settings
        .scope(async {
            update!(changed {
                slug: Some(locale_map([("en", "moved")]))
            })
            .await
        })
        .await;
    let error = posts_for_rust_laravel::PostsError::lift(result.expect_err("a locked slug refuses"));
    assert!(error.slug().is_some(), "{error:?}");
    let rule = Post::slug_rule(Some(&post));
    let _ = rule;
    Ok(())
}

#[laravel::test(app = create_routed)]
async fn categories_and_tags_bind_by_their_slug(app: Application) -> laravel::Result<()> {
    let mut category = laravel::model::create!(Category {
        name: Some(locale_map([("en", "Rust News")])),
    })
    .await?;
    let tag = laravel::model::create!(Tag {
        name: Some(locale_map([("en", "Async")])),
    })
    .await?;
    app.get("/categories/rust-news")
        .await
        .assert_ok()
        .assert_see("Rust News");
    app.get("/tags/async").await.assert_ok().assert_see("Async");
    app.get(format!("/categories/{}", category.id)).await.assert_status(404);
    app.get("/tags/unknown").await.assert_status(404);
    app.get(format!("/tags/{}", tag.id)).await.assert_status(404);
    category.trash().await?;
    app.get("/categories/rust-news").await.assert_status(404);
    Ok(())
}
