import axios from "axios";
import { applyInterceptors } from "@/api";

const safeAxios = applyInterceptors(
  axios.create({ baseURL: "/api/v1/system", timeout: 30000 }),
);

export interface SafeModeSession {
  id: string;
  state: "armed" | "applied";
  started_at: number;
  expires_at: number;
  max_expires_at: number;
  heartbeat_at: number;
  applied_revision: string | null;
  backup_revision: string | null;
  baseline_sha256: string;
  last_error: string;
}

export interface SafeModeOutcome {
  state: "confirmed" | "rolled_back" | "cancelled";
  at: number;
  reason: string;
  revision: string | null;
}

export interface SafeModeStatus {
  active: boolean;
  session: SafeModeSession | null;
  seconds_left: number;
  now: number;
  outcome: SafeModeOutcome | null;
}

export interface SafeModeApplyResult {
  session_id: string;
  restart_requested: boolean;
  expires_at: number;
  backup_revision: string | null;
}

export async function getSafeMode(): Promise<SafeModeStatus> {
  const resp: any = await safeAxios.get("/safe-mode", { silent: true } as any);
  return resp?.data;
}

export async function startSafeMode(): Promise<SafeModeStatus> {
  const resp: any = await safeAxios.post("/safe-mode/start");
  return resp?.data;
}

export async function heartbeatSafeMode(
  session_id: string,
): Promise<SafeModeStatus> {
  const resp: any = await safeAxios.post("/safe-mode/heartbeat", {
    session_id,
  });
  return resp?.data;
}

export async function applySafeModeRevision(
  revision_id: string,
): Promise<SafeModeApplyResult> {
  const resp: any = await safeAxios.post(
    "/safe-mode/apply",
    { revision_id },
    { timeout: 120000 },
  );
  return resp?.data;
}

export async function confirmSafeMode(
  session_id: string,
): Promise<SafeModeStatus> {
  const resp: any = await safeAxios.post("/safe-mode/confirm", { session_id });
  return resp?.data;
}

export async function rollbackSafeMode(
  session_id: string,
): Promise<SafeModeStatus> {
  const resp: any = await safeAxios.post(
    "/safe-mode/rollback",
    { session_id },
    { timeout: 120000 },
  );
  return resp?.data;
}
