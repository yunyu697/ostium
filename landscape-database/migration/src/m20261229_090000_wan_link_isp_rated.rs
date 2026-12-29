use sea_orm_migration::{prelude::*, schema::*};

use crate::tables::wan_link::WanLinks;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// 左栏链路行 `WAN1 电信 1000M` 的后两段（运营商、额定带宽）。
/// 两列都带默认值：老库里的链路一律显示成「未填」，不给它们编数。
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // SQLite 没有 `ADD COLUMN IF NOT EXISTS`：先探列，重跑也干净。
        if !manager.has_column("wan_links", "isp").await? {
            manager
                .alter_table(
                    Table::alter()
                        .table(WanLinks::Table)
                        .add_column(string(WanLinks::Isp).not_null().default(""))
                        .to_owned(),
                )
                .await?;
        }
        if !manager.has_column("wan_links", "rated_mbps").await? {
            manager
                .alter_table(
                    Table::alter()
                        .table(WanLinks::Table)
                        .add_column(integer(WanLinks::RatedMbps).not_null().default(0))
                        .to_owned(),
                )
                .await?;
        }

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if manager.has_column("wan_links", "rated_mbps").await? {
            manager
                .alter_table(
                    Table::alter()
                        .table(WanLinks::Table)
                        .drop_column(WanLinks::RatedMbps)
                        .to_owned(),
                )
                .await?;
        }
        if manager.has_column("wan_links", "isp").await? {
            manager
                .alter_table(
                    Table::alter().table(WanLinks::Table).drop_column(WanLinks::Isp).to_owned(),
                )
                .await?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sea_orm_migration::sea_orm::{ConnectionTrait, Database, DbBackend, Statement};

    use super::*;

    async fn test_db() -> sea_orm_migration::sea_orm::DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(
                r#"
                CREATE TABLE wan_links (
                    id TEXT PRIMARY KEY NOT NULL,
                    name TEXT NOT NULL DEFAULT '',
                    attach_iface_name TEXT NOT NULL,
                    link_chain_id INTEGER NOT NULL DEFAULT 0,
                    kind TEXT NOT NULL,
                    v4 TEXT NOT NULL,
                    pd TEXT NOT NULL,
                    nat TEXT NOT NULL,
                    firewall TEXT NOT NULL,
                    mss TEXT NOT NULL,
                    health_check TEXT NOT NULL DEFAULT '{}',
                    update_at REAL NOT NULL DEFAULT 0
                );
                INSERT INTO wan_links (id, name, attach_iface_name, kind, v4, pd, nat, firewall, mss, update_at)
                VALUES
                    ('00000000-0000-0000-0000-000000000001', 'wan0', 'wan0', '{"t":"ethernet"}', '{}', '{}', '{}', '{}', '{}', 1.0);
                "#,
            )
            .await
            .unwrap();
        database
    }

    async fn row_values(
        db: &sea_orm_migration::sea_orm::DatabaseConnection,
    ) -> Option<(String, i64)> {
        let row = db
            .query_one(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT isp, rated_mbps FROM wan_links".to_string(),
            ))
            .await
            .ok()??;
        Some((row.try_get_by_index::<String>(0).ok()?, row.try_get_by_index::<i64>(1).ok()?))
    }

    #[tokio::test]
    async fn existing_rows_get_unset_defaults() {
        let db = test_db().await;

        Migration.up(&SchemaManager::new(&db)).await.unwrap();

        let (isp, rated) = row_values(&db).await.expect("columns exist after up");
        assert_eq!(isp, "");
        assert_eq!(rated, 0, "0 means unset, not a made-up bandwidth");
    }

    #[tokio::test]
    async fn up_is_idempotent_and_down_up_roundtrip_keeps_rows() {
        let db = test_db().await;
        let manager = SchemaManager::new(&db);

        Migration.up(&manager).await.unwrap();
        Migration.up(&manager).await.unwrap();
        Migration.down(&manager).await.unwrap();
        assert_eq!(row_values(&db).await, None, "columns dropped by down()");
        Migration.up(&manager).await.unwrap();

        let count: i64 = db
            .query_one(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT COUNT(*) FROM wan_links".to_string(),
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get_by_index(0)
            .unwrap();
        assert_eq!(count, 1, "rows survive the roundtrip");
    }
}
