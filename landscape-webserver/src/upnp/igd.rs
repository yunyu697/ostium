//! IGD 的 HTTP 面：设备描述、SCPD、SOAP 控制点。
//!
//! 这一组路由挂在**非鉴权层**（`/upnp/*`），因为 UPnP 客户端不会带 Bearer token。
//! 鉴权用另一种方式补回来：只接受来自 LAN 网段（或本机回环）的来源，
//! 并且映射目标固定为来源自己——不允许替别人开洞。

use std::net::{IpAddr, SocketAddr};

use axum::Router;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};

use landscape_common::config_service::static_nat::config4::StaticNatMappingV4Config;
use landscape_common::sys_service::route_service::RouteOwner;

use landscape_common::service::controller::ConfigStoreController;

use crate::LandscapeApp;
use crate::upnp::api::manual_rules;
use crate::upnp::desc::{self, root_desc_xml};
use crate::upnp::service::AddMappingError;
use crate::upnp::soap::{self, SERVICE_TYPE, SoapCall, SoapError};
use crate::upnp::{MappingRequest, UpnpMapping, UpnpProtocol, UpnpReject, normalize_peer};

/// SCPD 只列我们真的实现的八个动作；多列一个就是给客户端一个 501。
const SCPD_XML: &str = r#"<?xml version="1.0"?>
<scpd xmlns="urn:schemas-upnp-org:service-1-0">
  <specVersion><major>1</major><minor>0</minor></specVersion>
  <actionList>
    <action><name>GetExternalIPAddress</name></action>
    <action>
      <name>AddPortMapping</name>
      <argumentList>
        <argument><name>NewRemoteHost</name><direction>in</direction><relatedStateVariable>RemoteHost</relatedStateVariable></argument>
        <argument><name>NewExternalPort</name><direction>in</direction><relatedStateVariable>ExternalPort</relatedStateVariable></argument>
        <argument><name>NewProtocol</name><direction>in</direction><relatedStateVariable>PortMappingProtocol</relatedStateVariable></argument>
        <argument><name>NewInternalPort</name><direction>in</direction><relatedStateVariable>InternalPort</relatedStateVariable></argument>
        <argument><name>NewInternalClient</name><direction>in</direction><relatedStateVariable>InternalClient</relatedStateVariable></argument>
        <argument><name>NewEnabled</name><direction>in</direction><relatedStateVariable>PortMappingEnabled</relatedStateVariable></argument>
        <argument><name>NewPortMappingDescription</name><direction>in</direction><relatedStateVariable>PortMappingDescription</relatedStateVariable></argument>
        <argument><name>NewLeaseDuration</name><direction>in</direction><relatedStateVariable>PortMappingLeaseDuration</relatedStateVariable></argument>
      </argumentList>
    </action>
    <action><name>AddAnyPortMapping</name></action>
    <action><name>DeletePortMapping</name></action>
    <action><name>GetGenericPortMappingEntry</name></action>
    <action><name>GetSpecificPortMappingEntry</name></action>
    <action><name>GetStatusInfo</name></action>
    <action><name>GetConnectionTypeInfo</name></action>
  </actionList>
</scpd>
"#;

pub fn get_igd_router() -> Router<LandscapeApp> {
    Router::new()
        .route(desc::ROOT_DESC_PATH, get(root_desc))
        .route(desc::SCPD_PATH, get(scpd))
        .route(desc::CONTROL_PATH, post(control))
}

/// 只认 LAN 侧来源。回环放行是为了在机器上直接 curl 验收。
async fn from_lan(state: &LandscapeApp, peer: IpAddr) -> bool {
    // 双栈监听下 IPv4 客户端是 `::ffff:` 形式，必须先归一化，
    // 否则 `is_loopback()` 与 IPv4 网段判断全部失效。
    let peer = normalize_peer(peer);
    if peer.is_loopback() {
        return true;
    }
    let IpAddr::V4(peer) = peer else { return false };
    state
        .route_service
        .get_ipv4_lan_cidrs()
        .await
        .into_iter()
        .any(|(network, prefix)| crate::upnp::ipv4_in_cidr(peer, network, prefix))
}

fn base_url(headers: &HeaderMap) -> String {
    match headers.get(header::HOST).and_then(|value| value.to_str().ok()) {
        Some(host) if !host.is_empty() => format!("https://{host}"),
        // 没有 Host 头（HTTP/1.0 手工请求）时给个占位，客户端会以 LOCATION 为准。
        _ => "https://127.0.0.1".to_string(),
    }
}

