//! SSDP 发现报文：M-SEARCH 的解析与应答、NOTIFY 的构造。
//!
//! 这一层只生成/解析字节，不碰 socket——发现应答发错了（比如把 UPnP 应答发给
//! 一个无关的 ST）会让整片局域网都以为这里有个网关，所以判定逻辑要能单测。

pub const MULTICAST_ADDR: &str = "239.255.255.250:1900";
pub const MAX_AGE_SECS: u32 = 1800;

pub const DEVICE_IGD: &str = "urn:schemas-upnp-org:device:InternetGatewayDevice:1";
pub const DEVICE_WAN: &str = "urn:schemas-upnp-org:device:WANDevice:1";
pub const DEVICE_WAN_CONN: &str = "urn:schemas-upnp-org:device:WANConnectionDevice:1";
pub const SERVICE_WAN_IP_CONN: &str = "urn:schemas-upnp-org:service:WANIPConnection:1";
pub const SERVICE_WAN_COMMON_IF: &str = "urn:schemas-upnp-org:service:WANCommonInterfaceConfig:1";

/// 本机应答的 search target 集合。`ssdp:all` 与 `upnp:rootdevice` 回根设备。
const ANSWERED_TARGETS: &[&str] =
    &[DEVICE_IGD, DEVICE_WAN, DEVICE_WAN_CONN, SERVICE_WAN_IP_CONN, SERVICE_WAN_COMMON_IF];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchRequest {
    pub target: String,
}

/// 只接受规范的 `M-SEARCH * HTTP/1.1` + `MAN: "ssdp:discover"`。
/// 其它报文（NOTIFY、随机 UDP 噪声）一律不应答。
pub fn parse_search(data: &[u8]) -> Option<SearchRequest> {
    let text = std::str::from_utf8(data).ok()?;
    let mut lines = text.lines();
    let start = lines.next()?.trim();
    if !start.eq_ignore_ascii_case("M-SEARCH * HTTP/1.1") {
        return None;
    }

    let mut man_ok = false;
    let mut target = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let name = name.trim();
        let value = value.trim();
        if name.eq_ignore_ascii_case("MAN") {
            // 规范写法是带引号的 "ssdp:discover"；有些实现不带引号，一并接受。
            man_ok = value.trim_matches('"').eq_ignore_ascii_case("ssdp:discover");
        } else if name.eq_ignore_ascii_case("ST") {
            target = Some(value.to_string());
        }
    }

    if !man_ok {
        return None;
    }
    let target = target?;
    if target.is_empty() {
        return None;
    }
    Some(SearchRequest { target })
}

/// 命中时返回要在应答里回填的 ST；不命中返回 `None`（不回包）。
pub fn answer_for(target: &str) -> Option<&'static str> {
    if target.eq_ignore_ascii_case("ssdp:all") || target.eq_ignore_ascii_case("upnp:rootdevice") {
        return Some(DEVICE_IGD);
    }
    ANSWERED_TARGETS.iter().copied().find(|known| known.eq_ignore_ascii_case(target))
}

pub fn build_search_response(location: &str, udn: &str, st: &str, date: &str) -> Vec<u8> {
    let body = format!(
        concat!(
            "HTTP/1.1 200 OK\r\n",
            "CACHE-CONTROL: max-age={}\r\n",
            "DATE: {}\r\n",
            "EXT:\r\n",
            "LOCATION: {}\r\n",
            "SERVER: Linux/5 UPnP/1.1 Ostium/1.0\r\n",
            "ST: {}\r\n",
            "USN: {}::{}\r\n",
            "\r\n"
        ),
        MAX_AGE_SECS, date, location, st, udn, st
    );
    body.into_bytes()
}

/// 上线通告。SSDP 要求周期性重发，间隔由调度侧控制（这里是纯报文）。
pub fn build_notify(location: &str, udn: &str, date: &str) -> Vec<u8> {
    let body = format!(
        concat!(
            "NOTIFY * HTTP/1.1\r\n",
            "HOST: {}\r\n",
            "CACHE-CONTROL: max-age={}\r\n",
            "DATE: {}\r\n",
            "LOCATION: {}\r\n",
            "NT: {}\r\n",
            "NTS: ssdp:alive\r\n",
            "SERVER: Linux/5 UPnP/1.1 Ostium/1.0\r\n",
            "USN: {}::{}\r\n",
            "\r\n"
        ),
        MULTICAST_ADDR, MAX_AGE_SECS, date, location, DEVICE_IGD, udn, DEVICE_IGD
    );
    body.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &[u8] = b"M-SEARCH * HTTP/1.1\r\n\
HOST: 239.255.255.250:1900\r\n\
MAN: \"ssdp:discover\"\r\n\
MX: 3\r\n\
ST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\n\
\r\n";

    const UDN: &str = "uuid:0b8f1c1e-6f7a-4d78-9f0e-2c1f4b6d9a11";

    #[test]
    fn parses_a_standard_m_search() {
        let request = parse_search(SEARCH).unwrap();

        assert_eq!(request.target, DEVICE_IGD);
    }

    #[test]
    fn ignores_noise_and_non_discover_requests() {
        assert!(parse_search(b"random udp payload").is_none());
        assert!(
            parse_search(
                b"M-SEARCH * HTTP/1.1\r\nMAN: \"http://not-upnp\"\r\nST: ssdp:all\r\n\r\n"
            )
            .is_none()
        );
        assert!(parse_search(b"M-SEARCH * HTTP/1.1\r\nMAN: \"ssdp:discover\"\r\n\r\n").is_none());
    }

    #[test]
    fn answers_only_targets_we_actually_implement() {
        assert_eq!(answer_for("ssdp:all"), Some(DEVICE_IGD));
        assert_eq!(answer_for("upnp:rootdevice"), Some(DEVICE_IGD));
        assert_eq!(answer_for(SERVICE_WAN_IP_CONN), Some(SERVICE_WAN_IP_CONN));
        assert_eq!(answer_for("urn:schemas-upnp-org:device:MediaRenderer:1"), None);
    }

    #[test]
    fn search_response_carries_location_and_usn() {
        let bytes = build_search_response(
            "http://192.168.5.1:80/upnp/rootDesc.xml",
            UDN,
            DEVICE_IGD,
            "Wed, 23 Dec 2026 01:00:00 GMT",
        );
        let text = String::from_utf8(bytes).unwrap();

        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("LOCATION: http://192.168.5.1:80/upnp/rootDesc.xml"));
        assert!(text.contains(&format!("USN: {UDN}::{DEVICE_IGD}")));
        assert!(text.ends_with("\r\n\r\n"));
    }

    #[test]
    fn notify_is_a_valid_alive_announcement() {
        let text = String::from_utf8(build_notify(
            "http://192.168.5.1:80/upnp/rootDesc.xml",
            UDN,
            "Wed, 23 Dec 2026 01:00:00 GMT",
        ))
        .unwrap();

        assert!(text.starts_with("NOTIFY * HTTP/1.1\r\n"));
        assert!(text.contains("NTS: ssdp:alive"));
        assert!(text.contains(&format!("HOST: {MULTICAST_ADDR}")));
    }
}
