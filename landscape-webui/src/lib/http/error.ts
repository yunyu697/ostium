/**
 * API 失败的统一取文案与弹提示。
 *
 * 为什么要有这一层：拦截器（`src/api/index.ts`）在拿到 4xx/5xx 时已经按
 * `error_id + args` 翻好文案并弹过一次，然后把 `response.data` 原样 reject 给页面。
 * 页面侧以前自己写一份 `errorText()` 再 `message.error()`，于是同一次失败会弹两条，
 * 第二条还是 `[object Object]`——reject 出来的是对象，`String()` 就这个结果。
 *
 * 这里把两件事各归一处：
 *   errorText()  —— 把 reject 值翻成人读的一行（后端的 message 优先）；
 *   notifyError() —— 只在拦截器没弹过（没有 response：断网、超时）时补一条。
 */
type ApiRejection = {
  /** 后端给的人读文案（`response.data.message`）。 */
  message?: unknown;
  /** 拦截器是否已经弹过提示；弹过就不再重复。 */
  displayed?: boolean;
};

function asRejection(error: unknown): ApiRejection | null {
  if (typeof error !== "object" || error === null) return null;
  return error as ApiRejection;
}

/** 把任意 reject 值翻成一行文案；拿不到就退回 `String()`。 */
export function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  const body = asRejection(error);
  if (body && typeof body.message === "string" && body.message) {
    return body.message;
  }
  return String(error);
}

type MessageApi = { error: (content: string) => void };

/** 补弹失败提示；拦截器已弹过的跳过。 */
export function notifyError(api: MessageApi, error: unknown): void {
  const body = asRejection(error);
  if (body && body.displayed) return;
  api.error(errorText(error));
}
