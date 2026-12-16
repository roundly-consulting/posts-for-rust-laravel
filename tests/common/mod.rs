//! Host fixtures with the PHP contract scenario's morph names (`AuthorTestModel`,
//! `ReaderTestModel`) and the test application: sluggable, the media library with posts
//! registered, approvals, likes, reports and the posts provider.

#![allow(dead_code, missing_docs)]

use std::sync::{LazyLock, Mutex};

use approvals_for_rust_laravel::ApprovalsServiceProvider;
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use likes_for_rust_laravel::{GivesLikes, LikesServiceProvider};
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use package_toolkit_for_rust_laravel::database::SoftDeletable;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use posts_for_rust_laravel::events::{PostArchived, PostDrafted, PostPublished, PostScheduled};
use posts_for_rust_laravel::{HasPosts, Post, PostsServiceProvider};
use reports_for_rust_laravel::ReportsServiceProvider;
use serde_json::Value;
use sluggable_for_rust_laravel::SluggableServiceProvider;

laravel::db::migrations!(pub fn fixture_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

#[model(table = "authors", morph = "AuthorTestModel")]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub deleted_at: Option<laravel::time::Timestamp>,
}

impl HasPosts for Author {}

/// Authors are soft-deleted (PHP `SoftDeletes`): a trashed one names no post.
impl SoftDeletable for Author {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

#[model(table = "readers", morph = "ReaderTestModel")]
pub struct Reader {
    pub id: i64,
    pub name: String,
}

impl GivesLikes for Reader {}

pub fn on_sqlite() -> bool {
    std::env::var("DB_CONNECTION").map_or(true, |connection| connection == "sqlite")
}

/// The providers around the posts one, the fixtures and `envs`.
pub fn base(envs: &[(&str, &str)]) -> ApplicationBuilder {
    testing_for_rust_laravel::app::configure(DIR, MediaLibraryServiceProvider::default().model::<Post>())
        .with_providers(|providers| {
            providers.add(SluggableServiceProvider);
            providers.add(ApprovalsServiceProvider::new());
            providers.add(LikesServiceProvider);
            providers.add(ReportsServiceProvider::new().reportable::<Post>());
        })
        .with_envs(environment(envs))
        .with_migrations(fixture_migrations())
        .refresh_database()
}

/// The test application with extra environment.
pub fn configure_with(envs: &[(&str, &str)]) -> ApplicationBuilder {
    base(envs).with_providers(|providers| {
        providers.add(PostsServiceProvider::new().author::<Author>());
    })
}

/// The database (in-memory SQLite unless the CI leg says otherwise), the `sync` queue, the
/// scenario's locales (`en`, `sk`), and `envs`.
pub fn environment(envs: &[(&str, &str)]) -> Vec<(String, String)> {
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
        ("SLUGGABLE_FALLBACK_LOCALE".to_owned(), "en".to_owned()),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    all
}

pub fn configure() -> ApplicationBuilder {
    configure_with(&[])
}

pub fn create() -> Application {
    configure().create()
}

pub fn create_with(envs: &[(&str, &str)]) -> Application {
    configure_with(envs).create()
}

pub fn r<M: laravel::model::Model<Key = i64>>(model: &M) -> ModelRef {
    ModelRef::new(M::META.morph, *M::META.key.get(model))
}

pub async fn author(name: &str) -> laravel::Result<Author> {
    create!(Author { name }).await
}

pub async fn reader(name: &str) -> laravel::Result<Reader> {
    create!(Reader { name }).await
}

/// JSON as PHP's `JSON_PRETTY_PRINT` writes it (four spaces), with the trailing newline.
pub fn php_json(value: &Value) -> String {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(value, &mut serializer).expect("serializes");
    String::from_utf8(out).expect("utf-8") + "\n"
}

/// The events the recording application dispatched, in order (one recording test per binary).
pub static EVENTS: LazyLock<Mutex<Vec<(String, String)>>> = LazyLock::new(Mutex::default);

fn push(name: &str, id: String) {
    if let Ok(mut events) = EVENTS.lock() {
        events.push((name.to_owned(), id));
    }
}

pub fn recorded() -> Vec<(String, String)> {
    EVENTS.lock().map_or_else(|_| Vec::new(), |events| events.clone())
}

pub fn clear_events() {
    if let Ok(mut events) = EVENTS.lock() {
        events.clear();
    }
}

/// Records every package event into [`EVENTS`] (name, post key).
pub fn recording(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_events(|events, _config| {
        events.listen(async |e: laravel::event::Event<PostPublished>| {
            push("PostPublished", e.post_id.to_string());
            Ok::<(), laravel::Error>(())
        });
        events.listen(async |e: laravel::event::Event<PostScheduled>| {
            push("PostScheduled", e.post_id.to_string());
            Ok::<(), laravel::Error>(())
        });
        events.listen(async |e: laravel::event::Event<PostArchived>| {
            push("PostArchived", e.post_id.to_string());
            Ok::<(), laravel::Error>(())
        });
        events.listen(async |e: laravel::event::Event<PostDrafted>| {
            push("PostDrafted", e.post_id.to_string());
            Ok::<(), laravel::Error>(())
        });
    })
}
