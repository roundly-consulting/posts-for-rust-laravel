//! The slug definition posts, categories and tags share (the PHP twin's `PostSlugs`): a per-locale
//! `slug` map generated from a translatable source, filled for missing locales on every save, and,
//! while `POSTS_SLUGS_UNIQUE` is on, unique per locale against every row, trashed ones included,
//! which is exactly what the per-locale unique indexes the migrations build enforce.

use std::sync::Arc;

use laravel::db::AnyTransaction;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::{Column, Model};
use laravel::time::Timestamp;
use sluggable_for_rust_laravel::{
    ConfigSlugLocales, EmptySourcePolicy, Engine, LocaleFallback, ManualSlugPolicy, SlugDefinition, SlugIndexSpec,
    SlugLocales, SlugStorage, SluggableConfig, UpdatePolicy, plan,
};

use crate::config::PostsConfig;
use crate::translations::Translations;

/// The shared definition: `slug` from `source`, pinned to the shape the indexes have (unique per
/// locale, trashed rows included), so a host default can't make the definition and the index
/// disagree.
pub(crate) fn definition<M: Model>(
    slug: Column<M, Translations>,
    source: Column<M, Translations>,
    deleted_at: Column<M, Option<Timestamp>>,
) -> SlugDefinition<M> {
    let settings = PostsConfig::current();
    let fallback = settings.slug_fallback_locale();
    let definition = SlugDefinition::new(slug)
        .from(source)
        .separator(settings.slug_separator())
        .on_update(UpdatePolicy::IfEmpty)
        .manual(ManualSlugPolicy::Normalize)
        .when_empty_source(EmptySourcePolicy::Skip)
        .fallback_locale(Some(&fallback))
        .fallback(LocaleFallback::Any)
        .per_locale_uniqueness()
        .soft_deletes(deleted_at)
        .include_trashed(true);
    if settings.slugs_unique {
        definition.unique()
    } else {
        definition.not_unique()
    }
}

/// The settings of the running application's sluggable section, or its defaults.
fn sluggable_config() -> SluggableConfig {
    laravel::context::Context::current()
        .and_then(|_| laravel::config().get::<SluggableConfig>().cloned())
        .unwrap_or_else(SluggableConfig::defaults)
}

/// The locales slug maps use: the bound [`SlugLocales`], else sluggable's configured ones.
pub(crate) async fn locales() -> Arc<dyn SlugLocales> {
    if laravel::context::Context::current().is_some()
        && let Ok(bound) = laravel::resolve::<dyn SlugLocales>().await
    {
        return Arc::from(bound);
    }
    Arc::new(ConfigSlugLocales::new(sluggable_config()))
}

/// The create migrations' slug indexes (the PHP `PostSlugs::ensureIndexes`): one unique index per
/// supported locale on `slug`, trashed rows included, while `POSTS_SLUGS_UNIQUE` is on. Locales
/// added later get theirs from `sluggable:indexes`.
pub(crate) async fn ensure_indexes(tx: &mut AnyTransaction<'_>, table: &str) -> laravel::Result<()> {
    if !PostsConfig::current().slugs_unique {
        return Ok(());
    }
    let spec = SlugIndexSpec {
        table: table.to_owned(),
        column: "slug".to_owned(),
        storage: SlugStorage::LocaleMap,
        scope: Vec::new(),
        include_trashed: true,
        locales: locales().await.supported(),
        deleted_at: "deleted_at".to_owned(),
        max_length: usize::try_from(sluggable_config().max_length.get()).unwrap_or(255),
        connection: None,
    };
    let engine = Engine::of(tx.driver());
    for index in plan(&spec, engine).map_err(laravel::Error::from)? {
        for statement in index.statements {
            tx.query(AssertSqlSafe(statement)).unprepared().await?;
        }
    }
    Ok(())
}
