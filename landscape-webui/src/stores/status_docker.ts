import {
  get_docker_container_summarys,
  get_docker_host,
  get_docker_images,
} from "@/api/docker";
import type { DockerContainerSummary, DockerImageSummary } from "@/lib/docker";
import type { DockerHostStatus } from "@/api/docker";
import type { ServiceStatus } from "@landscape-router/types/api/schemas";
import { defineStore } from "pinia";
import { ref } from "vue";

export const useDockerStore = defineStore("docker_status", () => {
  /** 内部事件监听器的旧状态，保留给旧组件读取；页面不再拿它判断宿主 Docker。 */
  const docker_status = ref<ServiceStatus>({ t: "stop" });

  const host = ref<DockerHostStatus | null>(null);
  const host_error = ref(false);

  const container_summarys = ref<DockerContainerSummary[]>([]);
  const images = ref<DockerImageSummary[]>([]);

  const page_active = ref(false);
  const initial_loading = ref(true);
  const container_error = ref(false);
  const image_error = ref(false);

  async function refresh_host(): Promise<DockerHostStatus | null> {
    try {
      host.value = await get_docker_host();
      host_error.value = false;
    } catch {
      host.value = null;
      host_error.value = true;
    }
    return host.value;
  }

  async function UPDATE_INFO() {
    if (!page_active.value) return;

    const current = await refresh_host();
    docker_status.value = current?.active
      ? { t: "running" }
      : current?.installed
        ? { t: "stop" }
        : { t: "failed" };

    const operation_running = current?.operation?.phase === "running";
    const can_read = Boolean(
      current?.installed && current.active && !operation_running,
    );

    if (!can_read) {
      // Docker 没装 / 没跑 / 正在切生命周期：不拿容器接口去碰运气，
      // 也不把空数组画成 0。页面按 host.active 显示「—」。
      container_summarys.value = [];
      images.value = [];
      container_error.value = false;
      image_error.value = false;
      initial_loading.value = false;
      return;
    }

    try {
      container_summarys.value = await get_docker_container_summarys();
      container_error.value = false;
    } catch {
      container_summarys.value = [];
      container_error.value = true;
    }
    try {
      images.value = await get_docker_images();
      image_error.value = false;
    } catch {
      images.value = [];
      image_error.value = true;
    }
    initial_loading.value = false;
  }

  function SET_ACTIVE(active: boolean) {
    if (active && !page_active.value) {
      initial_loading.value = true;
      host_error.value = false;
      container_error.value = false;
      image_error.value = false;
    }
    page_active.value = active;
  }

  return {
    docker_status,
    host,
    host_error,
    container_summarys,
    images,
    initial_loading,
    container_error,
    image_error,
    refresh_host,
    UPDATE_INFO,
    SET_ACTIVE,
  };
});
