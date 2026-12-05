//! The tags (the PHP twin's `create_post_tags_table`): a per-locale name and slug, soft-deleted,
//! with one unique slug index per supported locale.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("post_tags", |table| {
            #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
            table.id();
            #[cfg(feature = "ulid-ids")]
            table.ulid("id").primary();
            #[cfg(feature = "uuid-ids")]
            table.uuid("id").primary();
            table.jsonb("name").nullable();
            table.jsonb("slug").nullable();
            table.timestamps();
            table.soft_deletes();
        })
        .await?;
    crate::slugs::ensure_indexes(tx, "post_tags").await
}
