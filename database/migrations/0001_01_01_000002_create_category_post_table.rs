//! The posts ↔ categories pivot (the PHP twin's `create_category_post_table`).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("category_post", |table| {
            // Both sides reference the posts tables' own keys (`POSTS_PRIMARY_KEY_TYPE`).
            for column in ["post_id", "category_id"] {
                #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
                table.big_integer(column).unsigned().index();
                #[cfg(feature = "ulid-ids")]
                table.ulid(column).index();
                #[cfg(feature = "uuid-ids")]
                table.uuid(column).index();
            }
            table.timestamps();
            table.primary(["post_id", "category_id"]);
        })
        .await
}
