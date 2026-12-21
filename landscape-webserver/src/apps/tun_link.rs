//! mihomo TUN 网卡的受管链路登记。
//!
//! 这张网卡由 mihomo 自己创建、自己配地址、自己删；Ostium 既不该给它
//! 拨号，也不该给它做健康探测。唯一需要做的是把它登记成一个可以被流量
//! 规则引用的出口（`RouteOwner::Link`），网卡消失时撤销。
//!
//! 登记成「链路」而不是「WAN 链路」有三个刻意的差别：
//! - `default_route: false`：绝不参与内核默认路由的拼装，否则远程管理连接
//!   会被一起劫进代理，断线即失联；
//! - `dev_only_nexthop: true`：TUN 是点对点设备，没有可解析的邻居；
//! - `link_chain_id: 0`：不挂任何 from-LAN 出口链。mihomo 要的是原始报文，
//!   任何 NAT 或以太网改写都会让它认不出来。

use std::net::Ipv4Addr;

use uuid::Uuid;

use landscape::sys_service::route::IpRouteService;
use landscape_apps::AppId;
use landscape_common::sys_service::route_service::{RouteTargetInfo, WanRouteTarget};

use crate::app::LandscapeApp;

/// 固定 UUID：同一条链路在多次启停之间必须保持同一个 id，
/// 否则已经写进流量规则的 `link_id` 会指向一条不存在的链路，流量被直接丢弃。
/// 定义放在 `landscape_common`，因为流量规则的外键校验也要认这个 id。
pub const MIHOMO_TUN_LINK_ID: Uuid = landscape_common::wan_link::MIHOMO_TUN_LINK_ID;

/// mihomo gvisor 栈为 TUN 使用的设备名（与 `compile.rs` 写出的 `tun.device` 一致）。
pub const MIHOMO_TUN_IFACE: &str = landscape_common::wan_link::MIHOMO_TUN_IFACE;

/// sing-box TUN 的固定链路 id 与设备名。
pub const SINGBOX_TUN_LINK_ID: Uuid = landscape_common::wan_link::SINGBOX_TUN_LINK_ID;
pub const SINGBOX_TUN_IFACE: &str = landscape_common::wan_link::SINGBOX_TUN_IFACE;

/// 升级过渡：旧命名 `landscape-tun` / `landscape-tun2`。应用配置还没按新
/// `<应用>-tun` 重写时，这里仍认它，否则升级瞬间会把一张存在的 TUN 判成不存在。
const MIHOMO_TUN_IFACE_LEGACY: &str = landscape_common::wan_link::MIHOMO_TUN_IFACE_LEGACY;
const SINGBOX_TUN_IFACE_LEGACY: &str = landscape_common::wan_link::SINGBOX_TUN_IFACE_LEGACY;

/// 按新名字找网卡，找不到再退回旧名字。返回值第二项表示「用的是旧名字」。
async fn find_app_tun(
    name: &str,
    legacy: &str,
) -> Option<(landscape_common::dev::LandscapeInterface, bool)> {
    if let Some(iface) = landscape::get_iface_by_name(name).await {
        return Some((iface, false));
    }
    landscape::get_iface_by_name(legacy).await.map(|iface| (iface, true))
}

/// sing-box 的 TUN 地址（与 `landscape-apps/src/singbox.rs` 的 `SB_TUN_ADDR` 一致）。
const SINGBOX_TUN_ADDR: Ipv4Addr = Ipv4Addr::new(198, 19, 0, 1);
const SINGBOX_TUN_PEER: Ipv4Addr = Ipv4Addr::new(198, 19, 0, 2);

/// mihomo gvisor 栈给这张网卡配的地址与掩码。
const MIHOMO_TUN_ADDR: Ipv4Addr = Ipv4Addr::new(198, 18, 0, 1);
/// 点对点设备的对端地址。它不响应任何东西，只用于构造一个合法的出口条目。
const MIHOMO_TUN_PEER: Ipv4Addr = Ipv4Addr::new(198, 18, 0, 2);

