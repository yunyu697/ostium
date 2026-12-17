//! Wave 0 平台层：服务应用外壳、Compose 工作负载、应用数据备份。
//!
//! 这一层不新增 `AppId`。服务应用按 Debian 包 + systemd unit 的约定管理，
//! Compose 工作负载按项目目录管理，应用备份只覆盖已有四个内置应用的数据目录。

pub mod adguard;
pub mod apt;
pub mod backup;
pub mod compose;
pub mod fail2ban;
pub mod mosquitto;
pub mod portal;
pub mod services;

use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;

pub fn get_platform_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(services::list_services))
        .routes(routes!(services::install_service))
        .routes(routes!(services::start_service))
        .routes(routes!(services::stop_service))
        .routes(routes!(services::uninstall_service))
        .routes(routes!(services::service_logs))
        .routes(routes!(compose::list_workloads))
        .routes(routes!(compose::create_workload))
        .routes(routes!(compose::workload_action))
        .routes(routes!(compose::workload_logs))
        .routes(routes!(compose::delete_workload))
        .routes(routes!(backup::list_backups))
        .routes(routes!(backup::create_backup))
        .routes(routes!(backup::restore_backup))
        .routes(routes!(backup::download_backup))
        .merge(portal::get_portal_api_paths())
        .merge(adguard::get_adguard_paths())
        .merge(mosquitto::get_mosquitto_paths())
        .merge(fail2ban::get_fail2ban_paths())
}
