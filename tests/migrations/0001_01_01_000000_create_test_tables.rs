//! The host fixtures: `authors` (who write posts) and `readers` (who like and report them), as
//! the PHP twin's test case creates them.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("authors", |table| {
            table.id();
            table.string("name");
        })
        .await?;
    tx.schema()
        .create("readers", |table| {
            table.id();
            table.string("name");
        })
        .await
}
