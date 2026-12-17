# Changelog

All notable changes to `posts-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 roundly crates (toolkit, enums,
  sluggable, media-library, likes, reports, approvals).
- **Breaking:** `PostId` (the `ulid-ids` feature) and `AuthorId` (the `ulid-keys` feature) are
  `laravel::str::Ulid` instead of the toolkit's removed `LowerUlid`. Keys still bind, store and
  print lower case, read all upper or all lower case, and a mixed-case spelling is still refused.

## 0.1.0 - 2026-12-16

### Fixed

- Server-class sluggable and media errors (a database failure, a taken or locked slug, retries
  exhausted) answer 500 and are reported instead of a 422.
- Package writes run through sluggable's collision retry: a save that loses a slug race takes the
  next suffix.
- `posts()` returns an error outside an application instead of panicking.
- The due run never publishes a post trashed after it listed it.
- A failed media warm-up push no longer fails a publish; it is reported.
- Translation maps read leniently (`LocaleValues`): non-string values and PHP's `[]` no longer
  break a query.
- `Category::children()` orders by position, then key.
- `POSTS_SLUG_HISTORY=true` is refused at boot on uuid/ulid post builds.
- A fake's `draft()` builder runs its terminals on that fake (`PendingPost::via`), instead of the container's API, which wrote real rows.
- A `posts.seo` value that isn't a JSON object (`"x"`, `5`, `[]`) reads as an empty bag instead of failing every query.
- `sync_tags` on an unsaved post stores the post first instead of writing pivot rows for key 0; two concurrent syncs of the same new name share one tag.
- Publish, schedule and archive move nothing and fire no event for a post deleted meanwhile; a status change that fills a missing slug takes sluggable's collision retry.
- The reports moderation listener checks and moves the post under one row lock, so a post archived meanwhile is never revived to draft.
- The category cycle guard walks the parents with locking reads, so concurrent opposite moves can't close a loop.

### Added

- `trash()` / `restore()` on `Category` and `Tag`; `RoutedCategory` and `RoutedTag` bind by slug.

### Changed

- `PostFactory::for_author` returns a `Result` instead of panicking on a key that doesn't fit.
- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
  `Post`, `Category` and `Tag` implement the toolkit's `SoftDeletable` (`deleted_at`), which
  sluggable now requires, so the companion crates hide a trashed row where PHP's `SoftDeletes`
  scope does.
- With `ulid-ids` / `ulid-keys`, `PostId` / `AuthorId` are the toolkit's `LowerUlid`: the posts
  tables' ids and the author key are bound and stored lower case, as PHP's `HasUlids` writes them,
  so rows the PHP twin wrote match on PostgreSQL and SQLite. A ULID-keyed author model's key field
  is a `LowerUlid`. A ULID reads in lower or upper case; mixed case is now `UnsupportedKey`.
- `PostsServiceProvider::author::<M>()` requires the toolkit's `SoftDeletable` (re-exported): every
  author model adds `impl SoftDeletable for User {}`, or `const DELETED_AT` for a soft-deleted one.
  A trashed author is left out of the JSON-LD, as PHP's `morphTo` finds nothing for it.

### Added

- The Rust twin of `posts-for-laravel` 2.0.1: the same tables, slugs, meta tags, JSON-LD and media
  output (pinned by goldens generated from the PHP package).
- Per-locale posts with a draft → scheduled → published → archived lifecycle, each transition
  decided under a row lock; `posts:publish-scheduled` publishes due posts once, even when runs
  overlap.
- The `posts()` API, `PostsManager`, the actions, the `draft()` builder and a recording
  `PostsFake`; `PostPublished`, `PostScheduled`, `PostArchived` and `PostDrafted` events.
- Per-locale slugs with optional history redirects and a publish lock, `{post}` route binding by
  slug or key, and `find_by_slug`.
- Categories as a loop-free tree, tags found or created by name, and the `HasPosts` author trait.
- Meta tags and JSON-LD views, featured / gallery / inline `[media:UUID]` images with variant
  warm-up on publish, likes, and reports that archive or draft a post.
- `uuid-ids` / `ulid-ids` and `uuid-keys` / `ulid-keys` features for the posts tables' ids and
  the author key.
