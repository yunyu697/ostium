import { defineStore } from "pinia";
import { ref } from "vue";
import { getWebAccessConfig, updateWebAccessConfig } from "@/api/web_access";

export const useWebAccessConfigStore = defineStore("web_access_config", () => {
  const port = ref(80);
  const httpsPort = ref(443);
  const livePort = ref(80);
  const liveHttpsPort = ref(443);
  const expectedHash = ref("");
  const available = ref(false);

  async function loadWebAccessConfig() {
    const {
      port: httpPort,
      https_port,
      live_port,
      live_https_port,
      hash,
    } = await getWebAccessConfig();
    port.value = httpPort;
    httpsPort.value = https_port;
    livePort.value = live_port;
    liveHttpsPort.value = live_https_port;
    expectedHash.value = hash;
    available.value = true;
  }

  async function saveWebAccessConfig(): Promise<boolean> {
    const result = await updateWebAccessConfig({
      port: port.value,
      https_port: httpsPort.value,
      expected_hash: expectedHash.value,
    });
    await loadWebAccessConfig();
    return result.restart_required;
  }

  return {
    port,
    httpsPort,
    livePort,
    liveHttpsPort,
    expectedHash,
    available,
    loadWebAccessConfig,
    saveWebAccessConfig,
  };
});
