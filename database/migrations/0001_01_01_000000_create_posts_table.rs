//! The posts (the PHP twin's `create_posts_table`): status, publish date, the per-locale JSON
//! fields, the non-translatable SEO bag and the author morph, soft-deleted, with one unique slug
//! index per supported locale.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let nullable = crate::config::PostsConfig::current().author_nullable;
    tx.schema()
        .create("posts", |table| {
            // The table's own key (`POSTS_PRIMARY_KEY_TYPE`), chosen by the crate features.
            #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
            table.id();
            #[cfg(feature = "ulid-ids")]
            table.ulid("id").primary();
            #[cfg(feature = "uuid-ids")]
            table.uuid("id").primary();
            table.string("status").default("draft").index();
            table.timestamp("published_at").nullable().index();
            for column in ["title", "slug", "perex", "content", "meta_title", "meta_description", "seo"] {
                table.jsonb(column).nullable();
            }
            // The author's key (`POSTS_KEY_TYPE`), chosen by the crate features; required with
            // `POSTS_AUTHOR_NULLABLE=false`.
            let author_type = table.string("author_type");
            if nullable {
                author_type.nullable();
            }
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            let author_id = table.big_integer("author_id").unsigned();
            #[cfg(feature = "ulid-keys")]
            let author_id = table.ulid("author_id");
            #[cfg(feature = "uuid-keys")]
            let author_id = table.uuid("author_id");
            if nullable {
                author_id.nullable();
            }
            table.index(["author_type", "author_id"]);
            table.timestamps();
            table.soft_deletes();
        })
        .await?;
    crate::slugs::ensure_indexes(tx, "posts").await
}