async fn root_desc(
    State(state): State<LandscapeApp>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !from_lan(&state, peer.ip()).await {
        return StatusCode::FORBIDDEN.into_response();
    }
    let xml = root_desc_xml(&state.upnp.udn(), &base_url(&headers), "Ostium Router");
    (StatusCode::OK, [(header::CONTENT_TYPE, "text/xml; charset=\"utf-8\"")], xml).into_response()
}

async fn scpd() -> Response {
    (StatusCode::OK, [(header::CONTENT_TYPE, "text/xml; charset=\"utf-8\"")], SCPD_XML)
        .into_response()
}

async fn control(
    State(state): State<LandscapeApp>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: String,
) -> Response {
    // 入口就归一化一次：`from_lan` 放行之后再交给 `dispatch` 的必须已经是
    // IPv4，否则 `client_ip_of` 里的 `let IpAddr::V4(..)` 会把 LAN 客户端
    // 判成「不在 LAN」（220 实测：双栈监听下 SOAP 一律 606）。
    let peer = normalize_peer(peer.ip());
    if !from_lan(&state, peer).await {
        return StatusCode::FORBIDDEN.into_response();
    }

    let soap_action = headers.get("soapaction").and_then(|value| value.to_str().ok());
    let call = match soap::parse_call(soap_action, &body) {
        Ok(call) => call,
        Err(err) => return soap_fault(err.igd_code(), &err.message()),
    };

    match dispatch(&state, peer, &call).await {
        Ok(args) => soap_ok(&call.action, args),
        Err(fault) => soap_fault(fault.0, &fault.1),
    }
}

/// SOAP 失败：(errorCode, description)
type Fault = (u16, String);

/// 必填参数缺失：统一走 `SoapError::MissingArgument`，错误码与文案只有一处定义。
fn missing(name: &'static str) -> Fault {
    let err = SoapError::MissingArgument(name);
    (err.igd_code(), err.message())
}

fn soap_ok(action: &str, args: Vec<(&str, String)>) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/xml; charset=\"utf-8\"")],
        soap::action_response(SERVICE_TYPE, action, &args),
    )
        .into_response()
}

fn soap_fault(code: u16, description: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(header::CONTENT_TYPE, "text/xml; charset=\"utf-8\"")],
        soap::fault(code, description),
    )
        .into_response()
}

async fn dispatch(
    state: &LandscapeApp,
    peer: IpAddr,
    call: &SoapCall,
) -> Result<Vec<(&'static str, String)>, Fault> {
    let enabled = state.upnp.config().await.enabled;
    if !enabled && call.action != "GetExternalIPAddress" {
        return Err((UpnpReject::Disabled.igd_code(), UpnpReject::Disabled.message().to_string()));
    }

    match call.action.as_str() {
        "GetExternalIPAddress" => {
            Ok(vec![("NewExternalIPAddress", external_ipv4(state).await.unwrap_or_default())])
        }
        "GetStatusInfo" => Ok(vec![
            ("NewConnectionStatus", "Connected".to_string()),
            ("NewLastConnectionError", "ERROR_NONE".to_string()),
            ("NewUptime", "0".to_string()),
        ]),
        "GetConnectionTypeInfo" => Ok(vec![
            ("NewConnectionType", "IP_Routed".to_string()),
            ("NewPossibleConnectionTypes", "IP_Routed".to_string()),
        ]),
        "AddPortMapping" => add_mapping(state, peer, call, false).await,
        "AddAnyPortMapping" => add_mapping(state, peer, call, true).await,
        "DeletePortMapping" => delete_mapping(state, call).await,
        "GetGenericPortMappingEntry" => generic_entry(state, call).await,
        "GetSpecificPortMappingEntry" => specific_entry(state, call).await,
        other => Err((401, format!("Invalid Action: {other}"))),
    }
}

