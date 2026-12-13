use sea_orm_migration::prelude::*;

use crate::tables::nat::StaticNatMappingV4Configs;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(StaticNatMappingV4Configs::Table)
                    .add_column(
                        ColumnDef::new(StaticNatMappingV4Configs::SourceCidr).string().null(),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(StaticNatMappingV4Configs::Table)
                    .drop_column(StaticNatMappingV4Configs::SourceCidr)
                    .to_owned(),
            )
            .await
    }
}
