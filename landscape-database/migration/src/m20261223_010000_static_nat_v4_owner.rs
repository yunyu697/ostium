use sea_orm_migration::prelude::*;

use crate::tables::nat::StaticNatMappingV4Configs;

/// Which subsystem owns a static NAT4 rule.
///
/// Manual rules come from the port-forwarding page; `upnp` / `dmz` rules are
/// materialised by the UPnP IGD / DMZ services so that inbound forwarding keeps
/// a single dataplane source of truth (the NAT4 static stage) instead of a
/// second, silently-dead nft path.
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
                        ColumnDef::new(StaticNatMappingV4Configs::Owner)
                            .string()
                            .not_null()
                            .default("manual"),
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
                    .drop_column(StaticNatMappingV4Configs::Owner)
                    .to_owned(),
            )
            .await
    }
}
