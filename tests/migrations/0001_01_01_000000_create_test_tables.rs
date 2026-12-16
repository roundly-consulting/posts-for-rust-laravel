//! The host fixtures: `authors` (who write posts) and `readers` (who like and report them), as
//! the PHP twin's test case creates them.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("authors", |table| {
            table.id();
            table.string("name");
            table.timestamp("deleted_at").nullable();
        })
        .await?;
    tx.schema()
        .create("readers", |table| {
            table.id();
            table.string("name");
        })
        .await
}
