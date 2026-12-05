//! The categories (the PHP twin's `create_post_categories_table`): a tree through `parent_id`, a
//! per-locale name and slug, and a position, soft-deleted, with one unique slug index per
//! supported locale.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("post_categories", |table| {
            #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
            table.id();
            #[cfg(feature = "ulid-ids")]
            table.ulid("id").primary();
            #[cfg(feature = "uuid-ids")]
            table.uuid("id").primary();
            // Self-referential: it tracks the primary key above, or the tree breaks.
            #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
            table.big_integer("parent_id").unsigned().nullable().index();
            #[cfg(feature = "ulid-ids")]
            table.ulid("parent_id").nullable().index();
            #[cfg(feature = "uuid-ids")]
            table.uuid("parent_id").nullable().index();
            table.jsonb("name").nullable();
            table.jsonb("slug").nullable();
            table.integer("position").unsigned().default("0");
            table.timestamps();
            table.soft_deletes();
        })
        .await?;
    crate::slugs::ensure_indexes(tx, "post_categories").await
}
