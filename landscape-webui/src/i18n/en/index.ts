import common from "./common";
import routes from "./routes";

import aboutUi from "./about/index";
import appWiringUi from "./app_wiring/index";
import switchLogUi from "./switch_log/index";
import appsUi from "./apps/index";
import certUi from "./cert/index";
import certErr from "./cert/error";
import ddnsUi from "./ddns/index";
import ddnsErr from "./ddns/error";
import dnsProviderUi from "./dns_provider/index";
import dnsProviderErr from "./dns_provider/error";
import configUi from "./config/index";
import deviceUi from "./device/index";
import deviceMgmtUi from "./device_mgmt/index";
import deviceErr from "./device/error";
import dhcpV4Ui from "./dhcp_v4/index";
import dhcpV4Err from "./dhcp_v4/error";
import dnsUi from "./dns/index";
import dnsErr from "./dns/error";
import dockerUi from "./docker/index";
import platformUi from "./platform/index";
import dockerErr from "./docker/error";
import firewallUi from "./firewall/index";
import firewallErr from "./firewall/error";
import flowUi from "./flow/index";
import rulesUi from "./rules/index";
import ruleChainUi from "./rule_chain";
import flowErr from "./flow/error";
import gatewayUi from "./gateway/index";
import gatewayErr from "./gateway/error";
import geoUi from "./geo/index";
import geoErr from "./geo/error";
import interfaceUi from "./interface/index";
import ipAllocUi from "./ip_alloc/index";
import lanIpv6Ui from "./lan_ipv6/index";
import lanIpv6Err from "./lan_ipv6/error";
import lanDeviceUi from "./lan_device/index";
import guestNetworkUi from "./guest_network/index";
import wanQualityUi from "./wan_quality/index";
import wanFailoverUi from "./wan_failover/index";
import powerHealthUi from "./power_health/index";
import dnsMetrics from "./metrics/dns";
import connectMetrics from "./metrics/connect";
import selfMonitorUi from "./self_monitor/index";
import natUi from "./nat/index";
import upnpUi from "./upnp/index";
import natErr from "./nat/error";
import networkUi from "./network/index";
import netsetUi from "./netset/index";
import linksUi from "./links/index";
import linkDetailUi from "./link_detail/index";
import linkSettingsUi from "./link_settings/index";
import linkQualityUi from "./link_quality/index";
import notFoundUi from "./not_found/index";
import unavailableUi from "./unavailable/index";
import pppoeUi from "./pppoe/index";
import ipv6StatusUi from "./ipv6_status/index";
import routingForwardUi from "./routing_forward/index";
import routeStatusUi from "./route_status/index";
import sysinfoUi from "./sysinfo/index";
import overviewExtUi from "./overview_ext/index";
import terminalUi from "./terminal/index";
import topologyUi from "./topology/index";
import wifiUi from "./wifi/index";
import wifiGuestApUi from "./wifi_guest_ap/index";
import wiringUi from "./wiring/index";
import wolUi from "./wol/index";
import speedtestUi from "./speedtest/index";
import wireguardUi from "./wireguard/index";
import frpUi from "./frp/index";
import captureUi from "./capture/index";
import portalUi from "./portal/index";
import adguardUi from "./adguard";
import mosquittoUi from "./mosquitto";
import guardUi from "./guard";
import safeModeUi from "./safe_mode";
import alertsUi from "./alerts/index";
import eventLogUi from "./event_log/index";
import hostUi from "./host/index";
import diagnosticsUi from "./diagnostics/index";

import authErr from "./error/auth";
import configErr from "./error/config";
import serviceErr from "./error/service";
import commonErr from "./error/common";
import ifaceErr from "./error/iface";

export default {
  common,
  routes,
  about: aboutUi,
  app_wiring: appWiringUi,
  switch_log: switchLogUi,
  apps: appsUi,
  cert: certUi,
  ddns: ddnsUi,
  dns_provider: dnsProviderUi,
  config: configUi,
  device: deviceUi,
  device_mgmt: deviceMgmtUi,
  dhcp_v4: dhcpV4Ui,
  dns: dnsUi,
  docker: dockerUi,
  platform: platformUi,
  firewall: firewallUi,
  flow: flowUi,
  rules: rulesUi,
  rule_chain: ruleChainUi,
  gateway: gatewayUi,
  geo: geoUi,
  interface: interfaceUi,
  ip_alloc: ipAllocUi,
  lan_ipv6: lanIpv6Ui,
  lan_device: lanDeviceUi,
  guest_network: guestNetworkUi,
  wan_quality: wanQualityUi,
  wan_failover: wanFailoverUi,
  power_health: powerHealthUi,
  nat: natUi,
  upnp: upnpUi,
  network: networkUi,
  netset: netsetUi,
  links: linksUi,
  link_detail: linkDetailUi,
  link_settings: linkSettingsUi,
  link_quality: linkQualityUi,
  not_found: notFoundUi,
  unavailable: unavailableUi,
  pppoe: pppoeUi,
  ipv6_status: ipv6StatusUi,
  routing_forward: routingForwardUi,
  route_status: routeStatusUi,
  sysinfo: sysinfoUi,
  overview_ext: overviewExtUi,
  terminal: terminalUi,
  topology: topologyUi,
  wifi: wifiUi,
  wifi_guest_ap: wifiGuestApUi,
  wiring: wiringUi,
  wol: wolUi,
  speedtest: speedtestUi,
  wireguard: wireguardUi,
  frp: frpUi,
  capture: captureUi,
  portal: portalUi,
  adguard: adguardUi,
  mosquitto: mosquittoUi,
  guard: guardUi,
  safe_mode: safeModeUi,
  alerts: alertsUi,
  event_log: eventLogUi,
  host: hostUi,
  diagnostics: diagnosticsUi,
  // "metric" is a cross-cutting concern for metrics display pages.
  // DNS metrics here display query analytics, not DNS feature configuration.
  metric: {
    dns: dnsMetrics,
    connect: connectMetrics,
  },
  self_monitor: selfMonitorUi,
  errors: {
    ...certErr,
    ...ddnsErr,
    ...dnsProviderErr,
    ...deviceErr,
    ...dhcpV4Err,
    ...dnsErr,
    ...dockerErr,
    ...firewallErr,
    ...flowErr,
    ...gatewayErr,
    ...geoErr,
    ...lanIpv6Err,
    ...natErr,
    ...authErr,
    ...configErr,
    ...serviceErr,
    ...commonErr,
    ...ifaceErr,
  },
};