/// 把 TUN 网卡登记成受管链路。
///
/// 网卡还没出现是常态（mihomo 刚启动），所以这里等一小段时间；
/// 等不到就返回一句原因，由调用方决定要不要告诉用户。
/// 只给 TUN 自己打开转发，不动全局。
///
/// 出方向不用转发：LAN 包在 `tc_lan_ingress` 里就被 redirect 进 TUN 了，绕过了
/// 内核的转发决策。**回程**才需要：mihomo 处理完把包写回 TUN，是以太网层之前的
/// L3 帧，只能交给内核协议栈，由内核决定送去 br-lan。
///
/// 但「回程需要转发」不等于「整机都要转发」。Linux 的转发判定看的是**入接口**
/// 的 `conf/<iface>/forwarding`，`/proc/sys/net/ipv4/ip_forward` 只是 `all`
/// 的别名。写单个接口不会传播到 `all`：实测写 `landscape-tun/forwarding=1`
/// 之后 `all`、`br-lan`、`ens18` 全部保持 0，而客户机回程照常通（1.1.1.1
/// 的 trace 返回代理出口 IP，ping 210ms 全通）。
///
/// 所以这里刻意**不写** `ip_forward`：全局开关保持用户原来的值，其他接口的
/// 转发策略一个字节都不动，只有从这张 TUN 进来的包会被内核转发。
///
/// mihomo 每次重启都会重建网卡，per-device 的 sysctl 随之复位，因此每次注册
/// 都要重新写一次（`watch_loop` 已经保证这一点）。
fn ensure_tun_ipv4_forward(iface: &str) {
    let path = format!("/proc/sys/net/ipv4/conf/{iface}/forwarding");
    match std::fs::write(&path, "1") {
        Ok(()) => tracing::info!(path, "ipv4 forwarding enabled on tun interface only"),
        Err(err) => tracing::warn!(
            error = %err,
            path,
            "关不开 TUN 的按接口转发：局域网流量能进 TUN，但回程会被内核丢弃"
        ),
    }
}

pub async fn register(state: &LandscapeApp) -> Result<u32, String> {
    register_tun_in(
        &state.route_service,
        MIHOMO_TUN_IFACE,
        MIHOMO_TUN_IFACE_LEGACY,
        MIHOMO_TUN_LINK_ID,
        MIHOMO_TUN_ADDR,
        MIHOMO_TUN_PEER,
    )
    .await
}

/// 与 [`register`] 相同，但不依赖完整的 `LandscapeApp`：启动阶段只有路由服务可用。
pub async fn register_in(route_service: &IpRouteService) -> Result<u32, String> {
    register_tun_in(
        route_service,
        MIHOMO_TUN_IFACE,
        MIHOMO_TUN_IFACE_LEGACY,
        MIHOMO_TUN_LINK_ID,
        MIHOMO_TUN_ADDR,
        MIHOMO_TUN_PEER,
    )
    .await
}

pub async fn register_singbox_in(route_service: &IpRouteService) -> Result<u32, String> {
    register_tun_in(
        route_service,
        SINGBOX_TUN_IFACE,
        SINGBOX_TUN_IFACE_LEGACY,
        SINGBOX_TUN_LINK_ID,
        SINGBOX_TUN_ADDR,
        SINGBOX_TUN_PEER,
    )
    .await
}

async fn register_tun_in(
    route_service: &IpRouteService,
    iface_name: &str,
    legacy_name: &str,
    link_id: Uuid,
    addr: Ipv4Addr,
    peer: Ipv4Addr,
) -> Result<u32, String> {
    // 网卡名以内核里实际存在的那个为准（升级过渡期可能还是旧名字）。
    let (iface, legacy) = wait_for_iface(iface_name, legacy_name, 20).await?;
    let actual = iface.name.clone();
    if legacy {
        tracing::warn!(iface = %actual, expected = iface_name, "app tun uses the legacy name");
    }
    let info = RouteTargetInfo::new_gateway_v4(iface.index, &actual, None, addr, peer, false);
    let mut target = WanRouteTarget::link(0, info);
    // TUN 是点对点设备：没有 ARP 可达的网关，内核与数据面都只能按设备出包。
    target.info.dev_only_nexthop = true;
    // 面板重启后路由表是空的，SystemFlow 的 active 记录还在。这里按库里的
    // 真实状态恢复「只做 LAN 默认」标记，避免重启把局域网悄悄退回物理 WAN。
    target.info.lan_only_default = crate::apps::wiring::tun_default_requested(link_id).await;

    route_service.insert_ipv4_link_route(link_id, target).await;
    ensure_tun_ipv4_forward(&actual);
    tracing::info!(
        ifindex = iface.index,
        iface = %actual,
        addr = %format!("{addr}/30"),
        "app tun registered as a route target"
    );
    Ok(iface.index)
}

fn tun_enabled_on_disk() -> bool {
    // 单一实现：与接线出口同一个读法（`apps::tun_flag`），这里只回答布尔。
    super::tun_flag(AppId::Mihomo).unwrap_or(false)
}

