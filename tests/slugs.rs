//! Slug generation per locale, uniqueness (trashed rows included), manual slugs, the locale
//! chain, the publish lock and the validation rule.

mod common;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::validation::Valid;
use package_toolkit_for_rust_laravel::locale;
use posts_for_rust_laravel::{Post, PostsConfig, PostsError, Translatable, locale_map, posts};
use serde_json::json;

fn slug(post: &Post, locale: &str) -> String {
    post.translation("slug", locale, false)
}

async fn titled<const N: usize>(pairs: [(&str, &str); N]) -> laravel::Result<Post> {
    Post::factory().with_titles(pairs).create().await
}

#[laravel::test(app = common::create)]
async fn slugs_are_generated_per_locale_and_kept_unique(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let first = titled([("en", "Hello World"), ("sk", "Ahoj Svet")]).await?;
    assert_eq!(
        (slug(&first, "en"), slug(&first, "sk")),
        ("hello-world".into(), "ahoj-svet".into())
    );
    let second = titled([("en", "Hello World")]).await?;
    let third = titled([("en", "Hello World")]).await?;
    assert_eq!(
        (slug(&second, "en"), slug(&third, "en")),
        ("hello-world-2".into(), "hello-world-3".into())
    );

    let mut trashed = titled([("en", "Gone")]).await?;
    trashed.trash().await?;
    assert_eq!(
        slug(&titled([("en", "Gone")]).await?, "en"),
        "gone-2",
        "a trashed post still holds it"
    );

    for title in ["", "###"] {
        assert_eq!(slug(&titled([("en", title)]).await?, "en"), "");
    }
    let partial = titled([("en", "Hello"), ("sk", "")]).await?;
    assert_eq!(
        (slug(&partial, "en"), slug(&partial, "sk")),
        ("hello".into(), String::new())
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_manual_slug_is_normalised_and_made_unique(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = posts().await?;
    let custom = api
        .draft()
        .title("en", "Hello World")
        .slug("en", "Custom Slug")
        .save()
        .await?;
    assert_eq!(slug(&custom, "en"), "custom-slug");
    titled([("en", "Taken")]).await?;
    let taken = api
        .draft()
        .title("en", "Something Else")
        .slug("en", "taken")
        .save()
        .await?;
    assert_eq!(slug(&taken, "en"), "taken-2");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_dirty_save_fills_a_missing_locale_and_keeps_the_rest(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut post = titled([("en", "Hello World")]).await?;
    update!(post {
        title: Some(locale_map([("en", "Renamed"), ("sk", "Ahoj Svet")]))
    })
    .await?;
    assert_eq!(
        (slug(&post, "en"), slug(&post, "sk")),
        ("hello-world".into(), "ahoj-svet".into())
    );
    Ok(())
}

fn create_with_fallback() -> Application {
    common::create_with(&[("POSTS_FALLBACK_LOCALE", "en")])
}

#[laravel::test(app = create_with_fallback)]
async fn the_current_slug_follows_the_locale_chain(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = titled([("en", "Hello World"), ("sk", "Ahoj Svet")]).await?;
    locale::set("sk");
    assert_eq!(post.current_slug(), "ahoj-svet");
    assert_eq!(slug(&post, "en"), "hello-world");
    locale::set("de");
    assert_eq!(post.current_slug(), "hello-world");
    locale::set("en");
    Ok(())
}

async fn locked<T>(work: impl Future<Output = T>) -> T {
    let mut settings = PostsConfig::current();
    settings.slugs_lock_when_published = true;
    settings.scope(work).await
}

#[laravel::test(app = common::create)]
async fn published_slugs_lock_only_when_asked(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut open = titled([("en", "Open")]).await?.publish(None).await?;
    update!(open {
        slug: Some(locale_map([("en", "moved")]))
    })
    .await?;
    assert_eq!(slug(&open, "en"), "moved", "no lock by default");

    let mut post = titled([("en", "Hello World")]).await?.publish(None).await?;
    locked(async {
        update!(post {
            title: Some(locale_map([("en", "Hello World"), ("sk", "Ahoj Svet")]))
        })
        .await
    })
    .await?;
    assert_eq!(slug(&post, "sk"), "", "an automatic change is blocked");
    let refused = locked(async {
        update!(post {
            slug: Some(locale_map([("en", "moved-again")]))
        })
        .await
    })
    .await;
    let error = PostsError::lift(refused.expect_err("a manual change refuses"));
    assert!(error.slug().is_some(), "{error:?}");

    let mut draft = titled([("en", "Draft")]).await?;
    locked(async {
        update!(draft {
            slug: Some(locale_map([("en", "edited")]))
        })
        .await
    })
    .await?;
    assert_eq!(slug(&draft, "en"), "edited", "a draft stays editable");
    Ok(())
}

/// The post being edited on the edit form (one test sets it).
static EDITED: OnceLock<Post> = OnceLock::new();

/// A create form.
#[laravel::input]
#[validate(anyone)]
pub struct SlugForm {
    #[validate(Post::slug_rule(None))]
    slug: Option<BTreeMap<String, String>>,
}

/// An edit form, ignoring the edited post.
#[laravel::input]
#[validate(anyone)]
pub struct EditForm {
    #[validate(Post::slug_rule(EDITED.get()))]
    slug: Option<BTreeMap<String, String>>,
}

async fn check(Valid(_form): Valid<SlugForm>) -> &'static str {
    "ok"
}

async fn edit(Valid(_form): Valid<EditForm>) -> &'static str {
    "ok"
}

fn create_with_form() -> Application {
    common::configure_with(&[])
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.post("/slug", check);
                route.post("/edit", edit);
            });
        })
        .create()
}