/// `NewInternalClient` 必须就是来源自己：替别人开洞是 UPnP 最经典的被滥用路径。
fn client_ip_of(peer: IpAddr, call: &SoapCall) -> Result<IpAddr, Fault> {
    let claimed = call.arg("NewInternalClient").unwrap_or_default().trim();
    let IpAddr::V4(peer_v4) = peer else {
        return Err((
            UpnpReject::NotLanClient.igd_code(),
            UpnpReject::NotLanClient.message().into(),
        ));
    };
    if claimed.is_empty() {
        return Ok(IpAddr::V4(peer_v4));
    }
    match claimed.parse::<IpAddr>() {
        Ok(ip) if ip == peer => Ok(ip),
        Ok(_) => Err((
            UpnpReject::NotLanClient.igd_code(),
            "NewInternalClient must be the caller itself".to_string(),
        )),
        Err(_) => Err((402, "Invalid Args: NewInternalClient is not an address".to_string())),
    }
}

async fn add_mapping(
    state: &LandscapeApp,
    peer: IpAddr,
    call: &SoapCall,
    pick_any_port: bool,
) -> Result<Vec<(&'static str, String)>, Fault> {
    let client_ip = client_ip_of(peer, call)?;
    let IpAddr::V4(client_ip) = client_ip else {
        return Err((
            UpnpReject::NotLanClient.igd_code(),
            UpnpReject::NotLanClient.message().into(),
        ));
    };

    let external_port =
        call.arg_u16("NewExternalPort").ok_or_else(|| missing("NewExternalPort"))?;
    let internal_port =
        call.arg_u16("NewInternalPort").ok_or_else(|| missing("NewInternalPort"))?;
    let protocol_raw = call.arg("NewProtocol").unwrap_or_default();
    let protocol = UpnpProtocol::from_igd(protocol_raw).ok_or_else(|| missing("NewProtocol"))?;
    let lease = call.arg_u32("NewLeaseDuration").unwrap_or(0);
    let description = call
        .arg("NewPortMappingDescription")
        .or_else(|| call.arg("NewDescription"))
        .unwrap_or("")
        .to_string();
    if call.arg("NewEnabled").map(|raw| raw.trim() == "0").unwrap_or(false) {
        return Err((402, "Invalid Args: NewEnabled=0 is not supported".to_string()));
    }

    let mut request = MappingRequest {
        client_ip,
        external_port,
        internal_port,
        protocol,
        description,
        lease_secs: lease,
    };

    let lan_cidrs = state.route_service.get_ipv4_lan_cidrs().await;
    let manual = manual_rules(state).await.map_err(|err| (501, err.to_string()))?;

    let mut result = try_add(state, &request, &lan_cidrs, &manual).await;
    if pick_any_port && matches!(&result, Err(AddMappingError::Rejected(UpnpReject::Conflict))) {
        // AddAnyPortMapping：外部端口被占时由服务端挑一个空闲端口。
        let used = state.upnp.mappings().await;
        if let Some(free) = (external_port.max(crate::upnp::MIN_EXTERNAL_PORT)..=65535u16)
            .find(|port| !used.iter().any(|m| m.external_port == *port && m.protocol == protocol))
        {
            request.external_port = free;
            result = try_add(state, &request, &lan_cidrs, &manual).await;
        }
    }

    match result {
        Ok(mapping) => {
            if pick_any_port {
                Ok(vec![("NewReservedPort", mapping.external_port.to_string())])
            } else {
                Ok(vec![])
            }
        }
        Err(err) => Err((err.igd_code(), err.message())),
    }
}

pub(super) async fn try_add(
    state: &LandscapeApp,
    request: &MappingRequest,
    lan_cidrs: &[(std::net::Ipv4Addr, u8)],
    manual: &[StaticNatMappingV4Config],
) -> Result<UpnpMapping, AddMappingError> {
    let service = state.managed.static_nat4_mapping_service.clone();
    let deleter = state.managed.static_nat4_mapping_service.clone();
    state
        .upnp
        .add_mapping(
            request.clone(),
            lan_cidrs,
            manual,
            move |rule| {
                let service = service.clone();
                async move { service.checked_set(rule).await.map(|_| ()).map_err(|e| e.to_string()) }
            },
            move |rule_id| {
                let deleter = deleter.clone();
                async move { deleter.delete(rule_id).await.map(|_| ()).map_err(|e| e.to_string()) }
            },
        )
        .await
}

