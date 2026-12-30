import { NetDev } from "@/lib/network/dev";
import { IfaceZoneType } from "@landscape-router/types/api/schemas";
import axios from "axios";
import {
  getIfacesOld,
  setController as add_controller,
  setController as set_controller,
  createBridge,
  deleteBridge as delete_bridge,
  changeZone as change_zone,
  previewZoneChange as preview_zone_change,
  changeDevStatus as change_iface_status,
  changeWifiMode as change_wifi_mode,
} from "@landscape-router/types/api/interfaces/interfaces";
import { applyInterceptors } from "@/api";
import { unwrap_body } from "@/lib/http/body";

const networkAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/interfaces", timeout: 30000 }),
);

export {
  add_controller,
  set_controller,
  delete_bridge,
  change_zone,
  preview_zone_change,
  change_iface_status,
  change_wifi_mode,
};

export async function ifaces(): Promise<NetDev[]> {
  const data = await getIfacesOld();
  return data.map((iface) => new NetDev(iface));
}

export async function create_bridge(name: string) {
  return createBridge({ name });
}

export async function create_vlan(payload: {
  name: string;
  parent: string;
  vlan_id: number;
  zone_type: IfaceZoneType;
  enable_in_boot: boolean;
}) {
  return unwrap_body(await networkAxios.post("/vlan", payload));
}

export async function delete_vlan(name: string) {
  return unwrap_body(
    await networkAxios.delete(`/vlan/${encodeURIComponent(name)}`),
  );
}

export async function change_iface_boot_status(
  iface_name: string,
  enable_in_boot: boolean,
) {
  return unwrap_body(
    await networkAxios.post(
      `/${encodeURIComponent(iface_name)}/boot/${enable_in_boot}`,
    ),
  );
}
