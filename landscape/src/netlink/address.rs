use std::net::{IpAddr, Ipv4Addr};

use futures::stream::TryStreamExt;
use netlink_packet_route::AddressFamily;
use netlink_packet_route::address::{AddressAttribute, AddressMessage};
use rtnetlink::Handle;
use serde::Serialize;

use super::handle::create_handle;

const NETLINK_EEXIST: i32 = -17;

fn is_netlink_file_exists(error: &rtnetlink::Error) -> bool {
    matches!(error, rtnetlink::Error::NetlinkError(msg) if msg.raw_code() == NETLINK_EEXIST)
}

#[derive(Serialize, Debug, Clone)]
pub struct LandscapeSingleIpInfo {
    pub address: IpAddr,
    pub is_permanent: bool,
    pub prefix_len: u8,
    pub ifindex: u32,
}

impl LandscapeSingleIpInfo {
    fn new(msg: AddressMessage) -> Option<Self> {
        // In newer versions, flags structure changed - check for IFA_F_PERMANENT bit
        let is_permanent =
            msg.header.flags.contains(netlink_packet_route::address::AddressHeaderFlags::Permanent);
        let mut address = None;
        let mut local = None;
        for each in msg.attributes.iter() {
            match each {
                AddressAttribute::Local(ip_addr) => local = Some(*ip_addr),
                AddressAttribute::Address(ip_addr) => address = Some(*ip_addr),
                _ => {}
            }
        }

        if let Some(address) = local.or(address) {
            Some(LandscapeSingleIpInfo {
                ifindex: msg.header.index,
                address,
                is_permanent,
                prefix_len: msg.header.prefix_len,
            })
        } else {
            None
        }
    }
}

pub async fn addresses_by_iface_name(link: String) -> Vec<LandscapeSingleIpInfo> {
    let mut result = vec![];

    let handle = match create_handle() {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("err info: {e:?}");
            return result;
        }
    };

    let mut links = handle.link().get().match_name(link.clone()).execute();
    let link_message = match links.try_next().await {
        Ok(Some(link)) => link,
        Ok(None) => {
            tracing::error!("link {link} not found");
            return result;
        }
        Err(e) => {
            tracing::error!("failed to query link {link}: {e:?}");
            return result;
        }
    };

    let mut addresses =
        handle.address().get().set_link_index_filter(link_message.header.index).execute();
    loop {
        match addresses.try_next().await {
            Ok(Some(msg)) => {
                if let Some(info) = LandscapeSingleIpInfo::new(msg) {
                    result.push(info);
                }
            }
            Ok(None) => break,
            Err(e) => {
                tracing::error!("failed to read addresses for link {link}: {e:?}");
                break;
            }
        }
    }

    result
}

pub async fn addresses_by_iface_id(iface_id: u32) -> Vec<LandscapeSingleIpInfo> {
    let mut result = vec![];

    let handle = match create_handle() {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("err info: {e:?}");
            return result;
        }
    };

    let mut addresses = handle.address().get().set_link_index_filter(iface_id).execute();
    while let Some(msg) = addresses.try_next().await.unwrap() {
        if let Some(info) = LandscapeSingleIpInfo::new(msg) {
            result.push(info);
        }
    }

    result
}

