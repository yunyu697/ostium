use landscape_macro::LdApiError;

/// 接口域错误。
///
/// 只在「命令类」接口上使用：目标是改状态、改配置，对象不存在就必须让调用方看见失败。
/// 删除/清理类接口保持幂等 200，不要往这里塞。
#[derive(thiserror::Error, Debug, LdApiError)]
#[api_error(crate_path = "crate")]
pub enum IfaceError {
    #[error("interface '{iface_name}' not found")]
    #[api_error(id = "iface.not_found", status = 404)]
    NotFound { iface_name: String },
}
