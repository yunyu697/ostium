import {
  get_docker_container_summarys,
  get_docker_images,
  get_docker_status,
} from "@/api/docker";
import type { DockerContainerSummary, DockerImageSummary } from "@/lib/docker";
import type { ServiceStatus } from "@landscape-router/types/api/schemas";
import { defineStore } from "pinia";
import { ref } from "vue";

export const useDockerStore = defineStore("docker_status", () => {
  const docker_status = ref<ServiceStatus>({ t: "stop" });

  const container_summarys = ref<DockerContainerSummary[]>([]);
  const images = ref<DockerImageSummary[]>([]);

  const page_active = ref(false);
  const initial_loading = ref(true);
  const container_error = ref(false);
  const image_error = ref(false);

  async function UPDATE_INFO() {
    if (!page_active.value) return;
    try {
      docker_status.value = await get_docker_status();
    } catch {
      docker_status.value = { t: "failed" };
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
      container_error.value = false;
      image_error.value = false;
    }
    page_active.value = active;
  }

  return {
    docker_status,
    container_summarys,
    images,
    initial_loading,
    container_error,
    image_error,
    UPDATE_INFO,
    SET_ACTIVE,
  };
});
