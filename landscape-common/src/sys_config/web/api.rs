use serde::{Deserialize, Serialize};

/// Saved `[web]` ports plus the ports the running process is actually bound to.
/// The two differ after a save and before the panel service restarts.
#[derive(Serialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct GetWebConfigResponse {
    pub port: u16,
    pub https_port: u16,
    pub live_port: u16,
    pub live_https_port: u16,
    pub hash: String,
}

#[derive(Deserialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct UpdateWebConfigRequest {
    pub port: u16,
    pub https_port: u16,
    pub expected_hash: String,
}

/// Ports are only bound at process start, so saving the `[web]` section cannot
/// change the current listener. The panel tells the operator a restart is
/// required instead of pretending the new ports are already live.
#[derive(Serialize, Debug, Clone)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct UpdateWebConfigResponse {
    pub restart_required: bool,
}
