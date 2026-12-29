import { useThemeVars } from "naive-ui";

export const LAND_REDIRECT_ID_KEY = "ld_flow_edge";

export interface DockerPort {
  IP?: string;
  PrivatePort?: number;
  PublicPort?: number;
  Type?: string;
}

export class DockerContainerSummary {
  Created: number | undefined;
  Names: string[] | undefined;
  State: DockerContainerStatus | undefined;
  Image: string | undefined;
  Labels: Map<string, string> | undefined;
  Ports: DockerPort[] | undefined;

  constructor(obj?: {
    Created?: number;
    Names?: string[];
    State?: DockerContainerStatus;
    Image?: string;
    Labels?: any | undefined;
    Ports?: DockerPort[] | undefined;
  }) {
    this.Created = obj?.Created;
    this.Names = obj?.Names;
    this.State = obj?.State;
    this.Image = obj?.Image;
    this.Ports = obj?.Ports;
    if (obj?.Labels !== undefined) {
      let map = new Map<string, string>();
      for (const [key, value] of Object.entries(obj?.Labels)) {
        map.set(key, value as string);
      }
      this.Labels = map;
    }
  }

  get_color() {
    const themeVars = useThemeVars();
    return this.State === DockerContainerStatus.running
      ? themeVars.value.successColor
      : "";
  }

  get_redirect_id(): string | undefined {
    if (this.Labels) {
      return this.Labels.get(LAND_REDIRECT_ID_KEY);
    }
  }
}

export class DockerImageSummary {
  Id: string;
  Created: number | undefined;
  Labels: Map<string, string> | undefined;
  RepoTags: string[] | undefined;
  Size: number | undefined;
  constructor(obj?: {
    Id: string;
    Created?: number;
    Labels?: any | undefined;
    RepoTags: string[];
    Size: number | undefined;
  }) {
    this.Id = obj?.Id ?? "";
    this.Created = obj?.Created;
    this.RepoTags = obj?.RepoTags;
    this.Size = obj?.Size;
    if (obj?.Labels !== undefined) {
      let map = new Map<string, string>();
      for (const [key, value] of Object.entries(obj?.Labels)) {
        map.set(key, value as string);
      }
      this.Labels = map;
    }
  }
}

export function dockerPortText(ports?: DockerPort[]): string {
  if (!ports || ports.length === 0) return "";
  const seen = new Set<string>();
  const out: string[] = [];
  for (const port of ports) {
    // 未发布到宿主机的映射，Docker 会省略 PublicPort；个别版本回 null，别把 null 印进界面
    if (port.PublicPort === undefined || port.PublicPort === null) continue;
    const type = port.Type || "tcp";
    const host = port.IP || "0.0.0.0";
    const text = `${host}:${port.PublicPort} → ${port.PrivatePort ?? "-"}/${type}`;
    if (seen.has(text)) continue;
    seen.add(text);
    out.push(text);
  }
  return out.join(" · ");
}

/** 宿主端口按「协议 + 端口」计冲突；同一容器内的多条映射不算冲突。 */
export function dockerPortConflicts(
  containers: DockerContainerSummary[],
): number {
  const owners = new Map<string, Set<string>>();
  for (const container of containers) {
    const name =
      container.Names?.[0]?.replace(/^\/+/, "") ?? container.Image ?? "";
    for (const port of container.Ports ?? []) {
      // 未发布到宿主机的映射，Docker 会省略 PublicPort；个别版本回 null，别把 null 印进界面
      if (port.PublicPort === undefined || port.PublicPort === null) continue;
      const key = `${port.Type || "tcp"}:${port.PublicPort}`;
      const set = owners.get(key) ?? new Set<string>();
      set.add(name);
      owners.set(key, set);
    }
  }
  let conflicts = 0;
  for (const set of owners.values()) if (set.size > 1) conflicts += 1;
  return conflicts;
}

export enum DockerContainerStatus {
  created = "created",
  restarting = "restarting",
  running = "running",
  removing = "removing",
  paused = "paused",
  exited = "exited",
  dead = "dead",
}

export class DockerBtnShow {
  start: boolean;
  stop: boolean;
  pause: boolean;
  unpause: boolean;
  remove: boolean;

  constructor(status: DockerContainerStatus | undefined) {
    this.start = false;
    this.stop = false;
    this.pause = false;
    this.unpause = false;
    this.remove = true;
    // 根据不同的状态设置按钮显示
    switch (status) {
      case DockerContainerStatus.created:
        this.start = true; // 容器是 created 时，可以启动
        this.remove = true; // 可以删除容器
        break;

      case DockerContainerStatus.running:
        this.stop = true; // 容器运行中时，可以停止
        this.pause = true; // 可以暂停容器
        this.remove = true; // 可以删除容器
        break;

      case DockerContainerStatus.paused:
        this.unpause = true; // 容器暂停时，可以恢复
        this.stop = true; // 也可以停止
        this.remove = true; // 可以删除容器
        break;

      case DockerContainerStatus.exited:
        this.start = true; // 容器停止后，可以重启
        this.remove = true; // 可以删除容器
        break;

      case DockerContainerStatus.restarting:
        this.stop = true; // 容器重启中时，可以停止
        this.remove = true; // 可以删除容器
        break;

      case DockerContainerStatus.dead:
        this.remove = true; // 死亡状态下，唯一可操作的就是删除
        break;

      case DockerContainerStatus.removing:
        // 容器在移除状态下，没有任何操作按钮
        this.remove = false; // 容器正在移除中，没有其他操作
        break;
    }
  }
}
