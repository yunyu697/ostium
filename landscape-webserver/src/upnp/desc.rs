//! IGD 设备描述（rootDesc.xml）。
//!
//! 只描述我们真的实现了的设备与服务：设备树
//! InternetGatewayDevice → WANDevice → WANConnectionDevice → WANIPConnection。
//! 多写一层空服务，客户端就会去调用不存在的动作，反而更难查。

use super::soap::SERVICE_ID;
use super::ssdp::{
    DEVICE_IGD, DEVICE_WAN, DEVICE_WAN_CONN, SERVICE_WAN_COMMON_IF, SERVICE_WAN_IP_CONN,
};

pub const CONTROL_PATH: &str = "/upnp/control/WANIPConn1";
pub const EVENT_PATH: &str = "/upnp/event/WANIPConn1";
pub const SCPD_PATH: &str = "/upnp/wanipconn.xml";
pub const ROOT_DESC_PATH: &str = "/upnp/rootDesc.xml";

fn escape(raw: &str) -> String {
    raw.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `base_url` 形如 `http://192.168.5.1:80`，不带尾斜杠。
pub fn root_desc_xml(udn: &str, base_url: &str, friendly_name: &str) -> String {
    let udn = escape(udn);
    let base = escape(base_url);
    let name = escape(friendly_name);

    format!(
        r#"<?xml version="1.0"?>
<root xmlns="urn:schemas-upnp-org:device-1-0">
  <specVersion><major>1</major><minor>0</minor></specVersion>
  <device>
    <deviceType>{DEVICE_IGD}</deviceType>
    <friendlyName>{name}</friendlyName>
    <manufacturer>Ostium</manufacturer>
    <manufacturerURL>https://github.com/yunyu697/ostium</manufacturerURL>
    <modelName>Ostium Router</modelName>
    <UDN>{udn}</UDN>
    <serviceList>
      <service>
        <serviceType>{SERVICE_WAN_COMMON_IF}</serviceType>
        <serviceId>urn:upnp-org:serviceId:WANCommonIFC1</serviceId>
        <SCPDURL>{base}/upnp/wancommonifc.xml</SCPDURL>
        <controlURL>{base}/upnp/control/WANCommonIFC1</controlURL>
        <eventSubURL>{base}/upnp/event/WANCommonIFC1</eventSubURL>
      </service>
    </serviceList>
    <deviceList>
      <device>
        <deviceType>{DEVICE_WAN}</deviceType>
        <friendlyName>WANDevice</friendlyName>
        <UDN>{udn}::wan</UDN>
        <deviceList>
          <device>
            <deviceType>{DEVICE_WAN_CONN}</deviceType>
            <friendlyName>WANConnectionDevice</friendlyName>
            <UDN>{udn}::wanconn</UDN>
            <serviceList>
              <service>
                <serviceType>{SERVICE_WAN_IP_CONN}</serviceType>
                <serviceId>{SERVICE_ID}</serviceId>
                <SCPDURL>{base}{SCPD_PATH}</SCPDURL>
                <controlURL>{base}{CONTROL_PATH}</controlURL>
                <eventSubURL>{base}{EVENT_PATH}</eventSubURL>
              </service>
            </serviceList>
          </device>
        </deviceList>
      </device>
    </deviceList>
  </device>
</root>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const UDN: &str = "uuid:0b8f1c1e-6f7a-4d78-9f0e-2c1f4b6d9a11";

    #[test]
    fn describes_the_device_tree_clients_walk() {
        let xml = root_desc_xml(UDN, "http://192.168.5.1", "Ostium");

        assert!(xml.contains(DEVICE_IGD));
        assert!(xml.contains(DEVICE_WAN));
        assert!(xml.contains(DEVICE_WAN_CONN));
        assert!(xml.contains(SERVICE_WAN_IP_CONN));
        assert!(xml.contains(CONTROL_PATH));
        assert!(xml.contains(SERVICE_ID));
    }

    #[test]
    fn escapes_hostile_values() {
        let xml = root_desc_xml(UDN, "http://192.168.5.1/?a=1&b=2", "Ostium \"router\" <x>");

        assert!(xml.contains("&amp;"));
        assert!(xml.contains("&quot;router&quot;"));
        assert!(xml.contains("&lt;x&gt;"));
        assert!(!xml.contains("\"router\""));
    }
}
