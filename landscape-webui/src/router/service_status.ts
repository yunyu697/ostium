import { RouteRecordRaw } from "vue-router";

import IPv6PD from "@/views/status/IPv6PD.vue";
import IpAllocation from "@/views/status/IpAllocation.vue";
import RoutingForward from "@/views/status/RoutingForward.vue";
import EgressScopes from "@/views/status/EgressScopes.vue";

const service_status_route: Array<RouteRecordRaw> = [
  {
    path: "/network/routes",
    name: "routes.routes",
    component: RoutingForward,
  },
  {
    path: "/network/ipv6-pd",
    name: "routes.ipv6-pd",
    component: IPv6PD,
  },
  {
    path: "/network/lan-devices",
    name: "routes.lan-devices",
    component: IpAllocation,
  },
  {
    path: "/network/egress",
    name: "routes.egress-scopes",
    component: EgressScopes,
  },
];

export default service_status_route;