pub async fn set_iface_ip(link_name: &str, ip: IpAddr, prefix_length: u8) -> bool {
    let handle = match create_handle() {
        Ok(h) => h,
        Err(_) => return false,
    };

    let mut links = handle.link().get().match_name(link_name.to_string()).execute();
    let link = match links.try_next().await {
        Ok(Some(link)) => link,
        Ok(None) => {
            tracing::warn!("link {link_name} not found, skip setting {ip}/{prefix_length}");
            return false;
        }
        Err(e) => {
            tracing::warn!(
                "failed to query link {link_name}: {e:?}, skip setting {ip}/{prefix_length}"
            );
            return false;
        }
    };

    let mut addr_iter = handle.address().get().execute();

    let mut has_same_ip = false;
    'search_same_ip: loop {
        match addr_iter.try_next().await {
            Ok(Some(addr)) => {
                if addr.header.index == link.header.index && addr.header.prefix_len == prefix_length
                {
                    for nla in addr.attributes.iter() {
                        if let AddressAttribute::Address(bytes) = nla {
                            has_same_ip = *bytes == ip;
                            if has_same_ip {
                                break 'search_same_ip;
                            }
                        }
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                tracing::warn!(
                    "failed to read addresses for link {link_name}: {e:?}, skip setting {ip}/{prefix_length}"
                );
                return false;
            }
        }
    }

    if !has_same_ip {
        tracing::info!("without same ip, add it");
        if let Err(e) = handle.address().add(link.header.index, ip, prefix_length).execute().await
            && !is_netlink_file_exists(&e)
        {
            tracing::warn!("failed to add {ip}/{prefix_length} on {link_name}: {e:?}");
            return false;
        }
    }
    true
}

pub async fn get_ppp_address(
    iface_name: &str,
) -> Option<(u32, Option<Ipv4Addr>, Option<Ipv4Addr>)> {
    let handle = create_handle().ok()?;
    let mut links = handle.link().get().match_name(iface_name.to_string()).execute();

    if let Ok(Some(link)) = links.try_next().await {
        let mut out_addr: Option<Ipv4Addr> = None;
        let mut peer_addr: Option<Ipv4Addr> = None;
        let mut addresses =
            handle.address().get().set_link_index_filter(link.header.index).execute();
        while let Ok(Some(msg)) = addresses.try_next().await {
            if matches!(msg.header.family, AddressFamily::Inet) {
                for attr in msg.attributes.iter() {
                    match attr {
                        netlink_packet_route::address::AddressAttribute::Local(IpAddr::V4(
                            addr,
                        )) => {
                            out_addr = Some(*addr);
                        }
                        netlink_packet_route::address::AddressAttribute::Address(IpAddr::V4(
                            addr,
                        )) => {
                            peer_addr = Some(*addr);
                        }
                        _ => {}
                    }
                }
            }
        }

        Some((link.header.index, out_addr, peer_addr))
    } else {
        None
    }
}

pub async fn add_address_with_handle(
    link_name: &str,
    ip: IpAddr,
    prefix_length: u8,
    handle: Handle,
) {
    let mut links = handle.link().get().match_name(link_name.to_string()).execute();
    let link = match links.try_next().await {
        Ok(Some(link)) => link,
        Ok(None) => {
            tracing::warn!("link {link_name} not found, skip adding {ip}/{prefix_length}");
            return;
        }
        Err(e) => {
            tracing::warn!(
                "failed to query link {link_name}: {e:?}, skip adding {ip}/{prefix_length}"
            );
            return;
        }
    };

    let mut addr_iter = handle.address().get().execute();
    // 与要添加的 ip 是否相同
    let mut need_create_ip = true;
    loop {
        match addr_iter.try_next().await {
            Ok(Some(addr)) => {
                let perfix_len_equal = addr.header.prefix_len == prefix_length;
                let mut link_name_equal = false;
                let mut ip_equal = false;

                for attr in addr.attributes.iter() {
                    match attr {
                        AddressAttribute::Address(addr) => {
                            if *addr == ip {
                                ip_equal = true;
                            }
                        }
                        AddressAttribute::Label(label) if *label == link_name => {
                            link_name_equal = true;
                        }
                        _ => {}
                    }
                }

                if link_name_equal {
                    if ip_equal && perfix_len_equal {
                        need_create_ip = false;
                    } else {
                        tracing::info!("stop dhcp v4 server and del: {addr:?}");
                        if let Err(e) = handle.address().del(addr).execute().await {
                            tracing::warn!("failed to del address on {link_name}: {e:?}");
                            return;
                        }
                        need_create_ip = true;
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                tracing::warn!("failed to read addresses for link {link_name}: {e:?}");
                return;
            }
        }
    }

    if need_create_ip
        && let Err(e) = handle.address().add(link.header.index, ip, prefix_length).execute().await
        && !is_netlink_file_exists(&e)
    {
        tracing::warn!("failed to add {ip}/{prefix_length} on {link_name}: {e:?}");
    }
}

/// 某个网口地址（带前缀长度）是否覆盖给定源地址。
///
/// 这是「该口是否承载当前面板会话」的唯一判据：面板监听地址是内核地址，
/// 不是配置库里的字段，所以只能拿 `addresses_by_iface_name` 的前缀去套源地址。
/// 双栈监听下连接信息给的是 IPv4-mapped IPv6（`::ffff:10.0.0.50`），
/// 而网口地址是纯 IPv4。不归一化就会把「同网」判成跨族，
/// 判据恒为假——守卫会静默放行，把管理面切断。
pub fn canonical_ip(addr: IpAddr) -> IpAddr {
    match addr {
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => addr,
        },
        IpAddr::V4(_) => addr,
    }
}

pub fn prefix_contains(iface_addr: IpAddr, prefix_len: u8, peer: IpAddr) -> bool {
    match (canonical_ip(iface_addr), canonical_ip(peer)) {
        (IpAddr::V4(iface), IpAddr::V4(peer)) => {
            let len = prefix_len.min(32);
            let mask = if len == 0 { 0 } else { u32::MAX << (32 - len) };
            (u32::from(iface) & mask) == (u32::from(peer) & mask)
        }
        (IpAddr::V6(iface), IpAddr::V6(peer)) => {
            let len = prefix_len.min(128);
            let mask = if len == 0 { 0 } else { u128::MAX << (128 - len) };
            (u128::from(iface) & mask) == (u128::from(peer) & mask)
        }
        _ => false,
    }
}

pub fn get_existing_linklocal(iface_name: &str) -> Option<std::net::Ipv6Addr> {
    let output = std::process::Command::new("ip")
        .args(["-6", "addr", "show", "dev", iface_name, "scope", "link"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let prefix = "inet6 fe80:";
    let line = stdout.lines().find(|l| l.trim().contains(prefix))?;
    let field = line.split_whitespace().find(|s| s.starts_with("fe80:"))?;
    let addr_str = field.split('/').next()?;
    addr_str.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use netlink_packet_route::address::{AddressHeader, AddressHeaderFlags, AddressScope};

    fn message(
        prefix_len: u8,
        is_permanent: bool,
        attributes: Vec<AddressAttribute>,
    ) -> AddressMessage {
        let mut message = AddressMessage::default();
        message.header = AddressHeader {
            prefix_len,
            flags: if is_permanent {
                AddressHeaderFlags::Permanent
            } else {
                AddressHeaderFlags::empty()
            },
            scope: AddressScope::Universe,
            index: 7,
            ..Default::default()
        };
        message.attributes = attributes;
        message
    }

    #[test]
    fn prefers_local_attribute_over_address() {
        let local = "10.0.0.2".parse().unwrap();
        let peer = "10.0.0.1".parse().unwrap();
        let info = LandscapeSingleIpInfo::new(message(
            24,
            true,
            vec![AddressAttribute::Address(peer), AddressAttribute::Local(local)],
        ))
        .expect("address info");

        assert_eq!(info.address, local);
        assert_eq!(info.prefix_len, 24);
        assert!(info.is_permanent);
        assert_eq!(info.ifindex, 7);
    }

    #[test]
    fn falls_back_to_address_when_local_missing() {
        let addr = "192.168.1.10".parse().unwrap();
        let info =
            LandscapeSingleIpInfo::new(message(16, false, vec![AddressAttribute::Address(addr)]))
                .expect("address info");

        assert_eq!(info.address, addr);
        assert!(!info.is_permanent);
    }

    #[test]
    fn returns_none_without_address_attributes() {
        assert!(LandscapeSingleIpInfo::new(message(24, true, vec![])).is_none());
    }

    #[test]
    fn prefix_contains_matches_ipv4_inside_and_outside() {
        let iface: IpAddr = "10.0.0.2".parse().unwrap();
        assert!(prefix_contains(iface, 24, "10.0.0.77".parse().unwrap()));
        assert!(!prefix_contains(iface, 24, "10.0.1.77".parse().unwrap()));
        // /32 只匹配它自己
        assert!(prefix_contains(iface, 32, iface));
        assert!(!prefix_contains(iface, 32, "10.0.0.3".parse().unwrap()));
        // /0 覆盖全部，不能因为「前缀为 0」就永远不命中
        assert!(prefix_contains(iface, 0, "203.0.113.9".parse().unwrap()));
    }

    #[test]
    fn prefix_contains_accepts_ipv4_mapped_peer() {
        // 真机取证：双栈监听的 ConnectInfo 给出 ::ffff:10.0.0.50，
        // 曾因此让管理口守卫连续三次放行并把 220 切断。
        let iface: IpAddr = "10.0.0.220".parse().unwrap();
        let mapped: IpAddr = "::ffff:10.0.0.50".parse().unwrap();
        assert!(prefix_contains(iface, 24, mapped));
        assert!(!prefix_contains(iface, 24, "::ffff:10.0.1.50".parse().unwrap()));
        // 网口一侧也可能是 mapped（双栈网口），两边都要归一
        assert!(prefix_contains(mapped, 24, "10.0.0.221".parse().unwrap()));
        // 归一化只针对 IPv4-mapped，纯 IPv6 不能因此变成 IPv4
        assert!(!prefix_contains(iface, 0, "fd00::1".parse().unwrap()));
    }

    #[test]
    fn prefix_contains_matches_ipv6_and_rejects_cross_family() {
        let iface: IpAddr = "fd00:1::1".parse().unwrap();
        assert!(prefix_contains(iface, 64, "fd00:1::abcd".parse().unwrap()));
        assert!(!prefix_contains(iface, 64, "fd00:2::abcd".parse().unwrap()));
        assert!(prefix_contains(iface, 128, iface));
        // IPv4 与 IPv6 互不算「同网」，否则会把源地址误判成管理面
        assert!(!prefix_contains(iface, 0, "10.0.0.77".parse().unwrap()));
        assert!(!prefix_contains("10.0.0.2".parse().unwrap(), 0, iface));
    }
}