/// 守护「网卡」与「路由槽」的一致性。
///
/// mihomo 是独立 systemd 单元：面板重启不影响它，它自己重启也不影响面板。
/// 但它每次重启都会销毁并重建 `landscape-tun`，ifindex 随之递增（实测 8 → 11 → 12）。
/// eBPF 跳转用的是**数字** ifindex，不看设备名，路由槽里留着旧值就等于把局域网流量
/// 扔向一个已经不存在的设备。而本机 curl 仍然通（内核路由按设备名解析），所以这个
/// 断裂在面板上完全看不出来，只有局域网客户端才会不通。
///
/// 因此不能只在 app_start 注册一次，必须持续比对。5 秒一轮，开销可以忽略。
pub async fn watch_loop(route_service: IpRouteService) {
    let mut registered: Option<u32> = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        if !tun_enabled_on_disk() {
            registered = None;
            continue;
        }
        let Some((iface, legacy)) = find_app_tun(MIHOMO_TUN_IFACE, MIHOMO_TUN_IFACE_LEGACY).await
        else {
            // mihomo 没在跑（或 TUN 初始化失败），等它回来。
            registered = None;
            continue;
        };
        if legacy {
            tracing::warn!(
                iface = %iface.name,
                expected = MIHOMO_TUN_IFACE,
                "mihomo tun still uses the legacy name; it will switch to the expected name on next app start"
            );
        }
        if registered == Some(iface.index) {
            continue;
        }
        let prev = registered;
        match register_in(&route_service).await {
            Ok(ifindex) => {
                registered = Some(ifindex);
                tracing::info!(ifindex, prev = ?prev, "mihomo tun link (re)registered");
            }
            Err(reason) => {
                registered = None;
                tracing::warn!(reason, "mihomo tun link registration failed, will retry");
            }
        }
    }
}

/// 守护 sing-box 的 `landscape-tun2`。sing-box 是否开 TUN 由它自己的配置
/// 决定；这里只看网卡是否出现，出现就登记，消失就撤销。
pub async fn watch_singbox_loop(route_service: IpRouteService) {
    let mut registered: Option<u32> = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        let Some((iface, legacy)) = find_app_tun(SINGBOX_TUN_IFACE, SINGBOX_TUN_IFACE_LEGACY).await
        else {
            registered = None;
            continue;
        };
        if legacy {
            tracing::warn!(
                iface = %iface.name,
                expected = SINGBOX_TUN_IFACE,
                "sing-box tun still uses the legacy name; it will switch to the expected name on next app start"
            );
        }
        if registered == Some(iface.index) {
            continue;
        }
        let prev = registered;
        match register_singbox_in(&route_service).await {
            Ok(ifindex) => {
                registered = Some(ifindex);
                tracing::info!(ifindex, prev = ?prev, "sing-box tun link (re)registered");
                crate::apps::wiring::on_app_started(landscape_apps::AppId::SingBox).await;
            }
            Err(reason) => {
                registered = None;
                tracing::warn!(reason, "sing-box tun link registration failed, will retry");
            }
        }
    }
}

/// 撤销登记。网卡已经没了也要能安全执行，所以不检查 ifindex。
pub async fn unregister(state: &LandscapeApp) {
    state.route_service.remove_ipv4_link_route(MIHOMO_TUN_LINK_ID).await;
    tracing::info!(iface = MIHOMO_TUN_IFACE, "mihomo tun route target withdrawn");
}

/// sing-box 的 TUN 撤销。与 mihomo 分开，因为两条链路 id 不同，而且
/// sing-box 也能成为 active；只撤 mihomo 会让局域网继续指向已停的
/// `landscape-tun2`。
pub async fn unregister_singbox(state: &LandscapeApp) {
    state.route_service.remove_ipv4_link_route(SINGBOX_TUN_LINK_ID).await;
    tracing::info!(iface = SINGBOX_TUN_IFACE, "sing-box tun route target withdrawn");
}

/// 网卡存在与否直接查 netlink，不读缓存：网卡是进程刚建出来的，缓存还没刷新。
/// 先按首选名字查，查不到再接受旧名字（升级过渡期配置还没重生成）。
async fn wait_for_iface(
    name: &str,
    legacy: &str,
    seconds: u64,
) -> Result<(landscape_common::dev::LandscapeInterface, bool), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    loop {
        if let Some(iface) = landscape::get_iface_by_name(name).await {
            return Ok((iface, false));
        }
        if let Some(iface) = landscape::get_iface_by_name(legacy).await {
            return Ok((iface, true));
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "等了 {seconds}s 还没看到网卡 {name}（旧名 {legacy}）：应用可能没起来，或 TUN 初始化失败（日志里找 Start TUN listening error）"
            ));
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
}
