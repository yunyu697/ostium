import {
  getFirewallBlacklists,
  getFirewallBlacklist,
  addFirewallBlacklist,
  delFirewallBlacklist,
} from "@landscape-router/types/api/firewall-blacklists/firewall-blacklists";
import type { FirewallBlacklistConfig } from "@landscape-router/types/api/schemas";
import axios from "axios";
import { applyInterceptors } from "@/api";

const firewallAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/firewall", timeout: 20000 }),
);

export type FirewallBlacklistRule = FirewallBlacklistConfig & {
  /** Temporary ban deadline (unix seconds); null/absent = permanent. */
  expires_at?: number | null;
};

export interface FirewallBlacklistStat {
  id: string;
  packets: number;
  last_hit_ago_secs: number | null;
}

export async function get_firewall_blacklists(): Promise<
  FirewallBlacklistRule[]
> {
  return getFirewallBlacklists() as unknown as Promise<FirewallBlacklistRule[]>;
}

/** Per-rule drop counters read from `firewall_blacklist_hits`. */
export async function getFirewallBlacklistStats(): Promise<
  FirewallBlacklistStat[]
> {
  const resp = (await firewallAxios.get<{
    data: FirewallBlacklistStat[];
  }>("/blacklists/stats")) as unknown as { data: FirewallBlacklistStat[] };
  return resp.data;
}

export async function get_firewall_blacklist(
  id: string,
): Promise<FirewallBlacklistConfig> {
  return getFirewallBlacklist(id);
}

export async function push_firewall_blacklist(
  config: FirewallBlacklistConfig,
): Promise<void> {
  await addFirewallBlacklist(config);
}

export async function delete_firewall_blacklist(id: string): Promise<void> {
  await delFirewallBlacklist(id);
}
