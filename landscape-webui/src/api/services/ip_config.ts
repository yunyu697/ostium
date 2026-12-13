import { getRuntimeIpAddresses } from "@landscape-router/types/api/ip-config/ip-config";
import type { RuntimeIpAddress } from "@landscape-router/types/api/schemas";

export async function get_runtime_ip_addresses(
  iface_name: string,
): Promise<RuntimeIpAddress[]> {
  const data = await getRuntimeIpAddresses(iface_name);
  return Array.isArray(data) ? data : [data];
}
