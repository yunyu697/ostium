//! 宿主 Docker 的安装态与生命周期。
//!
//! 这里管的是宿主上的 `docker.service`（装没装、开没开机自启、跑没跑），
//! 不是 `LandscapeDockerService` 里的容器事件监听器。两者必须分开：
//! 监听器在本机常驻，Docker 没装时它也能「Running」，不能拿它冒充 Docker 状态。
//!
//! 动作串成一条链，失败就停在出错的那一步并把命令输出带回来：
//! - 部署：包管理器安装 → `systemctl enable --now docker` → 等 socket → 重连客户端
//! - 启用：`systemctl enable --now docker` → 等 socket → 重连客户端
//! - 禁用：先停事件监听（清掉容器路由）→ `systemctl disable --now docker`
//! - 卸载：停监听 → 禁用并停止 → 移除包（**保留 `/var/lib/docker` 数据**）

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tokio::process::Command;

use landscape::docker::LandscapeDockerService;
use landscape_common::docker::error::DockerError;

const DOCKER_SERVICE: &str = "docker";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockerHostAction {
    Install,
    Enable,
    Disable,
    Uninstall,
}

impl DockerHostAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "install" => Some(Self::Install),
            "enable" => Some(Self::Enable),
            "disable" => Some(Self::Disable),
            "uninstall" => Some(Self::Uninstall),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Enable => "enable",
            Self::Disable => "disable",
            Self::Uninstall => "uninstall",
        }
    }

    fn running_message(self) -> &'static str {
        match self {
            Self::Install => "正在安装 Docker 并设为开机自启",
            Self::Enable => "正在启用 Docker 并启动服务",
            Self::Disable => "正在停止 Docker 并取消开机自启",
            Self::Uninstall => "正在卸载 Docker（保留容器与镜像数据）",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackageManager {
    Apt,
    Dnf,
    Yum,
}

impl PackageManager {
    fn key(self) -> &'static str {
        match self {
            Self::Apt => "apt",
            Self::Dnf => "dnf",
            Self::Yum => "yum",
        }
    }
}

fn detect_package_manager() -> Option<PackageManager> {
    let candidates = [
        ("/usr/bin/apt-get", PackageManager::Apt),
        ("/bin/apt-get", PackageManager::Apt),
        ("/usr/bin/dnf", PackageManager::Dnf),
        ("/bin/dnf", PackageManager::Dnf),
        ("/usr/bin/yum", PackageManager::Yum),
        ("/bin/yum", PackageManager::Yum),
    ];
    candidates.iter().find(|(path, _)| Path::new(path).exists()).map(|(_, pm)| *pm)
}

fn docker_binary() -> Option<&'static str> {
    ["/usr/bin/docker", "/usr/local/bin/docker", "/bin/docker"]
        .into_iter()
        .find(|path| Path::new(path).exists())
}

fn docker_socket() -> bool {
    Path::new("/var/run/docker.sock").exists() || Path::new("/run/docker.sock").exists()
}

fn data_dir() -> bool {
    Path::new("/var/lib/docker").exists()
}

/// Debian 系的「这个包真被 dpkg 装过」。用 dpkg 的包清单文件判断，不额外起进程。
fn dpkg_installed(package: &str) -> bool {
    Path::new(&format!("/var/lib/dpkg/info/{package}.list")).exists()
}

