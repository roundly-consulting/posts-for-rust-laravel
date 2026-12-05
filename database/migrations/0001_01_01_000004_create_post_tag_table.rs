//! The posts ↔ tags pivot (the PHP twin's `create_post_tag_table`).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("post_tag", |table| {
            for column in ["post_id", "tag_id"] {
                #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
                table.big_integer(column).unsigned().index();
                #[cfg(feature = "ulid-ids")]
                table.ulid(column).index();
                #[cfg(feature = "uuid-ids")]
                table.uuid(column).index();
            }
            table.timestamps();
            table.primary(["post_id", "tag_id"]);
        })
        .await
}
