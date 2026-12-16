<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/posts-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=posts-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/posts-for-rust-laravel/main/art/hero.png" alt="Posts for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/posts-for-rust-laravel"><img src="https://img.shields.io/crates/v/posts-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/posts-for-rust-laravel"><img src="https://img.shields.io/docsrs/posts-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/posts-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/posts-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/posts-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/posts-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=posts-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Posts for Rust Laravel

A multilingual, SEO-ready blog engine for Laravel Rust: per-locale posts with drafts, scheduling and
publishing, slugs, categories, tags, meta tags and JSON-LD, media, likes and reports. The Rust twin of
[posts-for-laravel](https://github.com/roundly-consulting/posts-for-laravel): same tables, same
rules, same output.

## Installation

Requires Rust 1.99 and Laravel Rust 0.3.

```bash
cargo add posts-for-rust-laravel
cargo add sluggable-for-rust-laravel
cargo add media-library-for-rust-laravel
cargo add likes-for-rust-laravel
cargo add reports-for-rust-laravel
cargo add approvals-for-rust-laravel          # reports moderate through approvals
cargo add package-toolkit-for-rust-laravel    # locale::set, to read another language
```

`ModelRef`, `RefKey`, `SoftDeletable`, `async_trait` and the enums' `Helpers` are re-exported at the
crate root.

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql`
or `database-sqlite`) completes the build.

## Usage

Register the providers (posts get their slugs from sluggable, store their images with the media
library, and are likeable and reportable, which moderates through approvals), naming your author
models:

```rust
use posts_for_rust_laravel::{HasPosts, Post, PostsServiceProvider, SoftDeletable};

impl HasPosts for User {}
impl SoftDeletable for User {} // or `const DELETED_AT` for a soft-deleted model

Application::configure().with_providers(|providers| {
    providers.add(SluggableServiceProvider::default());
    providers.add(MediaLibraryServiceProvider::default().model::<Post>());
    providers.add(LikesServiceProvider);
    providers.add(ApprovalsServiceProvider::new()); // reports moderate through approvals
    providers.add(ReportsServiceProvider::new().reportable::<Post>());
    providers.add(PostsServiceProvider::new().author::<User>());
});
```

Then write, schedule and read:

```rust
use posts_for_rust_laravel::posts;

let post = posts().await?
    .draft()
    .title("en", "Hello World")
    .title("sk", "Ahoj svet")
    .content("en", "<p>Our first post.</p>")
    .by(ModelRef::of(&user))
    .tags(["rust", "laravel"])
    .schedule(next_monday)
    .await?;                                              // the posts:publish-scheduled command publishes it

posts().await?.find_by_slug("ahoj-svet", None).await?;   // a slug in any locale
posts().await?.published().get().await?;                // live posts only, never trashed ones
post.render_meta_tags().await?;                          // <title>, Open Graph and Twitter tags
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/posts-for-rust-laravel](https://roundly-consulting.com/open-source/docs/posts-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=posts-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=posts-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=posts-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
