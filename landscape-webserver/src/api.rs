use axum::{
    Json,
    extract::{FromRequest, FromRequestParts, Request},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use landscape_common::api_response::LandscapeApiResp as CommonLandscapeApiResp;
use serde::{Serialize, de::DeserializeOwned};

use crate::error::LandscapeApiError;

#[derive(utoipa::ToSchema)]
#[allow(dead_code)]
pub struct UploadFileForm {
    #[schema(value_type = String, format = Binary)]
    pub file: String,
}

#[derive(Debug, Serialize, Default, Clone)]
pub struct LandscapeApiResp<T>(pub CommonLandscapeApiResp<T>);

impl<T> LandscapeApiResp<T> {
    pub fn success(data: T) -> Result<LandscapeApiResp<T>, LandscapeApiError> {
        Ok(Self(CommonLandscapeApiResp::success(data)))
    }
}

impl<T: Serialize> IntoResponse for LandscapeApiResp<T> {
    fn into_response(self) -> Response {
        (StatusCode::OK, Json(self.0)).into_response()
    }
}

/// Custom JSON extractor that converts deserialization errors into
/// `LandscapeApiError` so the response is always JSON.
pub struct JsonBody<T>(pub T);

impl<S, T> FromRequest<S> for JsonBody<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = LandscapeApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(JsonBody(value)),
            Err(rejection) => Err(LandscapeApiError::JsonRejection(rejection)),
        }
    }
}

/// `Path` 的包装：路径参数解析失败也走 `LandscapeApiError`，
/// 这样 `/{a}/boot/{true|false}` 这类带类型的路径段不会把框架原文当响应体吐给客户端。
pub struct ApiPath<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiPath<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = LandscapeApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        match axum::extract::Path::<T>::from_request_parts(parts, state).await {
            Ok(axum::extract::Path(value)) => Ok(ApiPath(value)),
            Err(rejection) => Err(LandscapeApiError::PathRejection(rejection)),
        }
    }
}

/// `Query` 的包装：查询参数（`?limit=abc` 这种）解析失败也走 `LandscapeApiError`，
/// 否则 axum 会回一句纯文本 `Failed to deserialize query string: …`。
pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = LandscapeApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        match axum::extract::Query::<T>::from_request_parts(parts, state).await {
            Ok(axum::extract::Query(value)) => Ok(ApiQuery(value)),
            Err(rejection) => Err(LandscapeApiError::QueryRejection(rejection)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::routing::{get, post};
    use serde::Deserialize;
    use tower::ServiceExt;

    #[derive(Deserialize)]
    struct LimitQuery {
        limit: usize,
    }

    /// 路径里写了框架认不出的取值时，响应必须是本项目的 JSON 信封，
    /// 而不是 axum 的纯文本 400（原文形如 `Cannot parse value at index 1`）。
    #[tokio::test]
    async fn bad_path_param_returns_domain_envelope() {
        let app = axum::Router::new().route(
            "/x/{iface}/boot/{status}",
            post(|ApiPath((_iface, _status)): ApiPath<(String, bool)>| async { "ok" }),
        );

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/x/br-lan/boot/True")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error_id"], "request.invalid_path");
        let message = body["message"].as_str().unwrap();
        assert!(!message.contains("Cannot parse"), "framework wording leaked: {message}");
    }

    /// 合法取值不能被这层包装拦住 —— 反证上一条测的是解析失败而不是路由失败。
    #[tokio::test]
    async fn good_path_param_still_reaches_handler() {
        let app = axum::Router::new().route(
            "/x/{iface}/boot/{status}",
            post(|ApiPath((iface, status)): ApiPath<(String, bool)>| async move {
                format!("{iface}:{status}")
            }),
        );

        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/x/br-lan/boot/true")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        assert_eq!(bytes.as_ref(), b"br-lan:true");
    }

    /// `?limit=abc` 这类查询参数错误也必须是 JSON 信封 + 领域码，不能是框架纯文本。
    #[tokio::test]
    async fn bad_query_param_returns_domain_envelope() {
        let app = axum::Router::new().route(
            "/list",
            get(|ApiQuery(q): ApiQuery<LimitQuery>| async move { q.limit.to_string() }),
        );

        let response = app
            .oneshot(Request::builder().uri("/list?limit=abc").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error_id"], "request.invalid_query");
        let message = body["message"].as_str().unwrap();
        assert!(!message.contains("deserialize"), "framework wording leaked: {message}");
    }

    /// 合法查询参数不能被这层包装拦住（反证上一条测的是解析失败，不是路由错）。
    #[tokio::test]
    async fn good_query_param_still_reaches_handler() {
        let app = axum::Router::new().route(
            "/list",
            get(|ApiQuery(q): ApiQuery<LimitQuery>| async move { q.limit.to_string() }),
        );

        let response = app
            .oneshot(Request::builder().uri("/list?limit=20").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        assert_eq!(bytes.as_ref(), b"20");
    }
}
