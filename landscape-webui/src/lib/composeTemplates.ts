export interface ComposeTemplate {
  id: string;
  name: string;
  description: string;
  project: string;
  open_port: number;
  warning?: string;
  yaml: string;
}

/**
 * Wave 3 的 Compose 模板只做“可用的起点”，不替用户编配置。
 * 保存前仍由宿主 docker compose config -q 校验；端口占用先看端口占用卡。
 */
export const COMPOSE_TEMPLATES: ComposeTemplate[] = [
  {
    id: "netdata",
    name: "netdata",
    description: "主机与容器实时监控，外链打开，不复刻它的图表。",
    project: "netdata",
    open_port: 19999,
    warning:
      "netdata 没有内置登录。打开的是 19999 端口的原面板，请只在可信内网使用，不要直接暴露到公网。",
    yaml: `services:
  netdata:
    image: docker.m.daocloud.io/netdata/netdata:stable
    container_name: netdata
    hostname: ostium
    pid: host
    restart: unless-stopped
    ports:
      - "0.0.0.0:19999:19999"
    cap_add:
      - SYS_PTRACE
      - SYS_ADMIN
    security_opt:
      - apparmor:unconfined
    volumes:
      - netdata-config:/etc/netdata
      - netdata-lib:/var/lib/netdata
      - netdata-cache:/var/cache/netdata
      - /etc/passwd:/host/etc/passwd:ro
      - /etc/group:/host/etc/group:ro
      - /proc:/host/proc:ro
      - /sys:/host/sys:ro
      - /etc/os-release:/host/etc/os-release:ro
      - /var/run/docker.sock:/var/run/docker.sock:ro
volumes:
  netdata-config:
  netdata-lib:
  netdata-cache:
`,
  },
  {
    id: "homeassistant",
    name: "Home Assistant",
    description: "家庭自动化主控，host 网络，Web 8123。",
    project: "homeassistant",
    open_port: 8123,
    warning:
      "首次启动后按 Home Assistant 引导完成账号与集成配置；路由器上不建议再挂大量插件。",
    yaml: `services:
  homeassistant:
    image: ghcr.io/home-assistant/home-assistant:stable
    container_name: homeassistant
    restart: unless-stopped
    network_mode: host
    privileged: true
    environment:
      - TZ=Asia/Shanghai
    volumes:
      - ./config:/config
      - /etc/localtime:/etc/localtime:ro
      - /run/dbus:/run/dbus:ro
`,
  },
  {
    id: "zigbee2mqtt",
    name: "Zigbee2MQTT",
    description: "Zigbee 网关，host 网络，Web 8080；MQTT 默认连本机 1883。",
    project: "zigbee2mqtt",
    open_port: 8080,
    warning:
      "先确认 Zigbee USB 适配器路径（默认 /dev/ttyUSB0），并在 data/configuration.yaml 里填写 MQTT 与串口；否则容器会反复重启。",
    yaml: `services:
  zigbee2mqtt:
    image: docker.m.daocloud.io/koenkk/zigbee2mqtt:latest
    container_name: zigbee2mqtt
    restart: unless-stopped
    network_mode: host
    environment:
      - TZ=Asia/Shanghai
    volumes:
      - ./data:/app/data
      - /run/udev:/run/udev:ro
    devices:
      - /dev/ttyUSB0:/dev/ttyUSB0
`,
  },
  {
    id: "esphome",
    name: "ESPHome",
    description: "ESP 固件编译与仪表盘，Web 6052。",
    project: "esphome",
    open_port: 6052,
    warning:
      "编译与 USB 串口需要 privileged；路由器资源有限，大批量编译建议放外部主机。",
    yaml: `services:
  esphome:
    image: ghcr.io/esphome/esphome:stable
    container_name: esphome
    restart: unless-stopped
    privileged: true
    ports:
      - "0.0.0.0:6052:6052"
    environment:
      - TZ=Asia/Shanghai
    volumes:
      - ./config:/config
      - /etc/localtime:/etc/localtime:ro
`,
  },
];

export function compose_template(id: string): ComposeTemplate | undefined {
  return COMPOSE_TEMPLATES.find((item) => item.id === id);
}
