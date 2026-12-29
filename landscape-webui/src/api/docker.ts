import type { ServiceStatus } from "@landscape-router/types/api/schemas";
import axios from "axios";
import { applyInterceptors } from "@/api";
import { DockerContainerSummary, DockerImageSummary } from "@/lib/docker";
import { DockerCmd, PullImgTask } from "@landscape-router/types/api/schemas";
import {
  getDockerStatus as _getDockerStatus,
  startDockerStatus as _startDockerStatus,
  stopDockerStatus as _stopDockerStatus,
  getAllContainers,
  startContainer as _startContainer,
  stopContainer as _stopContainer,
  removeContainer as _removeContainer,
  runCmdContainer as _runCmdContainer,
} from "@landscape-router/types/api/docker/docker";
import {
  getAllDockerImages,
  pullDockerImage as _pullDockerImage,
  getDockerPullTasks,
  deleteDockerImage as _deleteDockerImage,
} from "@landscape-router/types/api/docker-images/docker-images";

const http = applyInterceptors(
  axios.create({ baseURL: "/api/v1", timeout: 30000 }),
);

export type DockerHostAction = "install" | "enable" | "disable" | "uninstall";
export type DockerHostPhase = "running" | "done" | "failed";

export interface DockerHostGate {
  available: boolean;
  /** 稳定文案码，例如 already_installed / not_installed / busy。 */
  reason: string;
}

export interface DockerHostOperation {
  action: DockerHostAction;
  phase: DockerHostPhase;
  message: string;
  started_at: number;
  finished_at: number | null;
}

export interface DockerHostStatus {
  installed: boolean;
  version: string | null;
  package_manager: string | null;
  managed: boolean;
  active: boolean;
  enabled: boolean;
  socket: boolean;
  data_dir: boolean;
  service: string;
  actions: {
    install: DockerHostGate;
    enable: DockerHostGate;
    disable: DockerHostGate;
    uninstall: DockerHostGate;
  };
  operation: DockerHostOperation | null;
}

export async function get_docker_host(): Promise<DockerHostStatus> {
  const { data } = await http.get("/docker/host");
  return data;
}

export async function run_docker_host_action(
  action: DockerHostAction,
): Promise<DockerHostStatus> {
  const { data } = await http.post(`/docker/host/${action}`);
  return data;
}

export async function get_docker_status(): Promise<ServiceStatus> {
  return _getDockerStatus();
}

export async function start_docker_service(): Promise<ServiceStatus> {
  return _startDockerStatus();
}

export async function stop_docker_service(): Promise<ServiceStatus> {
  return _stopDockerStatus();
}

export async function get_docker_container_summarys(): Promise<
  DockerContainerSummary[]
> {
  const data: any[] = (await getAllContainers({ silent: true })) as any;
  return data.map((d: any) => new DockerContainerSummary(d));
}

export async function start_container(name: string): Promise<void> {
  await _startContainer(name);
}

export async function stop_container(name: string): Promise<void> {
  await _stopContainer(name);
}

export async function remove_container(name: string): Promise<void> {
  await _removeContainer(name);
}

export async function run_cmd(docker_cmd: DockerCmd): Promise<void> {
  await _runCmdContainer(docker_cmd);
}

export async function get_docker_images(): Promise<DockerImageSummary[]> {
  const data: any[] = (await getAllDockerImages({ silent: true })) as any;
  return data.map((d: any) => new DockerImageSummary(d));
}

/**
 * `/docker/networks`：`LandscapeDockerNetwork` 的字段一一对应。
 * `/links` 的「容器网段」行要的是网桥名（`iface_name`）、网段（`ip_info`）与该网络上的容器，
 * 三者都在这个响应里，不另开后端口子。
 */
export interface DockerNetworkInfo {
  name: string;
  id: string;
  driver: string | null;
  iface_name: string;
  containers: Record<string, { name: string; mac: string | null }>;
  options: Record<string, string>;
  ip_info: { subnet_ip: string; prefix: number; gateway: string } | null;
}

export async function get_docker_networks(): Promise<DockerNetworkInfo[]> {
  const { data } = await http.get("/docker/networks");
  return (data ?? []) as DockerNetworkInfo[];
}

export async function pull_docker_image(image_name: string): Promise<void> {
  await _pullDockerImage({ image_name, tag: null });
}

export async function get_current_tasks(): Promise<PullImgTask[]> {
  return getDockerPullTasks();
}

export async function delete_docker_image(id: string): Promise<void> {
  await _deleteDockerImage(id);
}
