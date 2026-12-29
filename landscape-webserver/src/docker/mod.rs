use axum::extract::{Path, State};

use bollard::{
    models::{ContainerCreateBody, ContainerSummary},
    query_parameters::{
        CreateContainerOptions, ListContainersOptions, RemoveContainerOptions,
        StartContainerOptions, StopContainerOptions,
    },
};

use image::get_docker_images_paths;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::{docker::DockerCmd, service::ServiceStatus};
use network::get_docker_networks_paths;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{JsonBody, LandscapeApiResp};
use crate::error::LandscapeApiResult;
use crate::{LandscapeApp, docker::error::DockerError};

pub mod error;
pub mod host;
mod image;
mod network;

pub fn get_docker_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(get_docker_status, start_docker_status, stop_docker_status))
        .routes(routes!(get_docker_host_status, run_docker_host_action))
        .routes(routes!(get_all_containers))
        .routes(routes!(run_container))
        .routes(routes!(run_cmd_container))
        .routes(routes!(start_container))
        .routes(routes!(stop_container))
        .routes(routes!(remove_container))
        .merge(get_docker_images_paths())
        .merge(get_docker_networks_paths())
}

/// `/apps` 的一条：Docker 是容器运行时，不在 `AppId` 闭集里，帧 f-t2 的「应用」组有这一行。
/// 只给状态；容器数由 `/docker/containers` 给，左栏读数分支已有，不在这里再算一遍。
pub(crate) async fn apps_entry() -> serde_json::Value {
    let (installed, version, active, enabled, socket) = host::apps_facts().await;
    serde_json::json!({
        "kind": "docker",
        "name": "Docker",
        "summary": "容器运行时",
        "configured": installed,
        "ready": socket,
        "enabled": enabled,
        "installed": installed,
        "running": active,
        "listening": socket,
        "version": version.unwrap_or_default(),
        "resource": serde_json::Value::Null,
        "minimal": false,
        "probes": Vec::<serde_json::Value>::new(),
    })
}

#[utoipa::path(
    get,
    path = "/host",
    tag = "Docker",
    operation_id = "get_docker_host_status",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<serde_json::Value>)))
)]
async fn get_docker_host_status(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<host::DockerHostStatus> {
    LandscapeApiResp::success(state.docker_host.status().await)
}

#[utoipa::path(
    post,
    path = "/host/{action}",
    tag = "Docker",
    operation_id = "run_docker_host_action",
    params(("action" = String, Path, description = "install | enable | disable | uninstall")),
    responses((status = 200, description = "Success", body = inline(CommonApiResp<serde_json::Value>)))
)]
async fn run_docker_host_action(
    State(state): State<LandscapeApp>,
    Path(action): Path<String>,
) -> LandscapeApiResult<host::DockerHostStatus> {
    let action = host::DockerHostAction::parse(&action).ok_or(DockerError::HostActionInvalid)?;
    let facts = host::read_facts().await;
    let busy = state.docker_host.is_busy();
    if !host::build_actions(&facts, busy).gate(action).available {
        return Err(DockerError::HostActionUnavailable.into());
    }
    state.docker_host.start(action, state.docker_service.clone())?;
    LandscapeApiResp::success(state.docker_host.status().await)
}

#[utoipa::path(
    get,
    path = "/service",
    tag = "Docker",
    operation_id = "get_docker_status",
    responses((status = 200, description = "Success", body = CommonApiResp<ServiceStatus>))
)]
async fn get_docker_status(State(state): State<LandscapeApp>) -> LandscapeApiResult<ServiceStatus> {
    LandscapeApiResp::success(state.docker_service.status().await)
}

