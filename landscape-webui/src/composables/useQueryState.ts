import { computed, type WritableComputedRef } from "vue";
import {
  useRoute,
  useRouter,
  type LocationQuery,
  type LocationQueryRaw,
} from "vue-router";

/**
 * 页面内选中态（筛选 chip / 页签 / 开关）统一走路由 query：
 * 点击即 router.replace 写回，刷新或复制链接后按同一个 query 恢复。
 */
export function read_query_value<T extends string>(
  query: LocationQuery,
  key: string,
  fallback: T,
  allowed?: readonly T[],
): T {
  const raw = query[key];
  const value = Array.isArray(raw) ? raw[0] : raw;
  if (typeof value !== "string" || value === "") return fallback;
  if (allowed && !allowed.includes(value as T)) return fallback;
  return value as T;
}

export function with_query_value<T extends string>(
  query: LocationQuery,
  key: string,
  value: T,
  fallback: T,
  allowed?: readonly T[],
): LocationQueryRaw {
  const next: LocationQueryRaw = { ...query };
  const resolved = allowed && !allowed.includes(value) ? fallback : value;
  if (resolved === fallback) delete next[key];
  else next[key] = resolved;
  return next;
}

export function useQueryState<T extends string>(
  key: string,
  fallback: T,
  allowed?: readonly T[],
): WritableComputedRef<T> {
  const route = useRoute();
  const router = useRouter();
  return computed<T>({
    get: () => read_query_value(route.query, key, fallback, allowed),
    set: (value) => {
      const query = with_query_value(
        route.query,
        key,
        value,
        fallback,
        allowed,
      );
      void router
        .replace({ path: route.path, query, hash: route.hash })
        .catch(() => {});
    },
  });
}
