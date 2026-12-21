import { unwrap_body } from "@/lib/http/body";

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

/**
 * 后端回 `{ data: ... }` 信封，基座拦截器只剥到响应体一层。
 * 少了这层解包，`audit.value.dangling` 永远是 undefined，黄条在真机上永不出现
 * ——单测喂的若是解包后的对象，就测不出来（26.8.10 的由来）。
 */
export function unwrap_audit(body: unknown): FlowAudit {
  const inner = unwrap_body<FlowAudit | null | undefined>(
    body as FlowAudit | { data: FlowAudit | null } | null | undefined,
  );
  return inner ?? ({} as FlowAudit);
}
