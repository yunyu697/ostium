import { RouteRecordRaw } from "vue-router";

import Ipv6Status from "@/views/status/Ipv6Status.vue";
import IpAllocation from "@/views/status/IpAllocation.vue";
import RoutingForward from "@/views/status/RoutingForward.vue";
import EgressScopes from "@/views/status/EgressScopes.vue";
import GuestNetwork from "@/views/GuestNetwork.vue";
import WifiGuestAp from "@/views/WifiGuestAp.vue";
import WanQuality from "@/views/WanQuality.vue";
import WanFailover from "@/views/WanFailover.vue";

const service_status_route: Array<RouteRecordRaw> = [
  {
    path: "/network/routes",
    name: "routes.routes",
    component: RoutingForward,
  },
  {
    path: "/network/ipv6-pd",
    name: "routes.ipv6-pd",
    component: Ipv6Status,
  },
  {
    path: "/network/lan-devices",
    name: "routes.lan-devices",
    component: IpAllocation,
  },
  {
    path: "/network/guest-networks",
    name: "routes.guest-networks",
    component: GuestNetwork,
  },
  {
    path: "/network/wifi-guest-ap",
    name: "routes.wifi-guest-ap",
    component: WifiGuestAp,
  },
  {
    path: "/network/wan-quality",
    name: "routes.wan-quality",
    component: WanQuality,
  },
  {
    path: "/network/wan-failover",
    name: "routes.wan-failover",
    component: WanFailover,
  },
  {
    path: "/network/egress",
    name: "routes.egress-scopes",
    component: EgressScopes,
  },
];

export default service_status_route;
