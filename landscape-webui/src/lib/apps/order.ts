/**
 * 应用顺序：先按帧里的应用序（f-t1 L25–29：mihomo → AdGuard → Mosquitto →
 * Tailscale → Docker），同序位再按名字——英文按字母、中文按拼音在后。
 *
 * 帧里这个序是「代理内核 → DNS 拦截 → 消息 → 组网 → 容器」的产品层级，
 * 不是字母序，八屏的对象树和 f-t1 的应用卡都是这一套序，所以它必须由这里
 * 单点决定，别在左栏和 /apps 页各排一次。
 *
 * 帧里没画的两个应用按同族插入：sing-box 跟 mihomo 同族（第二代理内核）、
 * ZeroTier 跟 Tailscale 同族（第二组网）。以后再加应用，没登记到表里的落在
 * 已登记项之后，仍按名字排，不用回头维护顺序。
 */

/** 判断首字符是否属于中日韩表意文字（含假名）：这批走拼音/读音排序，排在外文之后。 */
const CJK_HEAD = /[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff]/;

/** 帧序位表：值越小越靠前，空档留 10 便于以后插入。键是应用 kind。 */
export const APP_KIND_RANK: Record<string, number> = {
  mihomo: 10,
  "sing-box": 20,
  adguard: 30,
  mosquitto: 40,
  tailscale: 50,
  zerotier: 60,
  docker: 70,
};

/** 未登记 kind 的兜底序位：排在所有已登记项之后。 */
const RANK_UNKNOWN = 1000;

export function startsWithCJK(name: string): boolean {
  const head = name.trim().charAt(0);
  return head !== "" && CJK_HEAD.test(head);
}

/**
 * 不修改入参，返回新数组。
 * 有 kind 且在帧序位表里 → 按帧序；否则按名字。
 * 同组内用 `localeCompare('zh-Hans-CN')`：中文按拼音、英文按字母，数字按大小（mihomo2 在 mihomo10 之前）。
 */
export function orderApps<T extends { name: string }>(list: readonly T[]): T[] {
  const rankOf = (it: T): number => {
    const kind = (it as { kind?: string }).kind;
    if (kind && APP_KIND_RANK[kind] !== undefined) return APP_KIND_RANK[kind];
    return RANK_UNKNOWN;
  };
  return [...list].sort((a, b) => {
    const rankA = rankOf(a);
    const rankB = rankOf(b);
    if (rankA !== rankB) return rankA - rankB;
    const groupA = startsWithCJK(a.name) ? 1 : 0;
    const groupB = startsWithCJK(b.name) ? 1 : 0;
    if (groupA !== groupB) return groupA - groupB;
    return a.name.localeCompare(b.name, "zh-Hans-CN", {
      sensitivity: "base",
      numeric: true,
    });
  });
}