fn managed_by_package(pm: PackageManager) -> bool {
    match pm {
        PackageManager::Apt => [
            "docker.io",
            "docker-ce",
            "docker-ce-cli",
            "docker-ce-rootless-extras",
            "moby-engine",
            // Debian 13 的 docker.io 不捆 CLI：docker-cli / docker-buildx /
            // containerd 是独立包，只 purge docker.io 会留下 docker 命令。
            "docker-cli",
            "docker-buildx",
            "containerd",
        ]
        .iter()
        .any(|p| dpkg_installed(p)),
        // rpm 没有同样轻量的清单入口；有包管理器且命令在就按可卸载处理，
        // 真卸不掉时动作本身会把 rpm 的输出带回来。
        PackageManager::Dnf | PackageManager::Yum => true,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionGate {
    pub available: bool,
    /// 稳定文案码，由前端翻译；不要在 UI 里直接展示。
    pub reason: String,
}

impl ActionGate {
    fn ok() -> Self {
        Self { available: true, reason: "ok".to_string() }
    }
    fn no(reason: &str) -> Self {
        Self { available: false, reason: reason.to_string() }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DockerHostActions {
    pub install: ActionGate,
    pub enable: ActionGate,
    pub disable: ActionGate,
    pub uninstall: ActionGate,
}

impl DockerHostActions {
    pub fn gate(&self, action: DockerHostAction) -> &ActionGate {
        match action {
            DockerHostAction::Install => &self.install,
            DockerHostAction::Enable => &self.enable,
            DockerHostAction::Disable => &self.disable,
            DockerHostAction::Uninstall => &self.uninstall,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DockerHostPhase {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct DockerHostOperation {
    pub action: String,
    pub phase: DockerHostPhase,
    pub message: String,
    pub started_at: u64,
    pub finished_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DockerHostStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub package_manager: Option<String>,
    pub managed: bool,
    pub active: bool,
    pub enabled: bool,
    pub socket: bool,
    pub data_dir: bool,
    pub service: String,
    pub actions: DockerHostActions,
    pub operation: Option<DockerHostOperation>,
}

#[derive(Debug)]
pub(crate) struct HostFacts {
    installed: bool,
    version: Option<String>,
    package_manager: Option<PackageManager>,
    managed: bool,
    active: bool,
    enabled: bool,
}

pub(crate) fn build_actions(facts: &HostFacts, busy: bool) -> DockerHostActions {
    if busy {
        return DockerHostActions {
            install: ActionGate::no("busy"),
            enable: ActionGate::no("busy"),
            disable: ActionGate::no("busy"),
            uninstall: ActionGate::no("busy"),
        };
    }

    let install = if facts.installed {
        ActionGate::no("already_installed")
    } else if facts.package_manager.is_none() {
        ActionGate::no("no_package_manager")
    } else {
        ActionGate::ok()
    };

    let enable = if !facts.installed {
        ActionGate::no("not_installed")
    } else if facts.active && facts.enabled {
        ActionGate::no("already_enabled")
    } else {
        ActionGate::ok()
    };

    // 「禁用」= 停服务 + 取消开机自启。已经两者都不在时没有可禁的。
    let disable = if !facts.installed {
        ActionGate::no("not_installed")
    } else if !facts.active && !facts.enabled {
        ActionGate::no("already_disabled")
    } else {
        ActionGate::ok()
    };

    let uninstall = if !facts.installed {
        ActionGate::no("not_installed")
    } else if !facts.managed {
        ActionGate::no("manual_install")
    } else {
        ActionGate::ok()
    };

    DockerHostActions { install, enable, disable, uninstall }
}

async fn run(
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
    secs: u64,
) -> Result<(i32, String, String), String> {
    let mut cmd = Command::new(program);
    cmd.args(args).kill_on_drop(true);
    for (key, value) in envs {
        cmd.env(key, value);
    }
    let fut = cmd.output();
    let out = tokio::time::timeout(Duration::from_secs(secs), fut)
        .await
        .map_err(|_| format!("{program} 执行超时（{secs}s）"))?
        .map_err(|e| format!("{program} 无法执行：{e}"))?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

fn last_lines(stdout: &str, stderr: &str, keep: usize) -> String {
    let raw = if stderr.trim().is_empty() { stdout } else { stderr };
    let lines: Vec<&str> = raw.lines().filter(|line| !line.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(keep);
    lines[start..].join(" / ")
}

fn command_failure(step: &str, code: i32, stdout: &str, stderr: &str) -> String {
    let tail = last_lines(stdout, stderr, 4);
    if tail.is_empty() {
        format!("{step}失败（退出码 {code}）")
    } else {
        format!("{step}失败：{tail}")
    }
}

async fn systemctl(args: &[&str], secs: u64) -> Result<(i32, String, String), String> {
    run("systemctl", args, &[], secs).await
}

async fn is_active() -> bool {
    matches!(systemctl(&["is-active", DOCKER_SERVICE], 5).await, Ok((0, out, _)) if out.trim() == "active")
}

async fn is_enabled() -> bool {
    match systemctl(&["is-enabled", DOCKER_SERVICE], 5).await {
        Ok((_, out, _)) => {
            let value = out.trim();
            value == "enabled" || value == "enabled-runtime"
        }
        Err(_) => false,
    }
}

async fn docker_version() -> Option<String> {
    let bin = docker_binary()?;
    match run(bin, &["--version"], &[], 10).await {
        Ok((0, out, _)) => {
            let line = out.lines().next().unwrap_or("").trim().to_string();
            if line.is_empty() { None } else { Some(line) }
        }
        _ => None,
    }
}

/// socket 文件在 stop / purge 后可能残留，不能拿它当 daemon 已就绪。
/// 这里真的问一次 daemon，拿到 Server.Version 才算可用。
async fn docker_api_ready() -> bool {
    let Some(bin) = docker_binary() else {
        return false;
    };
    match run(bin, &["version", "--format", "{{.Server.Version}}"], &[], 5).await {
        Ok((0, out, _)) => !out.trim().is_empty(),
        _ => false,
    }
}

async fn wait_api(secs: u64) -> bool {
    for _ in 0..secs {
        if docker_api_ready().await {
            return true;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    false
}

pub(crate) async fn read_facts() -> HostFacts {
    let package_manager = detect_package_manager();
    let version = docker_version().await;
    let managed = package_manager.map(managed_by_package).unwrap_or(false);
    let installed = managed || version.is_some() || docker_binary().is_some();
    let active = is_active().await;
    let enabled = is_enabled().await;

    HostFacts {
        installed,
        version,
        package_manager,
        managed,
        active,
        enabled,
    }
}

/// `/apps` 那一条要的五个事实：装没装、版本、服务在不在跑、开没开机自启、socket 通不通。
/// `HostFacts` 的字段在这个模块里是 private，`apps` 那边直接读会编译不过，所以在这里收口一次。
pub(crate) async fn apps_facts() -> (bool, Option<String>, bool, bool, bool) {
    let f = read_facts().await;
    (f.installed, f.version, f.active, f.enabled, docker_socket())
}

async fn wait_active(secs: u64) -> bool {
    for _ in 0..secs {
        if is_active().await {
            return true;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    false
}

async fn wait_socket(secs: u64) -> bool {
    for _ in 0..(secs * 2) {
        if docker_socket() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    false
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[derive(Default)]
struct HostState {
    operation: Option<DockerHostOperation>,
}

#[derive(Clone, Default)]
pub struct DockerHostManager {
    state: Arc<Mutex<HostState>>,
}

impl DockerHostManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.state
            .lock()
            .unwrap()
            .operation
            .as_ref()
            .is_some_and(|op| op.phase == DockerHostPhase::Running)
    }

    fn operation(&self) -> Option<DockerHostOperation> {
        self.state.lock().unwrap().operation.clone()
    }

    pub async fn status(&self) -> DockerHostStatus {
        let facts = read_facts().await;
        let busy = self.is_busy();
        let actions = build_actions(&facts, busy);
        DockerHostStatus {
            installed: facts.installed,
            version: facts.version,
            package_manager: facts.package_manager.map(|pm| pm.key().to_string()),
            managed: facts.managed,
            active: facts.active,
            enabled: facts.enabled,
            socket: docker_socket(),
            data_dir: data_dir(),
            service: format!("{DOCKER_SERVICE}.service"),
            actions,
            operation: self.operation(),
        }
    }

    /// 只负责占位与起任务；可用性由调用方在 `read_facts` 的结果上判过。
    pub fn start(
        &self,
        action: DockerHostAction,
        docker_service: LandscapeDockerService,
    ) -> Result<(), DockerError> {
        {
            let mut state = self.state.lock().unwrap();
            if state.operation.as_ref().is_some_and(|op| op.phase == DockerHostPhase::Running) {
                return Err(DockerError::HostBusy);
            }
            state.operation = Some(DockerHostOperation {
                action: action.key().to_string(),
                phase: DockerHostPhase::Running,
                message: action.running_message().to_string(),
                started_at: now_secs(),
                finished_at: None,
            });
        }

        let manager = self.clone();
        tokio::spawn(async move {
            let result = perform(action, docker_service).await;
            let mut state = manager.state.lock().unwrap();
            if let Some(op) = state.operation.as_mut() {
                op.finished_at = Some(now_secs());
                match result {
                    Ok(message) => {
                        op.phase = DockerHostPhase::Done;
                        op.message = message;
                    }
                    Err(message) => {
                        op.phase = DockerHostPhase::Failed;
                        op.message = message;
                    }
                }
            }
        });
        Ok(())
    }
}

async fn install_package(pm: PackageManager) -> Result<(), String> {
    match pm {
        PackageManager::Apt => {
            // index 过期但包已在缓存里时，update 失败不该一票否决安装；
            // 真正的结论由 install 的退出码决定。
            let _ = run("apt-get", &["update", "-qq"], &[], 300).await;
            let (code, out, err) = run(
                "apt-get",
                &["install", "-y", "docker.io"],
                &[("DEBIAN_FRONTEND", "noninteractive")],
                600,
            )
            .await?;
            if code != 0 {
                return Err(command_failure("安装 docker.io", code, &out, &err));
            }
        }
        PackageManager::Dnf => {
            let (code, out, err) = run("dnf", &["install", "-y", "docker"], &[], 600).await?;
            if code != 0 {
                return Err(command_failure("安装 docker", code, &out, &err));
            }
        }
        PackageManager::Yum => {
            let (code, out, err) = run("yum", &["install", "-y", "docker"], &[], 600).await?;
            if code != 0 {
                return Err(command_failure("安装 docker", code, &out, &err));
            }
        }
    }
    Ok(())
}

async fn apt_installed_docker_packages() -> Vec<&'static str> {
    [
        "docker.io",
        "docker-ce",
        "docker-ce-cli",
        "docker-ce-rootless-extras",
        "docker-buildx-plugin",
        "docker-compose-plugin",
        "containerd.io",
        "docker-cli",
        "docker-buildx",
        "containerd",
    ]
    .into_iter()
    .filter(|package| dpkg_installed(package))
    .collect()
}

async fn purge_package(pm: PackageManager) -> Result<(), String> {
    match pm {
        PackageManager::Apt => {
            let packages = apt_installed_docker_packages().await;
            if packages.is_empty() {
                return Err("没有找到由 apt 安装的 Docker 包，请手动卸载".to_string());
            }
            let mut args = vec!["purge", "-y"];
            args.extend(packages.iter().copied());
            let (code, out, err) =
                run("apt-get", &args, &[("DEBIAN_FRONTEND", "noninteractive")], 300).await?;
            if code != 0 {
                return Err(command_failure("卸载 Docker 包", code, &out, &err));
            }
        }
        PackageManager::Dnf => {
            let (code, out, err) = run(
                "dnf",
                &[
                    "remove",
                    "-y",
                    "docker",
                    "docker-ce",
                    "docker-ce-cli",
                    "containerd.io",
                    "docker-buildx-plugin",
                    "docker-compose-plugin",
                ],
                &[],
                300,
            )
            .await?;
            if code != 0 {
                return Err(command_failure("卸载 Docker 包", code, &out, &err));
            }
        }
        PackageManager::Yum => {
            let (code, out, err) = run(
                "yum",
                &[
                    "remove",
                    "-y",
                    "docker",
                    "docker-ce",
                    "docker-ce-cli",
                    "containerd.io",
                    "docker-buildx-plugin",
                    "docker-compose-plugin",
                ],
                &[],
                300,
            )
            .await?;
            if code != 0 {
                return Err(command_failure("卸载 Docker 包", code, &out, &err));
            }
        }
    }
    Ok(())
}

async fn enable_service() -> Result<(), String> {
    let (code, out, err) = systemctl(&["enable", "--now", DOCKER_SERVICE], 120).await?;
    if code != 0 {
        return Err(command_failure("启用 docker.service", code, &out, &err));
    }
    if !wait_active(60).await {
        return Err("docker.service 已下发启用，但 60 秒内没有进入 active".to_string());
    }
    if !wait_socket(20).await {
        return Err("docker.service 已处于 active，但 20 秒内没有出现 Docker socket".to_string());
    }
    if !wait_api(20).await {
        return Err("Docker socket 已出现，但 20 秒内 daemon API 仍未就绪".to_string());
    }
    Ok(())
}

async fn disable_service() -> Result<(), String> {
    let (code, out, err) = systemctl(&["disable", "--now", DOCKER_SERVICE], 120).await?;
    if code != 0 {
        return Err(command_failure("禁用 docker.service", code, &out, &err));
    }
    Ok(())
}

async fn refresh_listener(docker_service: &LandscapeDockerService) {
    docker_service.refresh_docker_client();
    docker_service.start_to_listen_event().await;
}

async fn perform(
    action: DockerHostAction,
    docker_service: LandscapeDockerService,
) -> Result<String, String> {
    match action {
        DockerHostAction::Install => {
            let pm = detect_package_manager()
                .ok_or_else(|| "没有识别到 apt / dnf / yum，无法自动部署 Docker".to_string())?;
            install_package(pm).await?;
            enable_service().await?;
            refresh_listener(&docker_service).await;
            let version = docker_version().await.unwrap_or_else(|| "版本未知".to_string());
            Ok(format!("Docker 已部署并启动（{version}）"))
        }
        DockerHostAction::Enable => {
            enable_service().await?;
            refresh_listener(&docker_service).await;
            Ok("Docker 已启用并在运行".to_string())
        }
        DockerHostAction::Disable => {
            docker_service.stop().await;
            disable_service().await?;
            docker_service.clear_docker_client();
            Ok("Docker 已停止，并取消开机自启".to_string())
        }
        DockerHostAction::Uninstall => {
            docker_service.stop().await;
            let _ = disable_service().await;
            let pm = detect_package_manager()
                .ok_or_else(|| "没有识别到 apt / dnf / yum，无法自动卸载".to_string())?;
            purge_package(pm).await?;
            docker_service.clear_docker_client();
            if docker_binary().is_some() {
                return Err("包已移除，但 docker 命令仍在，请手动检查残留安装".to_string());
            }
            // 卸载后 stop 留下的 socket 文件会骗过状态页；这里只删运行时 socket，
            // /var/lib/docker 里的容器、镜像与卷保持不动。
            let _ = tokio::fs::remove_file("/run/docker.sock").await;
            let _ = tokio::fs::remove_file("/var/run/docker.sock").await;
            Ok("Docker 已卸载，/var/lib/docker 中的容器、镜像与卷已保留".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(installed: bool, active: bool, enabled: bool, managed: bool) -> HostFacts {
        HostFacts {
            installed,
            version: installed.then(|| "Docker version test".to_string()),
            package_manager: Some(PackageManager::Apt),
            managed,
            active,
            enabled,
        }
    }

    #[test]
    fn absent_host_only_allows_install() {
        let gates = build_actions(&facts(false, false, false, false), false);
        assert!(gates.install.available);
        assert!(!gates.enable.available);
        assert!(!gates.disable.available);
        assert!(!gates.uninstall.available);
    }

    #[test]
    fn enabled_and_running_disables_enable_but_allows_disable() {
        let gates = build_actions(&facts(true, true, true, true), false);
        assert!(!gates.install.available);
        assert!(!gates.enable.available);
        assert_eq!(gates.enable.reason, "already_enabled");
        assert!(gates.disable.available);
        assert!(gates.uninstall.available);
    }

    #[test]
    fn enabled_but_stopped_still_needs_enable() {
        let gates = build_actions(&facts(true, false, true, true), false);
        assert!(gates.enable.available);
        assert!(gates.disable.available);
    }

    #[test]
    fn disabled_and_stopped_has_nothing_to_disable() {
        let gates = build_actions(&facts(true, false, false, true), false);
        assert!(gates.enable.available);
        assert!(!gates.disable.available);
        assert_eq!(gates.disable.reason, "already_disabled");
    }

    #[test]
    fn manual_binary_cannot_be_uninstalled_by_package_manager() {
        let gates = build_actions(&facts(true, true, true, false), false);
        assert!(!gates.uninstall.available);
        assert_eq!(gates.uninstall.reason, "manual_install");
    }

    #[test]
    fn busy_host_blocks_every_action() {
        let gates = build_actions(&facts(true, true, true, true), true);
        for gate in [&gates.install, &gates.enable, &gates.disable, &gates.uninstall] {
            assert!(!gate.available);
            assert_eq!(gate.reason, "busy");
        }
    }
}