#[utoipa::path(
    post,
    path = "/service",
    tag = "Docker",
    operation_id = "start_docker_status",
    responses((status = 200, description = "Success", body = CommonApiResp<ServiceStatus>))
)]
async fn start_docker_status(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<ServiceStatus> {
    state.docker_service.start_to_listen_event().await;
    LandscapeApiResp::success(state.docker_service.status().await)
}

#[utoipa::path(
    delete,
    path = "/service",
    tag = "Docker",
    operation_id = "stop_docker_status",
    responses((status = 200, description = "Success", body = CommonApiResp<ServiceStatus>))
)]
async fn stop_docker_status(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<ServiceStatus> {
    LandscapeApiResp::success(state.docker_service.stop().await)
}

#[utoipa::path(
    get,
    path = "/containers",
    tag = "Docker",
    operation_id = "get_all_containers",
    responses((status = 200, description = "Success", body = inline(CommonApiResp<serde_json::Value>)))
)]
async fn get_all_containers(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<ContainerSummary>> {
    let docker = state.docker_service.docker_client()?;
    let option = ListContainersOptions { all: true, ..Default::default() };
    let container_summarys =
        docker.list_containers(Some(option)).await.map_err(|_| DockerError::ListContainersError)?;

    LandscapeApiResp::success(container_summarys)
}

#[utoipa::path(
    post,
    path = "/containers/run/{container_name}",
    tag = "Docker",
    operation_id = "run_container",
    params(("container_name" = String, Path, description = "Container name")),
    request_body = serde_json::Value,
    responses((status = 200, description = "Success"))
)]
async fn run_container(
    State(state): State<LandscapeApp>,
    Path(container_name): Path<String>,
    JsonBody(container_config): JsonBody<ContainerCreateBody>,
) -> LandscapeApiResult<()> {
    let docker = state.docker_service.docker_client()?;
    if let Err(e) = &docker
        .create_container(
            Some(CreateContainerOptions {
                name: Some(container_name.clone()),
                platform: "".to_string(),
            }),
            container_config,
        )
        .await
    {
        tracing::error!("{:?}", e);
        Err(DockerError::CreateContainerError)?;
    } else {
        let query: Option<StartContainerOptions> = None;
        if let Err(e) = &docker.start_container(&container_name, query).await {
            tracing::error!("{:?}", e);
            Err(DockerError::StartContainerError)?;
        }
    }
    LandscapeApiResp::success(())
}

#[utoipa::path(
    post,
    path = "/containers/run_cmd",
    tag = "Docker",
    operation_id = "run_cmd_container",
    request_body = DockerCmd,
    responses((status = 200, description = "Success"))
)]
async fn run_cmd_container(
    State(state): State<LandscapeApp>,
    JsonBody(docker_cmd): JsonBody<DockerCmd>,
) -> LandscapeApiResult<()> {
    if docker_cmd.execute_docker_command(&state.home_path).await.is_err() {
        Err(DockerError::FailToRunContainerByCmd)?;
    }
    LandscapeApiResp::success(())
}

#[utoipa::path(
    post,
    path = "/containers/start/{container_name}",
    tag = "Docker",
    operation_id = "start_container",
    params(("container_name" = String, Path, description = "Container name")),
    responses((status = 200, description = "Success"))
)]
async fn start_container(
    State(state): State<LandscapeApp>,
    Path(container_name): Path<String>,
) -> LandscapeApiResult<()> {
    let docker = state.docker_service.docker_client()?;
    if let Err(e) = &docker.start_container(&container_name, None::<StartContainerOptions>).await {
        tracing::error!("{:?}", e);
        Err(DockerError::StartContainerError)?;
    }

    LandscapeApiResp::success(())
}

#[utoipa::path(
    post,
    path = "/containers/stop/{container_name}",
    tag = "Docker",
    operation_id = "stop_container",
    params(("container_name" = String, Path, description = "Container name")),
    responses((status = 200, description = "Success"))
)]
async fn stop_container(
    State(state): State<LandscapeApp>,
    Path(container_name): Path<String>,
) -> LandscapeApiResult<()> {
    let docker = state.docker_service.docker_client()?;
    if let Err(e) = &docker.stop_container(&container_name, None::<StopContainerOptions>).await {
        tracing::error!("{:?}", e);
        Err(DockerError::StopContainerError)?;
    }

    LandscapeApiResp::success(())
}

#[utoipa::path(
    post,
    path = "/containers/remove/{container_name}",
    tag = "Docker",
    operation_id = "remove_container",
    params(("container_name" = String, Path, description = "Container name")),
    responses((status = 200, description = "Success"))
)]
async fn remove_container(
    State(state): State<LandscapeApp>,
    Path(container_name): Path<String>,
) -> LandscapeApiResult<()> {
    let docker = state.docker_service.docker_client()?;
    let config = RemoveContainerOptions { force: true, v: false, link: false };
    if let Err(e) = &docker.remove_container(&container_name, Some(config)).await {
        tracing::error!("{:?}", e);
        Err(DockerError::FailToRemoveContainer)?;
    }

    LandscapeApiResp::success(())
}
