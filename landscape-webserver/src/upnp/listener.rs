//! 后台监听：SSDP 发现应答 + 租约回收。
//!
//! 只在 `UpnpConfig::enabled` 打开时工作，关掉就什么都不做——包括不加入组播组，
//! 否则局域网里依然会"看见"这台网关。

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};

use landscape_common::service::controller::ConfigStoreController;

use crate::LandscapeApp;
use crate::upnp::now_secs_f64;
use crate::upnp::ssdp::{self, MULTICAST_ADDR};

/// 租约回收节奏。30 秒足够精确：租约本来就是小时级，晚删几十秒不影响。
const REAP_INTERVAL: Duration = Duration::from_secs(30);
/// SSDP NOTIFY 重发间隔（规范建议小于 max-age/2）。
const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(600);

pub fn spawn(state: LandscapeApp) {
    tokio::spawn(reaper_loop(state.clone()));
    tokio::spawn(ssdp_loop(state.clone()));
    tokio::spawn(natpmp_loop(state));
}

async fn reaper_loop(state: LandscapeApp) {
    let mut ticker = tokio::time::interval(REAP_INTERVAL);
    loop {
        ticker.tick().await;
        let results = {
            let service = state.managed.static_nat4_mapping_service.clone();
            state
                .upnp
                .reap(now_secs_f64(), move |rule_id| {
                    let service = service.clone();
                    async move { service.delete(rule_id).await.map(|_| ()).map_err(|e| e.to_string()) }
                })
                .await
        };
        for (rule_id, outcome) in results {
            if let Err(err) = outcome {
                // 删不掉就留着，下一轮再试——丢了记录就再也删不掉了。
                tracing::warn!("UPnP 租约回收失败 rule={rule_id}: {err}");
            }
        }
    }
}

async fn ssdp_loop(state: LandscapeApp) {
    loop {
        if !state.upnp.config().await.enabled {
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        }
        match serve_ssdp(state.clone()).await {
            Ok(()) => {}
            Err(err) => {
                tracing::warn!("SSDP 监听退出：{err}");
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        }
    }
}

/// NAT-PMP 与 IGD 共用 `enabled` 总开关，另加 `allow_natpmp`：5351 是明文
/// 无鉴权协议，允许单独关掉而不影响 IGD。
async fn natpmp_loop(state: LandscapeApp) {
    loop {
        let config = state.upnp.config().await;
        if !(config.enabled && config.allow_natpmp) {
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        }
        match serve_natpmp(state.clone()).await {
            Ok(()) => {}
            Err(err) => {
                tracing::warn!("NAT-PMP 监听退出：{err}");
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        }
    }
}

async fn serve_natpmp(state: LandscapeApp) -> std::io::Result<()> {
    let socket =
        tokio::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, crate::upnp::natpmp::PORT)).await?;
    let mut buffer = vec![0u8; 1500];

    loop {
        let config = state.upnp.config().await;
        if !(config.enabled && config.allow_natpmp) {
            return Ok(());
        }

        let received =
            tokio::time::timeout(Duration::from_secs(30), socket.recv_from(&mut buffer)).await;
        if let Ok(Ok((len, peer))) = received
            && let Some(response) =
                crate::upnp::natpmp::handle_datagram(&state, peer.ip(), &buffer[..len]).await
        {
            let _ = socket.send_to(&response, peer).await;
        }
    }
}

/// 绑定 1900 并加入 239.255.255.250。绑定失败（端口被占）会返回错误，
/// 外层退避后重试——不能因此把整个进程搞挂。
async fn serve_ssdp(state: LandscapeApp) -> std::io::Result<()> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    let bind: SocketAddr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, 1900));
    socket.bind(&bind.into())?;

    let local_ip = state
        .route_service
        .get_ipv4_lan_cidrs()
        .await
        .into_iter()
        .map(|(network, _)| network)
        .next();
    if let Some(ip) = local_ip {
        // 加入组播组：不 join 就收不到 M-SEARCH。
        let _ = socket.join_multicast_v4(&Ipv4Addr::new(239, 255, 255, 250), &ip);
    }

    let socket = tokio::net::UdpSocket::from_std(socket.into())?;
    announce(&state, &socket).await;

    let mut buffer = vec![0u8; 2048];
    let mut last_announce = tokio::time::Instant::now();

    loop {
        if !state.upnp.config().await.enabled {
            // 关掉了就退出，外层循环会等开关重新打开再绑。
            return Ok(());
        }

        let received =
            tokio::time::timeout(Duration::from_secs(30), socket.recv_from(&mut buffer)).await;
        if let Ok(Ok((len, peer))) = received {
            let Some(request) = ssdp::parse_search(&buffer[..len]) else { continue };
            let Some(st) = ssdp::answer_for(&request.target) else { continue };
            let location = format!(
                "https://{}/{}",
                local_location_host(&state, peer).await,
                "upnp/rootDesc.xml"
            );
            let response =
                ssdp::build_search_response(&location, &state.upnp.udn(), st, &http_date());
            let _ = socket.send_to(&response, peer).await;
        }

        if last_announce.elapsed() >= ANNOUNCE_INTERVAL {
            announce(&state, &socket).await;
            last_announce = tokio::time::Instant::now();
        }
    }
}

async fn announce(state: &LandscapeApp, socket: &tokio::net::UdpSocket) {
    let Some(ip) = state
        .route_service
        .get_ipv4_lan_cidrs()
        .await
        .into_iter()
        .map(|(network, _)| network)
        .next()
    else {
        return;
    };
    let location = format!("https://{ip}/upnp/rootDesc.xml");
    let notify = ssdp::build_notify(&location, &state.upnp.udn(), &http_date());
    let target: SocketAddr = MULTICAST_ADDR.parse().unwrap_or_else(|_| {
        SocketAddr::from(SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1900))
    });
    let _ = socket.send_to(&notify, target).await;
}

/// 设备描述里的地址用本机 LAN 地址，而不是对端地址：客户端可能从别的网段来。
async fn local_location_host(state: &LandscapeApp, peer: SocketAddr) -> String {
    let ip = state
        .route_service
        .get_ipv4_lan_cidrs()
        .await
        .into_iter()
        .map(|(network, _)| network)
        .next();
    match ip {
        Some(ip) => ip.to_string(),
        None => peer.ip().to_string(),
    }
}

/// RFC1123 日期。不引 chrono，就手算公历——这个头是可选的，
/// 但既然发了就必须是真时间，不能糊一个假串。
fn http_date() -> String {
    let secs = now_secs_f64() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let weekday = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][(days.rem_euclid(7)) as usize];
    let month_name =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
            [(month - 1) as usize];
    format!(
        "{weekday}, {day:02} {month_name} {year} {:02}:{:02}:{:02} GMT",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant 的 civil_from_days：把「1970-01-01 起的天数」换成公历。
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multicast_target_is_parsable() {
        let addr: SocketAddr = MULTICAST_ADDR.parse().unwrap();
        assert_eq!(addr.port(), 1900);
        assert!(addr.ip().is_multicast());
    }

    #[test]
    fn http_date_is_real_rfc1123() {
        // 1970-01-01 是周四；1971-01-01 是周五。
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(365), (1971, 1, 1));
        assert_eq!(civil_from_days(20_717), (2026, 9, 21));
    }
}
