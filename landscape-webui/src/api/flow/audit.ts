import axios from "axios";
import { applyInterceptors } from "@/api";

const flowAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/flow", timeout: 30000 }),
);

/** 一条指不到地方的出口；只读审计，不改配置。 */
export interface FlowTargetIssue {
  flow_id: number;
  name: string;
  /** 目前只有 `interface`；`netns` 计入 unchecked_targets。 */
  kind: string;
  /** 网卡名或（悬空时）Flow 里记的旧名字。 */
  label: string;
  link_id?: string | null;
  /** `unknown_link`：引用的 WAN 链路没了；`iface_absent`：链路在，网卡不在。 */
  reason: "unknown_link" | "iface_absent" | string;
}

export interface FlowAudit {
  flows: number;
  /** 审计判不了的目标数（Netns 没有注册表可查）。 */
  unchecked_targets: number;
  dangling: FlowTargetIssue[];
}

export async function get_flow_audit(): Promise<FlowAudit> {
  return flowAxios.get("/rules/audit");
}
