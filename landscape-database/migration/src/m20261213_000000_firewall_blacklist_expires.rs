use sea_orm_migration::prelude::*;

use crate::tables::firewall_blacklist::FirewallBlacklistConfigs;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(FirewallBlacklistConfigs::Table)
                    .add_column(ColumnDef::new(FirewallBlacklistConfigs::ExpiresAt).double().null())
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(FirewallBlacklistConfigs::Table)
                    .drop_column(FirewallBlacklistConfigs::ExpiresAt)
                    .to_owned(),
            )
            .await
    }
}
