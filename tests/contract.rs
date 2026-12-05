//! The PHP twin's contract fixtures: the posts tables, the text rules (inline media tokens,
//! translation fallback, generated slugs, the SEO bag) and messages, and a fixed scenario's rows,
//! events, lifecycle, scopes, SEO, JSON-LD and rendered tags.

mod common;

use std::future::Future;

use laravel::db;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::locale;
use posts_for_rust_laravel::data::{CreatePost, CreatePostTranslation, SeoBag, SeoData, TagInput};
use posts_for_rust_laravel::{
    Category, Post, PostStatus, PostsConfig, PostsError, Tag, Translatable, extract_uuids, locale_map, posts,
};
use reports_for_rust_laravel::{Decision, report, reports};
use serde_json::{Map, Value, json};

use common::r;

fn sqlite() -> laravel::Result<bool> {
    Ok(db::default_connection()?.driver() == db::Driver::Sqlite)
}

/// Compares byte for byte on SQLite (where the PHP twin wrote the fixture), by content elsewhere:
/// PostgreSQL and MySQL reorder JSON keys.
fn assert_golden(name: &str, actual: &Value) -> laravel::Result<()> {
    if sqlite()? {
        testing_for_rust_laravel::goldens::assert_bytes_match(common::DIR, name, common::php_json(actual).as_bytes());
    } else {
        testing_for_rust_laravel::goldens::assert_json_matches(common::DIR, name, actual);
    }
    Ok(())
}

/// Runs `work` with the settings `change` makes, as the PHP scenario's `config()->set` does.
async fn with<T>(change: impl FnOnce(&mut PostsConfig), work: impl Future<Output = T>) -> T {
    let mut settings = PostsConfig::current();
    change(&mut settings);
    settings.scope(work).await
}

fn error_of<T: std::fmt::Debug>(result: Result<T, PostsError>) -> String {
    match result {
        Err(error) => error.to_string(),
        Ok(value) => panic!("expected the call to fail, got {value:?}"),
    }
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a timestamp")
}

/// A stored date as PHP's raw column value (`Y-m-d H:i:s`).
fn raw(moment: Option<Timestamp>) -> Value {
    moment.map_or(Value::Null, |moment| {
        json!(moment.strftime("%Y-%m-%d %H:%M:%S").to_string())
    })
}

fn map(column: Option<&db::Json<sluggable_for_rust_laravel::LocaleMap>>) -> Value {
    column.map_or(Value::Null, |map| json!(map.0))
}

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the other legs check behaviour only.
    if !sqlite()? {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(
        common::DIR,
        "contract/schema.sqlite.json",
        &["posts", "post_categories", "category_post", "post_tags", "post_tag"],
    )
    .await
}