async fn delete_mapping(
    state: &LandscapeApp,
    call: &SoapCall,
) -> Result<Vec<(&'static str, String)>, Fault> {
    let external_port =
        call.arg_u16("NewExternalPort").ok_or_else(|| missing("NewExternalPort"))?;
    let protocol = call
        .arg("NewProtocol")
        .and_then(UpnpProtocol::from_igd)
        .ok_or_else(|| missing("NewProtocol"))?;

    let Some(mapping) = state
        .upnp
        .mappings()
        .await
        .into_iter()
        .find(|m| m.external_port == external_port && m.protocol == protocol)
    else {
        // 714 NoSuchEntryInArray：客户端要按这个码判断"已经没了"。
        return Err((714, "NoSuchEntryInArray".to_string()));
    };

    let service = state.managed.static_nat4_mapping_service.clone();
    state
        .upnp
        .remove_mapping(mapping.rule_id, move |id| {
            let service = service.clone();
            async move { service.delete(id).await.map(|_| ()).map_err(|e| e.to_string()) }
        })
        .await
        .map_err(|err| (501, err))?;
    Ok(vec![])
}

fn mapping_args(mapping: &UpnpMapping) -> Vec<(&'static str, String)> {
    vec![
        ("NewRemoteHost", String::new()),
        ("NewExternalPort", mapping.external_port.to_string()),
        ("NewProtocol", mapping.protocol.as_igd().to_string()),
        ("NewInternalPort", mapping.internal_port.to_string()),
        ("NewInternalClient", mapping.client_ip.to_string()),
        ("NewEnabled", "1".to_string()),
        ("NewPortMappingDescription", mapping.description.clone()),
        ("NewLeaseDuration", mapping.lease_secs.to_string()),
    ]
}

async fn generic_entry(
    state: &LandscapeApp,
    call: &SoapCall,
) -> Result<Vec<(&'static str, String)>, Fault> {
    let index =
        call.arg_u32("NewPortMappingIndex").ok_or_else(|| missing("NewPortMappingIndex"))?;
    let mappings = state.upnp.mappings().await;
    let Some(mapping) = mappings.get(index as usize) else {
        return Err((713, "SpecifiedArrayIndexInvalid".to_string()));
    };
    Ok(mapping_args(mapping))
}

async fn specific_entry(
    state: &LandscapeApp,
    call: &SoapCall,
) -> Result<Vec<(&'static str, String)>, Fault> {
    let external_port =
        call.arg_u16("NewExternalPort").ok_or_else(|| missing("NewExternalPort"))?;
    let protocol = call
        .arg("NewProtocol")
        .and_then(UpnpProtocol::from_igd)
        .ok_or_else(|| missing("NewProtocol"))?;
    let mappings = state.upnp.mappings().await;
    let Some(mapping) =
        mappings.iter().find(|m| m.external_port == external_port && m.protocol == protocol)
    else {
        return Ok(vec![("NewInternalPort", String::new())]);
    };
    let mut args = mapping_args(mapping);
    args.retain(|(name, _)| *name != "NewRemoteHost");
    Ok(args)
}

/// 外网地址只在绑定上行后回答；没绑定就回空串，不猜。
pub(super) async fn external_ipv4(state: &LandscapeApp) -> Option<String> {
    let config = state.upnp.config().await;
    let link_id = config.wan_link_id?;
    let route = state.route_service.get_ipv4_wan_route(&RouteOwner::Link(link_id)).await?;
    match route.iface_ip {
        IpAddr::V4(ip) => Some(ip.to_string()),
        IpAddr::V6(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scpd_only_lists_actions_we_implement() {
        for action in soap::SUPPORTED_ACTIONS {
            assert!(
                SCPD_XML.contains(&format!("<name>{action}</name>")),
                "SCPD must describe {action}"
            );
        }
        // 反向：SCPD 里出现的每个动作都必须在实现清单里，不能承诺没做的事。
        for fragment in SCPD_XML.split("<action>").skip(1) {
            let name = fragment
                .split("<name>")
                .nth(1)
                .and_then(|rest| rest.split("</name>").next())
                .unwrap_or_default();
            assert!(
                soap::SUPPORTED_ACTIONS.contains(&name),
                "SCPD advertises {name} but the server does not implement it"
            );
        }
    }

    #[test]
    fn base_url_uses_the_host_header() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "192.168.5.1".parse().unwrap());
        assert_eq!(base_url(&headers), "https://192.168.5.1");

        assert_eq!(base_url(&HeaderMap::new()), "https://127.0.0.1");
    }
}
