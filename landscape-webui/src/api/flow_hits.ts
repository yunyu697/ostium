import axios from "axios";
import { applyInterceptors } from "@/api";

const flowAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/flow", timeout: 20000 }),
);

export interface FlowHitEntry {
  index: number;
  kind: string;
  match_value: string;
  hits: number | null;
}

export interface FlowHits {
  available: boolean;
  total: number;
  entry_total: number;
  other: number;
  entries: FlowHitEntry[];
}

/** Packet counters since the current flow rule map was applied. */
export async function get_flow_hits(flow_id: number): Promise<FlowHits> {
  const resp = await flowAxios.get<{ data: FlowHits }>(
    `/rules/flow_id/${flow_id}/hits`,
  );
  return resp.data.data;
}