#[laravel::test(app = common::create)]
// The scenario mirrors the PHP twin's fixture test step by step.
#[allow(clippy::too_many_lines)]
async fn the_text_rules_match_the_php_twin(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-09-28T12:00:00Z"));

    // Inline tokens, rendered against a post with no content media: every token resolves to
    // nothing.
    let uuid = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
    let other = "ABCDEF01-2345-6789-ABCD-EF0123456789";
    let body = format!(
        "<p>See [media:{uuid}] and [media:{uuid}|thumb], [media:{other}|x-1_2], not [media:123] nor [media:{uuid}|bad variant] or [media:{uuid}|].</p>"
    );
    let content = locale_map([("en", body.as_str())]);
    let token_post = Post::factory()
        .state(move |post, _| post.content(Some(content.clone())))
        .create()
        .await?;
    let mut rendering = Map::new();
    rendering.insert("uuids".to_owned(), json!(extract_uuids(&body)));
    for on_missing in ["strip", "keep"] {
        let html = with(
            |settings| settings.media_inline_on_missing = on_missing.to_owned(),
            token_post.render_content(None),
        )
        .await?;
        rendering.insert(on_missing.to_owned(), json!(html));
    }
    let html = with(
        |settings| settings.media_inline_enabled = false,
        token_post.render_content(None),
    )
    .await?;
    rendering.insert("disabled".to_owned(), json!(html));

    // The translation fallback chain.
    let translated = Post::factory()
        .with_titles([("sk", "Ahoj"), ("de", "Hallo"), ("aa", "")])
        .create()
        .await?;
    let mut translations = Map::new();
    translations.insert("sk".to_owned(), json!(translated.translation("title", "sk", true)));
    translations.insert("en".to_owned(), json!(translated.translation("title", "en", true)));
    translations.insert(
        "en_without_fallback".to_owned(),
        json!(translated.translation("title", "en", false)),
    );
    translations.insert("aa".to_owned(), json!(translated.translation("title", "aa", true)));
    let sk = with(|settings| settings.fallback_locale = "sk".to_owned(), async {
        translated.translation("title", "en", true)
    })
    .await;
    translations.insert("en_posts_fallback_sk".to_owned(), json!(sk));
    let de = with(
        |settings| {
            settings.fallback_locale = "sk".to_owned();
            settings.translatable_fallback_locale = "de".to_owned();
        },
        async { translated.translation("title", "en", true) },
    )
    .await;
    translations.insert("en_translatable_fallback_de".to_owned(), json!(de));
    let english = Post::factory()
        .with_titles([("en", "Hello"), ("sk", "Ahoj")])
        .create()
        .await?;
    translations.insert(
        "fallback_en".to_owned(),
        json!(english.translation("title", "de", true)),
    );

    // Generated slugs, per locale, with collisions (trashed rows still hold theirs).
    let titles: [&[(&str, &str)]; 6] = [
        &[("en", "Hello World"), ("sk", "Ahoj svet")],
        &[("en", "Hello World")],
        &[("sk", "Ahoj svet")],
        &[("en", "Žltý kôň & spol."), ("sk", "Žltý kôň & spol.")],
        &[("en", "   ")],
        &[("en", "Ünïcödé — ½ price!")],
    ];
    let mut slugs = Vec::new();
    for title in titles {
        let map = locale_map(title.iter().copied());
        let stored = map.clone();
        let post = Post::factory()
            .state(move |post, _| post.title(Some(map.clone())))
            .create()
            .await?;
        slugs.push(json!({ "title": stored.0, "slug": post.translate("slug") }));
    }
    let manual = Post::factory()
        .with_titles([("en", "Hello World")])
        .state(|post, _| post.slug(Some(locale_map([("en", "My Own  Slug!")]))))
        .create()
        .await?;
    slugs.push(json!({
        "title": { "en": "Hello World" },
        "manual": { "en": "My Own  Slug!" },
        "slug": manual.translate("slug"),
    }));
    let mut first = Post::query()
        .order_by(Post::id.asc())
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no post"))?;
    first.trash().await?;
    let collision = Post::factory().with_titles([("en", "Hello World")]).create().await?;
    slugs.push(json!({
        "title": { "en": "Hello World" },
        "trashed_collision": true,
        "slug": collision.translate("slug"),
    }));

    let mut taxonomy = Vec::new();
    let names: [&[(&str, &str)]; 3] = [
        &[("en", "News"), ("sk", "Správy")],
        &[("en", "News")],
        &[("sk", "Správy")],
    ];
    for name in names {
        let map = locale_map(name.iter().copied());
        let category = create!(Category {
            name: Some(map.clone())
        })
        .await?;
        taxonomy.push(json!({ "model": "category", "name": map.0, "slug": category.translate("slug") }));
        let tag = create!(Tag {
            name: Some(map.clone())
        })
        .await?;
        taxonomy.push(json!({ "model": "tag", "name": map.0, "slug": tag.translate("slug") }));
    }

    let seo = SeoData {
        meta_title: Some("Meta".to_owned()),
        meta_description: Some("Description".to_owned()),
        canonical: Some("https://example.com/a".to_owned()),
        og_title: Some("OG".to_owned()),
        og_description: Some("OG description".to_owned()),
        og_image: Some("https://example.com/a.png".to_owned()),
        og_type: Some("website".to_owned()),
        twitter_card: Some("summary".to_owned()),
        twitter_site: Some("@site".to_owned()),
        twitter_creator: Some("@creator".to_owned()),
        robots: Some("noindex".to_owned()),
        og_site_name: Some("Site".to_owned()),
    };
    let bag: SeoBag = serde_json::from_value(json!({
        "canonical": "https://example.com",
        "og_title": "",
        "og_image": 5,
        "robots": "index",
        "unknown": "x",
    }))
    .map_err(|error| laravel::Error::msg(error.to_string()))?;
    let from_bag = SeoData::from_bag(&bag, Some("T".to_owned()), None);

    let messages = json!({
        "archived_to_published": PostsError::InvalidTransition { from: PostStatus::Archived, to: PostStatus::Published }.to_string(),
        "archived_to_scheduled": PostsError::InvalidTransition { from: PostStatus::Archived, to: PostStatus::Scheduled }.to_string(),
        "scheduled_without_date": PostsError::ScheduledWithoutDate.to_string(),
        "would_cycle": PostsError::CategoryCycle { category: "5".to_owned(), parent: "7".to_owned() }.to_string(),
    });

    assert_golden(
        "contract/text.json",
        &json!({
            "rendering": rendering,
            "translations": translations,
            "slugs": slugs,
            "taxonomy": taxonomy,
            "seo": { "to_bag": seo.to_bag(), "from_bag": from_bag },
            "messages": messages,
        }),
    )
}

