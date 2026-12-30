import type {
  LldpDiffLink,
  LldpPeerDiff,
} from "@/api/systemLldp";
import type { Peer, PeerLink } from "@/lib/network/lldp_peers";

/** 与后端 `WanLinkConfig::validate` 的两项上限保持一致。 */
export const MAX_ISP_CHARS = 16;
export const MAX_RATED_MBPS = 100_000;

export type PeerClaimState =
  | {
      state: "confirmed";
      claim_id: string;
      diff_link: LldpDiffLink;
    }
  | {
      state: "new";
      diff_link: LldpDiffLink | null;
    }
  | { state: "unknown" };

function same_link(
  left: Pick<LldpDiffLink, "iface" | "chassis_id" | "port_id">,
  peer: Pick<Peer, "chassis_id">,
  link: Pick<PeerLink, "iface" | "port_id">,
): boolean {
  return (
    left.iface === link.iface &&
    left.chassis_id === peer.chassis_id &&
    left.port_id === link.port_id
  );
}

/**
 * 对端设备面板里一条本地口—对端口的确认状态。
 * 三态严格区分：差异清单尚未读到（unknown）不能当成「未记录」去写台账。
 */
export function peer_link_claim_state(
  diff: LldpPeerDiff | null,
  peer: Pick<Peer, "chassis_id">,
  link: Pick<PeerLink, "iface" | "port_id">,
): PeerClaimState {
  if (diff === null) {
    return { state: "unknown" };
  }
  const confirmed = (diff.confirmed_links ?? []).find((item) =>
    same_link(item, peer, link),
  );
  if (confirmed?.claim_id) {
    return {
      state: "confirmed",
      claim_id: confirmed.claim_id,
      diff_link: confirmed,
    };
  }
  const fresh = (diff.new_links ?? []).find((item) =>
    same_link(item, peer, link),
  );
  return { state: "new", diff_link: fresh ?? null };
}

export interface LinkIdentityDraft {
  isp: string;
  rated_mbps: string;
}

export interface LinkIdentityView {
  isp: string;
  rated_mbps: number;
}

export type LinkIdentityError = "invalid_isp" | "invalid_rated";

/** 额定带宽输入框是文本：空串 = 未填（提交 0），其余只收纯数字。 */
export function parse_rated_mbps(text: string): number | null | "invalid" {
  const raw = text.trim();
  if (raw === "") {
    return null;
  }
  if (!/^\d+$/.test(raw)) {
    return "invalid";
  }
  const value = Number(raw);
  if (!Number.isSafeInteger(value) || value > MAX_RATED_MBPS) {
    return "invalid";
  }
  if (value === 0) {
    return null;
  }
  return value;
}

export function link_identity_draft(link: {
  isp?: string | null;
  rated_mbps?: number | null;
}): LinkIdentityDraft {
  return {
    isp: link.isp ?? "",
    rated_mbps:
      link.rated_mbps !== undefined &&
      link.rated_mbps !== null &&
      link.rated_mbps > 0
        ? String(link.rated_mbps)
        : "",
  };
}

export function link_identity_view(
  draft: LinkIdentityDraft,
): LinkIdentityView | LinkIdentityError {
  const isp = draft.isp.trim();
  if ([...isp].length > MAX_ISP_CHARS || /[\u0000-\u001f\u007f]/.test(isp)) {
    return "invalid_isp";
  }
  const rated = parse_rated_mbps(draft.rated_mbps);
  if (rated === "invalid") {
    return "invalid_rated";
  }
  return { isp, rated_mbps: rated ?? 0 };
}

export function link_identity_dirty(
  link: { isp?: string | null; rated_mbps?: number | null },
  draft: LinkIdentityDraft,
): boolean {
  const view = link_identity_view(draft);
  if (typeof view === "string") {
    return true;
  }
  return (
    view.isp !== (link.isp ?? "").trim() ||
    view.rated_mbps !== (link.rated_mbps ?? 0)
  );
}