#[laravel::test(app = create_with_form)]
async fn the_rule_rejects_a_taken_slug(app: Application) -> laravel::Result<()> {
    let taken = titled([("en", "Hello World")]).await?;
    app.post("/api/slug")
        .json(json!({"slug": {"en": "hello-world"}}))
        .await
        .assert_invalid(&["slug"]);
    app.post("/api/slug")
        .json(json!({"slug": {"en": "fresh-slug"}}))
        .await
        .assert_ok();
    app.post("/api/slug").json(json!({"slug": null})).await.assert_ok();
    EDITED.set(taken).map_err(|_| laravel::Error::msg("set twice"))?;
    app.post("/api/edit")
        .json(json!({"slug": {"en": "hello-world"}}))
        .await
        .assert_ok();
    Ok(())
}

#[test]
fn a_server_class_slug_or_media_failure_stays_a_500() {
    use sluggable_for_rust_laravel::SluggableError;
    // A database failure inside sluggable: reported as a 500, never hidden as a 422.
    let database = || SluggableError::Framework(laravel::Error::msg("connection refused"));
    let error = PostsError::from(database());
    assert_eq!(laravel::Error::from(error.clone()).status(), 500, "{error:?}");
    assert!(matches!(error, PostsError::Framework(_)), "{error:?}");
    assert!(error.slug().is_some());
    let lifted = PostsError::lift(laravel::Error::from(database()));
    assert!(matches!(lifted, PostsError::Framework(_)), "{lifted:?}");
    // A client-class refusal keeps its 422.
    let moved = PostsError::lift(laravel::Error::from(SluggableError::NotFound {
        model: "post".to_owned(),
        slug: "gone".to_owned(),
    }));
    assert!(matches!(moved, PostsError::Slug(_)), "{moved:?}");
}

#[laravel::test(app = common::create)]
async fn odd_translation_maps_from_another_writer_still_read(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = titled([("en", "Hello")]).await?;
    laravel::db::table("posts")
        .filter(laravel::db::col("id").eq(post.id))
        .update(laravel::db::values! {
            title: laravel::db::Json(json!({"en": null, "sk": "Ahoj", "de": 5})),
            perex: laravel::db::Json(json!([])),
        })
        .await?;
    let found = Post::query().get().await?;
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].translations("title"),
        BTreeMap::from([("sk".to_owned(), "Ahoj".to_owned())])
    );
    assert!(found[0].translations("perex").is_empty());
    Ok(())
}
