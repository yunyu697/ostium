//! IGD 的 SOAP 解析与应答。
//!
//! 只做 IGD 需要的那点形状：一个动作名、若干扁平参数、一段应答或一个 fault。
//! 为此不引 XML 依赖——IGD 的参数表是扁平的，真正的风险在「谁来调用」而不是
//! 「XML 有多复杂」，解析器越小越好审。

use std::collections::BTreeMap;

pub const SERVICE_TYPE: &str = "urn:schemas-upnp-org:service:WANIPConnection:1";
pub const SERVICE_ID: &str = "urn:upnp-org:serviceId:WANIPConn1";

const ENVELOPE_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const ENCODING_STYLE: &str = "http://schemas.xmlsoap.org/soap/encoding/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoapCall {
    pub action: String,
    pub args: BTreeMap<String, String>,
}

impl SoapCall {
    pub fn arg(&self, name: &str) -> Option<&str> {
        self.args.get(name).map(String::as_str)
    }

    pub fn arg_u16(&self, name: &str) -> Option<u16> {
        self.arg(name)?.trim().parse().ok()
    }

    pub fn arg_u32(&self, name: &str) -> Option<u32> {
        self.arg(name)?.trim().parse().ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoapError {
    /// 没有 `s:Body`，或 body 里连一个元素都没有。
    MalformedEnvelope,
    UnknownAction(String),
    MissingArgument(&'static str),
}

impl SoapError {
    pub fn igd_code(&self) -> u16 {
        match self {
            // 402 InvalidArgs：参数缺失在 IGD 里的标准回法
            Self::MissingArgument(_) => 402,
            Self::MalformedEnvelope | Self::UnknownAction(_) => 401,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::MalformedEnvelope => "Invalid SOAP envelope".to_string(),
            Self::UnknownAction(action) => format!("Invalid Action: {action}"),
            Self::MissingArgument(name) => format!("Invalid Args: {name} is required"),
        }
    }
}

/// 本服务实现的动作集。没列出来的动作一律 401 Invalid Action，
/// 而不是「解析失败」——客户端需要区分「服务不支持」和「包坏了」。
pub const SUPPORTED_ACTIONS: &[&str] = &[
    "GetExternalIPAddress",
    "AddPortMapping",
    "AddAnyPortMapping",
    "DeletePortMapping",
    "GetGenericPortMappingEntry",
    "GetSpecificPortMappingEntry",
    "GetStatusInfo",
    "GetConnectionTypeInfo",
];

pub fn parse_call(soap_action: Option<&str>, body: &str) -> Result<SoapCall, SoapError> {
    let mut action = soap_action.and_then(action_from_header);
    if action.is_none() {
        action = action_from_body(body);
    }
    let action = action.ok_or(SoapError::MalformedEnvelope)?;
    if !SUPPORTED_ACTIONS.contains(&action.as_str()) {
        return Err(SoapError::UnknownAction(action));
    }

    let mut args = BTreeMap::new();
    for (name, value) in collect_tags(body) {
        // Envelope 结构与动作名本身不是参数。
        if matches!(name.as_str(), "Envelope" | "Body" | "Header") || name == action {
            continue;
        }
        args.insert(name, value);
    }

    Ok(SoapCall { action, args })
}

fn action_from_header(header: &str) -> Option<String> {
    let header = header.trim().trim_matches('"');
    let (_, action) = header.rsplit_once('#')?;
    let action = action.trim();
    if action.is_empty() { None } else { Some(action.to_string()) }
}

fn action_from_body(body: &str) -> Option<String> {
    let body_start = body.find("<s:Body").or_else(|| body.find("<Body"))?;
    let rest = &body[body_start..];
    let open = rest.find('>')?;
    let after = &rest[open + 1..];
    let lt = after.find('<')?;
    let tag_segment = &after[lt + 1..];
    let end = tag_segment.find(|c: char| c == '>' || c == '/' || c.is_whitespace())?;
    let tag = local_name(&tag_segment[..end]);
    if tag.is_empty() || tag == "Body" { None } else { Some(tag.to_string()) }
}

fn local_name(tag: &str) -> &str {
    match tag.rsplit_once(':') {
        Some((_, local)) => local,
        None => tag,
    }
}

/// 取所有 `<tag>value</tag>` 对（忽略命名空间前缀）。
fn collect_tags(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = xml.as_bytes();
    let mut cursor = 0usize;

    while let Some(open_rel) = xml[cursor..].find('<') {
        let open = cursor + open_rel;
        // 跳过闭合标签与自闭合标签
        if bytes.get(open + 1) == Some(&b'/') {
            cursor = open + 2;
            continue;
        }
        let Some(name_end_rel) =
            xml[open..].find(|c: char| c == '>' || c == '/' || c.is_whitespace())
        else {
            break;
        };
        let name_end = open + name_end_rel;
        let raw_name = &xml[open + 1..name_end];
        let name = local_name(raw_name).to_string();

        let Some(close_rel) = xml[name_end..].find('>') else { break };
        let content_start = name_end + close_rel + 1;

        let close_tag = format!("</{raw_name}>");
        let Some(end_rel) = xml[content_start..].find(&close_tag) else {
            cursor = content_start;
            continue;
        };
        let value = xml[content_start..content_start + end_rel].trim().to_string();
        // 带子元素的是容器（AddPortMapping 本身），继续往里扫；叶子节点才是参数。
        if value.contains('<') {
            cursor = content_start;
            continue;
        }
        out.push((name, value));
        cursor = content_start + end_rel + close_tag.len();
    }

    out
}

pub fn escape_xml(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn envelope(body: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<s:Envelope xmlns:s="{ENVELOPE_NS}" s:encodingStyle="{ENCODING_STYLE}"><s:Body>{body}</s:Body></s:Envelope>"#
    )
}

/// 成功应答：`u:<Action>Response` 内按顺序放参数。
pub fn action_response(service_type: &str, action: &str, args: &[(&str, String)]) -> String {
    let mut inner = String::new();
    for (name, value) in args {
        inner.push_str(&format!("<{name}>{}</{name}>", escape_xml(value)));
    }
    let body =
        format!(r#"<u:{action}Response xmlns:u="{service_type}">{inner}</u:{action}Response>"#);
    envelope(&body)
}

/// SOAP fault：UPnP 客户端认 `UPnPError` 里的 errorCode。
pub fn fault(code: u16, description: &str) -> String {
    let body = format!(
        r#"<s:Fault><faultcode>s:Client</faultcode><faultstring>UPnPError</faultstring><detail><UPnPError xmlns="urn:schemas-upnp-org:control-1-0"><errorCode>{code}</errorCode><errorDescription>{}</errorDescription></UPnPError></detail></s:Fault>"#,
        escape_xml(description)
    );
    envelope(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADD_MAPPING_BODY: &str = r#"<?xml version="1.0"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:AddPortMapping xmlns:u="urn:schemas-upnp-org:service:WANIPConnection:1">
      <NewRemoteHost></NewRemoteHost>
      <NewExternalPort>50000</NewExternalPort>
      <NewProtocol>TCP</NewProtocol>
      <NewInternalPort>8080</NewInternalPort>
      <NewInternalClient>192.168.5.20</NewInternalClient>
      <NewEnabled>1</NewEnabled>
      <NewPortMappingDescription>qBittorrent 8080</NewPortMappingDescription>
      <NewLeaseDuration>3600</NewLeaseDuration>
    </u:AddPortMapping>
  </s:Body>
</s:Envelope>"#;

    #[test]
    fn parses_add_port_mapping_from_the_action_header() {
        let call = parse_call(
            Some("\"urn:schemas-upnp-org:service:WANIPConnection:1#AddPortMapping\""),
            ADD_MAPPING_BODY,
        )
        .unwrap();

        assert_eq!(call.action, "AddPortMapping");
        assert_eq!(call.arg_u16("NewExternalPort"), Some(50000));
        assert_eq!(call.arg_u16("NewInternalPort"), Some(8080));
        assert_eq!(call.arg("NewProtocol"), Some("TCP"));
        assert_eq!(call.arg("NewInternalClient"), Some("192.168.5.20"));
        assert_eq!(call.arg("NewPortMappingDescription"), Some("qBittorrent 8080"));
        assert_eq!(call.arg_u32("NewLeaseDuration"), Some(3600));
    }

    #[test]
    fn falls_back_to_the_body_element_when_the_header_is_missing() {
        let call = parse_call(None, ADD_MAPPING_BODY).unwrap();

        assert_eq!(call.action, "AddPortMapping");
        assert!(!call.args.contains_key("AddPortMapping"));
    }

    #[test]
    fn unknown_actions_are_rejected_instead_of_silently_accepted() {
        let body = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:DropEverything xmlns:u="urn:schemas-upnp-org:service:WANIPConnection:1"/></s:Body></s:Envelope>"#;

        assert_eq!(
            parse_call(None, body),
            Err(SoapError::UnknownAction("DropEverything".to_string()))
        );
    }

    #[test]
    fn malformed_envelopes_do_not_panic() {
        for body in ["", "<", "<s:Envelope>", "<s:Envelope><s:Body>"] {
            let result = parse_call(None, body);
            assert!(result.is_err(), "{body:?} must not parse");
        }
    }

    #[test]
    fn fault_carries_the_igd_error_code() {
        let xml = fault(718, "ConflictInMappingEntry");

        assert!(xml.contains("<errorCode>718</errorCode>"));
        assert!(xml.contains("UPnPError"));
        assert!(xml.contains("ConflictInMappingEntry"));
    }

    #[test]
    fn response_escapes_values() {
        let xml = action_response(SERVICE_TYPE, "AddPortMapping", &[]);

        assert!(xml.contains("<u:AddPortMappingResponse"));
        assert!(xml.contains("</u:AddPortMappingResponse>"));
        assert!(xml.contains(SERVICE_TYPE));

        let escaped =
            action_response(SERVICE_TYPE, "GetStatusInfo", &[("NewStatus", "a<b&c".into())]);
        assert!(escaped.contains("a&lt;b&amp;c"));
    }
}