fn create_wire() -> Application {
    common::recording(common::configure_with(&[
        ("REPORTS_THRESHOLD", "2"),
        ("POSTS_MEDIA_FEATURED_FALLBACK", "https://example.com/fallback.png"),
    ]))
    .create()
}

/// Ids relative to the scenario's first row of each table (1-based), as the PHP fixture writes
/// them: PostgreSQL and MySQL don't restart their sequences per test.
#[derive(Default)]
struct Relative {
    post: Option<i64>,
    category: Option<i64>,
    tag: Option<i64>,
    author: Option<i64>,
}

fn relative(first: &mut Option<i64>, key: Option<i64>) -> Value {
    key.map_or(Value::Null, |key| json!(key - *first.get_or_insert(key) + 1))
}

impl Relative {
    fn post(&mut self, key: Option<i64>) -> Value {
        relative(&mut self.post, key)
    }

    fn category(&mut self, key: Option<i64>) -> Value {
        relative(&mut self.category, key)
    }

    fn tag(&mut self, key: Option<i64>) -> Value {
        relative(&mut self.tag, key)
    }

    fn author(&mut self, key: Option<i64>) -> Value {
        relative(&mut self.author, key)
    }

    fn posts(&mut self, posts: &[Post]) -> Value {
        let mut keys: Vec<i64> = posts.iter().map(|post| post.id).collect();
        keys.sort_unstable();
        Value::Array(keys.into_iter().map(|key| self.post(Some(key))).collect())
    }
}

async fn find(id: i64) -> laravel::Result<Post> {
    Post::query()
        .filter(Post::id.eq(id))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("the post is gone"))
}

async fn render(id: i64) -> Result<Value, PostsError> {
    let post = find(id).await?;
    Ok(json!({
        "seo": post.seo_data().await?,
        "json_ld": post.to_json_ld().await?,
        "meta_tags": post.render_meta_tags().await?,
        "json_ld_tag": post.render_json_ld().await?,
    }))
}

