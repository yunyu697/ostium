/**
 * 后端响应信封 `{ code, message, data }` 的统一解包。
 *
 * 基座拦截器 `applyInterceptors` 只剥到 HTTP 响应体一层，多数路由又在外面包了一层
 * `{ data: ... }`。接口层若直接 `return xxxAxios.get(...)`，调用方拿到的就是信封本身，
 * 读业务字段恒为 `undefined`，界面分支静默永不渲染，单测又常喂已解包对象，缺陷能活很久
 * （26.8.6 `list_apps.resource`、26.8.10 Flow 审计 `dangling` 都是这么漏的）。
 *
 * 对**直返裸体**的路由（如 `apps`、`prefs` 全部 `Json(...)`）它是恒等的，因此可无脑套。
 * `scripts/check_envelope.py` 会把「直返未解包」判红；确属裸体的接口文件用
 * `// envelope: bare` 标记声明，并在标记旁写明后端证据。
 *
 * 入参收 `unknown`：信封的形状因路由而异，让调用方按自己的类型显式给出泛型，
 * 比让 TS 从对象字面量反推一个「多一个 code 就报错」的联合类型靠谱。
 */
export function unwrap_body<T = unknown>(body: unknown): T {
  if (body !== null && typeof body === "object" && "data" in (body as object)) {
    return (body as { data: T }).data;
  }
  return body as T;
}
