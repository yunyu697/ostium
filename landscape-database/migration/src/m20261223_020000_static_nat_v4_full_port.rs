use sea_orm_migration::prelude::*;

use crate::tables::nat::StaticNatMappingV4Configs;

/// Marks the single catch-all DMZ row.
///
/// A DMZ is "forward every port the router does not need itself to one host",
/// which the dataplane cannot express with port pairs, so it needs its own
/// flag. It lives on the static mapping table on purpose: inbound forwarding
/// has exactly one effective path (the NAT4 static stage), and a separate DMZ
/// table would only add a second place to keep in sync.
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
                        ColumnDef::new(StaticNatMappingV4Configs::FullPort)
                            .boolean()
                            .not_null()
                            .default(false),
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
                    .drop_column(StaticNatMappingV4Configs::FullPort)
                    .to_owned(),
            )
            .await
    }
}
