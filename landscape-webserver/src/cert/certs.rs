use axum::extract::State;
use landscape_common::api_response::LandscapeApiResp as CommonApiResp;
use landscape_common::cert::CertError;
use landscape_common::cert::order::{CertConfig, CertParsedInfo};
use landscape_common::cert::runtime::CertTaskProgress;
use landscape_common::config::ConfigId;
use landscape_common::service::controller::ConfigStoreController;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::LandscapeApp;
use crate::api::{ApiPath, JsonBody};
use crate::{api::LandscapeApiResp, error::LandscapeApiResult};

pub fn get_cert_paths() -> OpenApiRouter<LandscapeApp> {
    OpenApiRouter::new()
        .routes(routes!(list_certs, create_cert))
        .routes(routes!(get_cert, delete_cert))
        .routes(routes!(get_cert_info))
        .routes(routes!(list_cert_tasks))
        .routes(routes!(issue_cert))
        .routes(routes!(cancel_cert))
        .routes(routes!(revoke_cert))
        .routes(routes!(renew_cert))
}

#[utoipa::path(
    get,
    path = "/certs/tasks",
    tag = "Certificates",
    responses((status = 200, description = "In-flight issuance task progress", body = CommonApiResp<Vec<CertTaskProgress>>))
)]
async fn list_cert_tasks(
    State(state): State<LandscapeApp>,
) -> LandscapeApiResult<Vec<CertTaskProgress>> {
    LandscapeApiResp::success(state.managed.cert_service.task_progress_snapshot())
}

#[utoipa::path(
    get,
    path = "/certs",
    tag = "Certificates",
    responses((status = 200, description = "Success", body = CommonApiResp<Vec<CertConfig>>))
)]
async fn list_certs(State(state): State<LandscapeApp>) -> LandscapeApiResult<Vec<CertConfig>> {
    let mut result = state.managed.cert_service.list().await?;
    for cert in result.iter_mut() {
        fill_cert_validity(cert);
    }
    LandscapeApiResp::success(result)
}

/// 旧记录可能没存 `issued_at/expires_at`（早期版本只写 PEM），
/// 读到证书却显示「未知」是展示层的锅——证书本体就在库里，按 PEM 现算一次。
fn fill_cert_validity(cert: &mut CertConfig) {
    if cert.issued_at.is_some() && cert.expires_at.is_some() {
        return;
    }
    let Some(pem) = cert.certificate.as_deref() else {
        return;
    };
    let (issued_at, expires_at) = landscape_core::cert::parse_cert_validity_from_pem(pem);
    if cert.issued_at.is_none() {
        cert.issued_at = issued_at;
    }
    if cert.expires_at.is_none() {
        cert.expires_at = expires_at;
    }
}

#[utoipa::path(
    post,
    path = "/certs",
    tag = "Certificates",
    request_body = CertConfig,
    responses((status = 200, description = "Success", body = CommonApiResp<CertConfig>))
)]
async fn create_cert(
    State(state): State<LandscapeApp>,
    JsonBody(config): JsonBody<CertConfig>,
) -> LandscapeApiResult<CertConfig> {
    let result = state.managed.cert_service.create_or_update_cert(config).await?;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    get,
    path = "/certs/{id}",
    tag = "Certificates",
    params(("id" = Uuid, Path, description = "Certificate ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<CertConfig>),
        (status = 404, description = "Not found")
    )
)]
async fn get_cert(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<CertConfig> {
    let result = state.managed.cert_service.find_by_id(id).await?;
    if let Some(mut config) = result {
        fill_cert_validity(&mut config);
        LandscapeApiResp::success(config)
    } else {
        Err(CertError::CertNotFound(id))?
    }
}

#[utoipa::path(
    get,
    path = "/certs/{id}/info",
    tag = "Certificates",
    params(("id" = Uuid, Path, description = "Certificate ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<CertParsedInfo>),
        (status = 404, description = "Not found"),
        (status = 500, description = "Parse failed")
    )
)]
async fn get_cert_info(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<CertParsedInfo> {
    let result = state.managed.cert_service.get_cert_info(id).await?;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    delete,
    path = "/certs/{id}",
    tag = "Certificates",
    params(("id" = Uuid, Path, description = "Certificate ID")),
    responses(
        (status = 200, description = "Success"),
        (status = 404, description = "Not found")
    )
)]
async fn delete_cert(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<()> {
    state.managed.cert_service.delete_with_notify(id).await?;
    LandscapeApiResp::success(())
}

#[utoipa::path(
    post,
    path = "/certs/{id}/issue",
    tag = "Certificates",
    params(("id" = Uuid, Path, description = "Certificate ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<CertConfig>),
        (status = 404, description = "Not found"),
        (status = 500, description = "Issuance failed")
    )
)]
async fn issue_cert(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<CertConfig> {
    let result = state.managed.cert_service.issue_cert(id).await?;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    post,
    path = "/certs/{id}/cancel",
    tag = "Certificates",
    params(("id" = Uuid, Path, description = "Certificate ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<CertConfig>),
        (status = 404, description = "Not found"),
        (status = 409, description = "Invalid status transition")
    )
)]
async fn cancel_cert(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<CertConfig> {
    let result = state.managed.cert_service.cancel_cert(id).await?;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    post,
    path = "/certs/{id}/revoke",
    tag = "Certificates",
    params(("id" = Uuid, Path, description = "Certificate ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<CertConfig>),
        (status = 404, description = "Not found"),
        (status = 500, description = "Revocation failed")
    )
)]
async fn revoke_cert(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<CertConfig> {
    let result = state.managed.cert_service.revoke_cert(id).await?;
    LandscapeApiResp::success(result)
}

#[utoipa::path(
    post,
    path = "/certs/{id}/renew",
    tag = "Certificates",
    params(("id" = Uuid, Path, description = "Certificate ID")),
    responses(
        (status = 200, description = "Success", body = CommonApiResp<CertConfig>),
        (status = 404, description = "Not found"),
        (status = 500, description = "Renewal failed")
    )
)]
async fn renew_cert(
    State(state): State<LandscapeApp>,
    ApiPath(id): ApiPath<ConfigId>,
) -> LandscapeApiResult<CertConfig> {
    let result = state.managed.cert_service.renew_cert(id).await?;
    LandscapeApiResp::success(result)
}
