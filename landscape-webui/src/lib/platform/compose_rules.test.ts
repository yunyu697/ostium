import { describe, expect, it } from "vitest";
import composeCard from "@/components/platform/ComposeWorkloadsCard.vue?raw";
import zhPlatform from "@/i18n/zh/platform/index.ts?raw";
import enPlatform from "@/i18n/en/platform/index.ts?raw";

describe("compose workload card", () => {
  it("actions and delete confirmation copy", () => {
    expect(composeCard).toContain(`@click="act(item, 'up')"`);
    expect(composeCard).toContain(`@click="act(item, 'down')"`);
    expect(composeCard).toContain(`@click="act(item, 'restart')"`);
    expect(composeCard).toContain("await workload_action(item.name, action)");
    expect(composeCard).toContain(`@positive-click="() => remove(item)"`);
    expect(composeCard).toContain("platform.compose.delete_confirm");
    expect(composeCard).toContain("await delete_workload(item.name)");
    expect(zhPlatform).toContain(
      "删除会停止容器并不可逆地移除项目目录，文件不会进回收站。",
    );
    expect(enPlatform).toContain(
      "Delete stops the containers and irreversibly removes the project directory.",
    );
  });
});
