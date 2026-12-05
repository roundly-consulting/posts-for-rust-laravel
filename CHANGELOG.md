# Changelog

All notable changes to `posts-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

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
