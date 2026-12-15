use axum::extract::State;
use landscape::sys_service::config_service::LandscapeConfigService;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::sys_config::{
    GetWebConfigResponse, UpdateWebConfigRequest, UpdateWebConfigResponse,
};

use crate::api::{JsonBody, LandscapeApiResp};
use crate::app::system_config::{SystemConfigChange, SystemConfigEditor};
use crate::error::{LandscapeApiError, LandscapeApiResult};

fn validate_ports(port: u16, https_port: u16) -> Result<(), String> {
    if port == 0 || https_port == 0 {
        return Err("端口必须在 1-65535 之间".to_string());
    }
    if port == https_port {
        return Err("HTTP 与 HTTPS 不能使用同一个端口".to_string());
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/config/edit/web",
    tag = "System Config",
    operation_id = "get_web_config",
    responses((status = 200, description = "Success", body = CommonApiResp<GetWebConfigResponse>))
)]
pub async fn get_web_config(
    State(config): State<LandscapeConfigService>,
) -> LandscapeApiResult<GetWebConfigResponse> {
    let (saved, hash) = config.get_web_config_from_file()?;
    let live = config.get_web_runtime_config();
    LandscapeApiResp::success(GetWebConfigResponse {
        port: saved.port.unwrap_or(live.port),
        https_port: saved.https_port.unwrap_or(live.https_port),
        live_port: live.port,
        live_https_port: live.https_port,
        hash,
    })
}

#[utoipa::path(
    post,
    path = "/config/edit/web",
    tag = "System Config",
    operation_id = "update_web_config",
    request_body = UpdateWebConfigRequest,
    responses(
        (status = 200, description = "Saved; restart required for new listeners", body = CommonApiResp<UpdateWebConfigResponse>),
        (status = 400, description = "Invalid ports"),
        (status = 409, description = "Configuration changed since it was read")
    )
)]
pub async fn update_web_config(
    State(editor): State<SystemConfigEditor>,
    JsonBody(payload): JsonBody<UpdateWebConfigRequest>,
) -> LandscapeApiResult<UpdateWebConfigResponse> {
    validate_ports(payload.port, payload.https_port)
        .map_err(LandscapeApiError::WebAccessValidation)?;
    editor.apply(SystemConfigChange::WebAccess(payload)).await?;
    LandscapeApiResp::success(UpdateWebConfigResponse { restart_required: true })
}
