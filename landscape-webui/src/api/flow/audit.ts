import axios from "axios";
import { applyInterceptors } from "@/api";
import { unwrap_audit, type FlowAudit } from "@/lib/flow/audit";

const flowAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/flow", timeout: 30000 }),
);

export { unwrap_audit };
export type { FlowAudit, FlowTargetIssue } from "@/lib/flow/audit";

export async function get_flow_audit(): Promise<FlowAudit> {
  return unwrap_audit(await flowAxios.get("/rules/audit"));
}
