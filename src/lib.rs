//! Posts for Laravel Rust: a multilingual, SEO-ready blog engine. Per-locale posts with a
//! publishing lifecycle (draft → scheduled → published → archived) decided under a row lock,
//! scheduled publishing that is safe under overlapping runs, per-locale slugs, categories as a
//! loop-free tree, tags, SEO meta tags and JSON-LD, featured / gallery / inline media, likes and
//! reports that take a post off the site.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`posts()`]: the facade stand-in, resolving the [`PostsApi`] contract from the container (a
//!   test can swap in [`PostsFake`]);
//! - [`PostsManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Register [`PostsServiceProvider`] (with sluggable, the media library, likes and reports) and
//! write a post:
//!
//! ```ignore
//! let post = posts().await?
//!     .draft()
//!     .title("en", "Hello World")
//!     .content("en", "<p>Hi.</p>")
//!     .tags(["rust", "laravel"])
//!     .publish(None)
//!     .await?;
//! ```
//!
//! Laravel Rust has no global scopes: `Post::query()` sees trashed rows too. The API's reads
//! filter them out; filter your own queries with [`Post::kept`].

use laravel::container::Inject;

pub mod actions;
mod authors;
mod builder;
mod commands;
mod config;
mod contract;
pub mod data;
mod enums;
mod error;
pub mod events;
mod fake;
mod integrations;
pub mod jobs;
mod keys;
mod listeners;
mod manager;
mod media;
mod models;
mod provider;
mod routing;
mod seo;
mod slugs;
mod tokens;
mod traits;
mod translations;

pub use authors::Authors;
pub use builder::PendingPost;
pub use config::{OnMissing, OnResolved, PostsConfig, SLUG_SOURCES};
pub use contract::PostsApi;
pub use enums::PostStatus;
pub use error::PostsError;
pub use fake::{PostsFake, RecordedPostCall};
pub use keys::{AuthorId, PostId, author_key_type, primary_key_type};
pub use manager::PostsManager;
pub use media::IMAGE_MIME_TYPES;
pub use models::{Category, CategoryFactory, CategoryPost, Post, PostFactory, PostTag, Tag, TagFactory};
pub use provider::PostsServiceProvider;
pub use routing::{RoutedCategory, RoutedPost, RoutedTag};
pub use seo::{iso8601, script_json};
pub use tokens::extract_uuids;
pub use traits::HasPosts;
pub use translations::{LocaleValues, Translatable, Translations, locale_map};

// Hosts name authors (`ModelRef`), implement or wrap the contract (`async_trait`) and read the
// status labels (`Helpers`) without adding the toolkit or the enums crate themselves.
pub use enums_for_rust_laravel::Helpers;
pub use package_toolkit_for_rust_laravel::async_trait;
/// The host-model soft-delete hook every author model registered with
/// [`PostsServiceProvider::author`] implements (`impl SoftDeletable for User {}`).
pub use package_toolkit_for_rust_laravel::database::SoftDeletable;
pub use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

/// The view namespace: `posts::meta`, `posts::json-ld`.
pub const NAMESPACE: &str = "posts";

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// Outside an application (it never panics there), or before the provider registered it.
pub async fn posts() -> laravel::Result<Inject<dyn PostsApi>> {
    package_toolkit_for_rust_laravel::app::resolve::<dyn PostsApi>().await
}