#[laravel::test(app = create_wire)]
// The scenario mirrors the PHP twin's fixture test step by step.
#[allow(clippy::too_many_lines, clippy::similar_names)]
async fn the_wire_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    common::clear_events();
    app.travel_to(at("2026-09-28T12:00:00Z"));
    let api = posts().await?;
    let mut ids = Relative::default();

    let author = common::author("Jane Doe").await?;
    ids.author(Some(author.id));
    let reader = common::reader("Ada").await?;

    let first = api
        .draft()
        .title("en", "Hello World")
        .title("sk", "Ahoj svet")
        .perex("en", "The intro.")
        .content("en", "<p>Body & more</p>")
        .by(r(&author))
        .tags(["php", "laravel"])
        .save()
        .await?;
    ids.post(Some(first.id));
    let second = api
        .draft()
        .title("en", "Hello World")
        .perex("en", "Second.")
        .publish(None)
        .await?;
    let tomorrow = at("2026-09-29T12:00:00Z");
    let third = api.draft().title("en", "Future plans").schedule(tomorrow).await?;
    let fourth = api
        .create(
            CreatePost::new([
                CreatePostTranslation::new("en")
                    .title("Guide <one>")
                    .slug("Custom Slug!")
                    .perex("Learn \"it\".")
                    .meta_title("Guide meta"),
                CreatePostTranslation::new("sk").title("Návod").perex("Nauč sa."),
            ])
            .status(PostStatus::Published)
            .published_at(at("2026-09-28T11:00:00Z"))
            .author(r(&author))
            .seo(SeoData {
                meta_title: Some("SEO title".to_owned()),
                canonical: Some("https://example.com/guide".to_owned()),
                og_image: Some("https://cdn.example.com/guide.png".to_owned()),
                robots: Some("noindex,follow".to_owned()),
                ..SeoData::default()
            }),
        )
        .await?;
    let fifth = api
        .create(
            CreatePost::new([CreatePostTranslation::new("en").title("Due soon")])
                .status(PostStatus::Scheduled)
                .published_at(at("2026-09-28T11:59:00Z")),
        )
        .await?;
    let sixth = api
        .create(CreatePost::new([CreatePostTranslation::new("en").title("Moderated")]).status(PostStatus::Published))
        .await?;

    let mut errors = Map::new();
    errors.insert(
        "scheduled_without_date".to_owned(),
        json!(error_of(
            api.create(CreatePost::new([]).status(PostStatus::Scheduled)).await
        )),
    );

    let mut lifecycle = Vec::new();
    macro_rules! step {
        ($name:expr, $post:expr) => {{
            let fresh = find($post.id).await?;
            lifecycle.push(json!({
                "step": $name,
                "post": ids.post(Some($post.id)),
                "status": fresh.status.as_str(),
                "published_at": raw(fresh.published_at),
            }));
        }};
    }

    api.publish(&first, None).await?;
    step!("publish", first);
    app.travel_to(at("2026-09-28T12:00:01Z"));
    api.publish(&first, None).await?;
    step!("publish again", first);
    api.archive(&second).await?;
    step!("archive", second);
    api.archive(&second).await?;
    step!("archive again", second);
    errors.insert(
        "publish_archived".to_owned(),
        json!(error_of(api.publish(&second, None).await)),
    );
    errors.insert(
        "schedule_archived".to_owned(),
        json!(error_of(api.schedule(&second, at("2026-09-29T12:00:01Z")).await)),
    );
    api.unpublish(&second).await?;
    step!("unpublish", second);
    api.unpublish(&second).await?;
    step!("unpublish again", second);
    api.schedule(&third, at("2026-09-30T12:00:01Z")).await?;
    step!("reschedule", third);
    let due = api.publish_due().await?;
    step!("publish due", fifth);
    step!("not due", third);

    api.seo(
        &first,
        SeoData {
            meta_title: Some("Meta EN".to_owned()),
            og_type: Some("website".to_owned()),
            twitter_creator: Some("@jane".to_owned()),
            ..SeoData::default()
        },
    )
    .await?;
    locale::set("sk");
    api.seo(
        &find(fourth.id).await?,
        SeoData {
            meta_description: Some("Popis".to_owned()),
            canonical: Some("https://example.com/sk/navod".to_owned()),
            ..SeoData::default()
        },
    )
    .await?;
    locale::set("en");

    let rust = create!(Tag {
        name: Some(locale_map([("en", "rust")]))
    })
    .await?;
    api.sync_tags(&first, vec!["php".into(), TagInput::from(&rust), "new tag".into()])
        .await?;
    first
        .sync_tags(vec!["php".into(), "rust".into(), "Rust".into()])
        .await?;

    let tutorials = create!(Category {
        name: Some(locale_map([("en", "Tutorials"), ("sk", "Návody")]))
    })
    .await?;
    ids.category(Some(tutorials.id));
    let rust_category = create!(Category {
        name: Some(locale_map([("en", "Rust")])),
        parent_id: Some(tutorials.id),
    })
    .await?;
    let asynchronous = create!(Category {
        name: Some(locale_map([("en", "Async")])),
        parent_id: Some(rust_category.id),
        position: 2,
    })
    .await?;
    first.categories().attach(&rust_category).await?;
    fourth.categories().attach(&tutorials).await?;
    let mut cycle = tutorials.clone();
    let result = update!(cycle {
        parent_id: Some(asynchronous.id)
    })
    .await
    .map_err(PostsError::lift);
    errors.insert("cycle".to_owned(), json!(error_of(result)));
    let mut looped = tutorials.clone();
    let result = update!(looped {
        parent_id: Some(tutorials.id)
    })
    .await
    .map_err(PostsError::lift);
    errors.insert("self_parent".to_owned(), json!(error_of(result)));

    let ancestors: Vec<Value> = asynchronous
        .ancestors()
        .await?
        .iter()
        .map(|category| ids.category(Some(category.id)))
        .collect();
    let fresh_tutorials = Category::query()
        .filter(Category::id.eq(tutorials.id))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no category"))?;
    let descendants: Vec<Value> = fresh_tutorials
        .descendants()
        .await?
        .iter()
        .map(|category| ids.category(Some(category.id)))
        .collect();

    let tag_first = Tag::query()
        .order_by(Tag::id.asc())
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no tag"))?;
    ids.tag(Some(tag_first.id));

    let rust_slug = Post::in_category_slug("rust").await?;
    let navody = Post::in_category_slug("navody").await?;
    let php = Post::with_tag_slug("php").await?;
    let scopes = json!({
        "published": ids.posts(&api.published().get().await?),
        "draft": ids.posts(&api.query().filter(Post::drafts()).get().await?),
        "scheduled": ids.posts(&api.query().filter(Post::scheduled()).get().await?),
        "archived": ids.posts(&api.query().filter(Post::archived()).get().await?),
        "in_category_rust": ids.posts(&api.query().filter(rust_slug).get().await?),
        "in_category_tutorials": ids.posts(&api.query().filter(Post::in_category(&tutorials)).get().await?),
        "in_category_navody_sk": ids.posts(&api.query().filter(navody).get().await?),
        "with_tag_php": ids.posts(&api.query().filter(php).get().await?),
        "with_tag_rust": ids.posts(&api.query().filter(Post::with_tag(&rust)).get().await?),
        "find_by_slug": ids.post(api.find_by_slug("ahoj-svet", None).await?.map(|post| post.id)),
        "find_by_slug_en_only": ids.post(api.find_by_slug("ahoj-svet", Some("en")).await?.map(|post| post.id)),
        "find_by_slug_custom": ids.post(api.find_by_slug("custom-slug", None).await?.map(|post| post.id)),
        "find_by_slug_second": ids.post(api.find_by_slug("hello-world-2", None).await?.map(|post| post.id)),
    });

    let tags: Vec<Value> = Tag::query()
        .order_by(Tag::id.asc())
        .get()
        .await?
        .iter()
        .map(|tag| json!({ "id": ids.tag(Some(tag.id)), "name": tag.translate("name"), "slug": tag.translate("slug") }))
        .collect();
    let first_tags: Vec<Value> = first
        .live_tags()
        .await?
        .iter()
        .map(|tag| ids.tag(Some(tag.id)))
        .collect();

    let rendered = Box::pin(with(
        |settings| {
            settings.seo_site_name = "The Blog".to_owned();
            settings.seo_twitter_site = "@blog".to_owned();
            settings.publisher_name = "Roundly & Co".to_owned();
            settings.publisher_logo = "https://example.com/logo.png".to_owned();
            settings.media_featured_fallback_url = "https://example.com/fallback.png".to_owned();
        },
        async {
            let mut rendered = Map::new();
            rendered.insert("first".to_owned(), render(first.id).await?);
            rendered.insert("fourth".to_owned(), render(fourth.id).await?);
            locale::set("sk");
            rendered.insert("fourth_sk".to_owned(), render(fourth.id).await?);
            locale::set("en");
            let article = with(
                |settings| {
                    settings.json_ld_type = "Article".to_owned();
                    settings.media_seo_og_image = false;
                },
                render(second.id),
            )
            .await?;
            rendered.insert("second_article".to_owned(), article);
            Ok::<_, PostsError>(rendered)
        },
    ))
    .await?;

    // Moderation: an upheld report archives a published post; the threshold archives another.
    let upheld = Box::pin(report(fourth.model_ref()).by(r(&reader)).reason("spam").create()).await?;
    Box::pin(reports().await?.resolve(&upheld, Decision::new())).await?;
    Box::pin(report(sixth.model_ref()).by(r(&reader)).reason("spam").create()).await?;
    let bob = common::reader("Bob").await?;
    Box::pin(report(sixth.model_ref()).by(r(&bob)).reason("spam").create()).await?;
    step!("report upheld", fourth);
    step!("report threshold", sixth);

    find(sixth.id).await?.trash().await?;

    let events: Vec<Value> = common::recorded()
        .into_iter()
        .map(|(event, id)| json!({ "event": event, "post": ids.post(id.parse().ok()) }))
        .collect();

    let mut rows = Vec::new();
    for post in Post::query().order_by(Post::id.asc()).get().await? {
        rows.push(json!({
            "id": ids.post(Some(post.id)),
            "status": post.status.as_str(),
            "published_at": raw(post.published_at),
            "title": map(post.title.as_ref()),
            "slug": map(post.slug.as_ref()),
            "perex": map(post.perex.as_ref()),
            "content": map(post.content.as_ref()),
            "meta_title": map(post.meta_title.as_ref()),
            "meta_description": map(post.meta_description.as_ref()),
            "seo": post.seo.as_ref().map_or(Value::Null, |bag| json!(bag)),
            "author_type": post.author_type,
            "author_id": ids.author(post.author_id),
            "created_at": raw(post.created_at),
            "updated_at": raw(post.updated_at),
            "deleted_at": raw(post.deleted_at),
        }));
    }

    let mut categories = Vec::new();
    for category in Category::query().order_by(Category::id.asc()).get().await? {
        categories.push(json!({
            "id": ids.category(Some(category.id)),
            "parent_id": ids.category(category.parent_id),
            "name": map(category.name.as_ref()),
            "slug": map(category.slug.as_ref()),
            "position": category.position,
        }));
    }

    let mut category_post = Vec::new();
    let mut post_tag = Vec::new();
    for post in Post::query().order_by(Post::id.asc()).get().await? {
        for category in post.categories().query().order_by(Category::id.asc()).get().await? {
            let joined = post.categories().joined().find(category.id).await?;
            category_post.push(json!({
                "post_id": ids.post(Some(post.id)),
                "category_id": ids.category(Some(category.id)),
                "created_at": raw(joined.and_then(|row| row.join.created_at)),
            }));
        }
        for tag in post.tags().query().order_by(Tag::id.asc()).get().await? {
            let joined = post.tags().joined().find(tag.id).await?;
            post_tag.push(json!({
                "post_id": ids.post(Some(post.id)),
                "tag_id": ids.tag(Some(tag.id)),
                "created_at": raw(joined.and_then(|row| row.join.created_at)),
            }));
        }
    }

    assert_golden(
        "contract/wire.json",
        &json!({
            "events": events,
            "lifecycle": lifecycle,
            "publish_due": due,
            "errors": errors,
            "tree": { "ancestors": ancestors, "descendants": descendants },
            "scopes": scopes,
            "tags": tags,
            "first_tags": first_tags,
            "rendered": rendered,
            "posts": rows,
            "categories": categories,
            "pivots": { "category_post": category_post, "post_tag": post_tag },
        }),
    )
}
