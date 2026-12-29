/**
 * `/links` 帧 f-t2 的两类非网口行：L340–353「Tailscale 出口 / 虚拟私有」与
 * L354–367「Docker 网桥 / 容器网段」（todo N53）。
 *
 * 单独放在这里而不是写进视图里，是为了让「副行三段」「第一个网桥用帧名」这类口径
 * 有能红的单测：视图里内联拼字符串时，漏一段只会体现成截图里的空档，肉眼才看得见。
 */
import type { DockerNetworkInfo } from "@/api/docker";

/** 网段写法：`ip_info` 缺失或地址为空时不出这一段（不写 `0.0.0.0/16` 冒充）。 */
export function subnet_text(
  ip: { subnet_ip: string; prefix: number } | null | undefined,
): string {
  if (!ip || !ip.subnet_ip) return "";
  if (ip.prefix === undefined || ip.prefix === null)
    return String(ip.subnet_ip);
  return `${ip.subnet_ip}/${ip.prefix}`;
}

export interface DockerBridgeRow {
  key: string;
  iface: string;
  /** 第一个网络用帧上的名字（「Docker 网桥」），其余带网络名，避免同名两行。 */
  name: string;
  count: number;
  subnet: string;
}

/**
 * 一行一个网桥对象：`iface_name` 为空（容器网络挂在别的命名空间）不出行；
 * 容器数取该网络 `containers` 的条数；顺序保持后端返回顺序，不重排。
 */
export function docker_bridge_rows(
  nets: DockerNetworkInfo[],
  frame_name: string,
): DockerBridgeRow[] {
  const out: DockerBridgeRow[] = [];
  for (const net of nets) {
    if (!net.iface_name) continue;
    out.push({
      key: "docker:" + net.iface_name,
      iface: net.iface_name,
      name: out.length === 0 ? frame_name : `Docker ${net.name}`,
      count: Object.keys(net.containers ?? {}).length,
      subnet: subnet_text(net.ip_info),
    });
  }
  return out;
}

/** 帧 L342 副行「虚拟网 · 4 节点 · 出口节点 1」的第二、三段；节点数恒出（0 也是真值）。 */
export function tailscale_sub_parts(
  peer_count: number,
  has_exit: boolean,
): { nodes: number; exit: 0 | 1 } {
  return { nodes: peer_count, exit: has_exit ? 1 : 0 };
}
