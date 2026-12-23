//! NAT-PMP v0（RFC 6886）。
//!
//! 和 IGD 走同一套判定与记账：客户端请求 → `validate_mapping` 白名单 → 落一条
//! `owner = upnp` 的静态 NAT4 规则 → 进映射表、进审计。区别只在线路格式：
//! IGD 是 HTTP/SOAP（TCP），NAT-PMP 是 UDP 5351 上的定长二进制。
//!
//! 只实现 v0 且只读发往本机的请求：收到带 `RESPONSE_FLAG` 的包直接忽略，
//! 否则两台网关对着回包会互相打转。

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::OnceLock;
use std::time::Instant;

use landscape_common::service::controller::ConfigStoreController;

use crate::LandscapeApp;
use crate::upnp::api::manual_rules;
use crate::upnp::igd::{external_ipv4, try_add};
use crate::upnp::service::AddMappingError;
use crate::upnp::{
    MIN_EXTERNAL_PORT, MappingRequest, UpnpMapping, UpnpProtocol, UpnpReject, ipv4_in_cidr,
};

pub const PORT: u16 = 5351;
pub const VERSION: u8 = 0;

pub const OP_PUBLIC_ADDRESS: u8 = 0;
pub const OP_MAP_UDP: u8 = 1;
pub const OP_MAP_TCP: u8 = 2;
/// 应答包的 opcode 最高位置 1。
pub const RESPONSE_FLAG: u8 = 0x80;

pub const RESULT_SUCCESS: u16 = 0;
pub const RESULT_UNSUPPORTED_VERSION: u16 = 1;
pub const RESULT_REFUSED: u16 = 2;
pub const RESULT_NETWORK_FAILURE: u16 = 3;
pub const RESULT_OUT_OF_RESOURCES: u16 = 4;
pub const RESULT_UNSUPPORTED_OPCODE: u16 = 5;

/// 最短租约：再短就是客户端在刷规则，回收循环跟不上。
const MIN_LEASE_SECS: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NatPmpRequest {
    PublicAddress,
    Map {
        protocol: UpnpProtocol,
        internal_port: u16,
        suggested_external_port: u16,
        /// 0 表示删除这条映射（RFC 6886 §3.4），其余为秒。
        lifetime: u32,
    },
}

/// 解析失败要带着 opcode 回去：应答里的 opcode 必须和请求对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseFailure {
    pub opcode: u8,
    pub result: u16,
}

pub fn parse_request(data: &[u8]) -> Result<NatPmpRequest, ParseFailure> {
    let opcode = data.get(1).copied().unwrap_or(OP_PUBLIC_ADDRESS);
    if data.len() < 2 {
        return Err(ParseFailure { opcode, result: RESULT_UNSUPPORTED_OPCODE });
    }
    if data[0] != VERSION {
        return Err(ParseFailure { opcode, result: RESULT_UNSUPPORTED_VERSION });
    }

    match opcode {
        OP_PUBLIC_ADDRESS => Ok(NatPmpRequest::PublicAddress),
        OP_MAP_UDP | OP_MAP_TCP => {
            // 2 字节头 + 2 保留 + 内部端口 + 建议外部端口 + 4 字节租约
            if data.len() < 12 {
                return Err(ParseFailure { opcode, result: RESULT_UNSUPPORTED_OPCODE });
            }
            let protocol = if opcode == OP_MAP_TCP { UpnpProtocol::Tcp } else { UpnpProtocol::Udp };
            Ok(NatPmpRequest::Map {
                protocol,
                internal_port: u16::from_be_bytes([data[4], data[5]]),
                suggested_external_port: u16::from_be_bytes([data[6], data[7]]),
                lifetime: u32::from_be_bytes([data[8], data[9], data[10], data[11]]),
            })
        }
        _ => Err(ParseFailure { opcode, result: RESULT_UNSUPPORTED_OPCODE }),
    }
}

/// 网关 Epoch：从进程启动算起的秒数（RFC 6886 只要求单调）。
pub fn epoch_secs() -> u32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs() as u32
}

pub fn encode_error(opcode: u8, result: u16, epoch: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(8);
    out.push(VERSION);
    out.push(opcode | RESPONSE_FLAG);
    out.extend_from_slice(&result.to_be_bytes());
    out.extend_from_slice(&epoch.to_be_bytes());
    out
}

pub fn encode_public_address(result: u16, epoch: u32, external: Ipv4Addr) -> Vec<u8> {
    let mut out = encode_error(OP_PUBLIC_ADDRESS, result, epoch);
    out.extend_from_slice(&external.octets());
    out
}

pub fn encode_map(
    protocol: UpnpProtocol,
    result: u16,
    epoch: u32,
    internal_port: u16,
    external_port: u16,
    lifetime: u32,
) -> Vec<u8> {
    let opcode = match protocol {
        UpnpProtocol::Tcp => OP_MAP_TCP,
        UpnpProtocol::Udp => OP_MAP_UDP,
    };
    let mut out = encode_error(opcode, result, epoch);
    out.extend_from_slice(&internal_port.to_be_bytes());
    out.extend_from_slice(&external_port.to_be_bytes());
    out.extend_from_slice(&lifetime.to_be_bytes());
    out
}

/// 处理一个报文。返回 `None` 表示**不回应**（非 LAN 来源、功能没开、自己发的应答）。
pub async fn handle_datagram(state: &LandscapeApp, peer: IpAddr, data: &[u8]) -> Option<Vec<u8>> {
    // 5351 现在绑 IPv4，但一旦哪天改成双栈，来源就会是 `::ffff:a.b.c.d`；
    // 先归一化，免得整条 LAN 判定直接返回 None（表现是客户端一直超时）。
    let peer = crate::upnp::normalize_peer(peer);
    let IpAddr::V4(client) = peer else { return None };
    // 应答包不回：否则两个实现互相对答会无限循环。
    if data.len() >= 2 && data[1] & RESPONSE_FLAG != 0 {
        return None;
    }

    let config = state.upnp.config().await;
    if !(config.enabled && config.allow_natpmp) {
        // 开关没开就完全静默：回一个「拒绝」等于告诉全网这里有 NAT-PMP。
        return None;
    }

    let in_lan = state
        .route_service
        .get_ipv4_lan_cidrs()
        .await
        .iter()
        .any(|(network, prefix)| ipv4_in_cidr(client, *network, *prefix));
    if !in_lan {
        return None;
    }

    match parse_request(data) {
        Err(failure) => Some(encode_error(failure.opcode, failure.result, epoch_secs())),
        Ok(NatPmpRequest::PublicAddress) => {
            let external = external_ipv4(state).await.and_then(|raw| raw.parse::<Ipv4Addr>().ok());
            Some(match external {
                Some(ip) => encode_public_address(RESULT_SUCCESS, epoch_secs(), ip),
                // 没绑上行 / 没拿到地址：如实说网络失败，不编一个 0.0.0.0 当公网地址。
                None => encode_public_address(
                    RESULT_NETWORK_FAILURE,
                    epoch_secs(),
                    Ipv4Addr::UNSPECIFIED,
                ),
            })
        }
        Ok(NatPmpRequest::Map {
            protocol,
            internal_port,
            suggested_external_port,
            lifetime,
        }) => Some(
            handle_map(state, client, protocol, internal_port, suggested_external_port, lifetime)
                .await,
        ),
    }
}

async fn handle_map(
    state: &LandscapeApp,
    client: Ipv4Addr,
    protocol: UpnpProtocol,
    internal_port: u16,
    suggested_external_port: u16,
    lifetime: u32,
) -> Vec<u8> {
    let config = state.upnp.config().await;

    // 租约 0 = 删除。按「协议 + 内部端口 + 来源」找，不按外部端口找：
    // 客户端请求删除时只知道自己申请的内部端口（RFC 6886 §3.4）。
    if lifetime == 0 {
        let existing = state.upnp.mappings().await.into_iter().find(|m| {
            m.protocol == protocol && m.internal_port == internal_port && m.client_ip == client
        });
        let Some(mapping) = existing else {
            return encode_map(protocol, RESULT_SUCCESS, epoch_secs(), internal_port, 0, 0);
        };
        let service = state.managed.static_nat4_mapping_service.clone();
        let outcome = state
            .upnp
            .remove_mapping(mapping.rule_id, move |id| {
                let service = service.clone();
                async move { service.delete(id).await.map(|_| ()).map_err(|e| e.to_string()) }
            })
            .await;
        return match outcome {
            Ok(()) => encode_map(protocol, RESULT_SUCCESS, epoch_secs(), internal_port, 0, 0),
            Err(err) => {
                tracing::warn!("NAT-PMP 删除映射失败 client={client}: {err}");
                encode_map(protocol, RESULT_OUT_OF_RESOURCES, epoch_secs(), internal_port, 0, 0)
            }
        };
    }

    let lease = lifetime.clamp(MIN_LEASE_SECS, config.effective_max_lease());
    let used = state.upnp.mappings().await;
    let external_port = match choose_external_port(
        suggested_external_port,
        &used,
        &config.reserved_ports,
        protocol,
    ) {
        Some(port) => port,
        None => {
            return encode_map(
                protocol,
                RESULT_OUT_OF_RESOURCES,
                epoch_secs(),
                internal_port,
                suggested_external_port,
                0,
            );
        }
    };

    let lan_cidrs = state.route_service.get_ipv4_lan_cidrs().await;
    let manual = match manual_rules(state).await {
        Ok(rules) => rules,
        Err(err) => {
            tracing::warn!("NAT-PMP 读取手工规则失败：{err}");
            return encode_map(
                protocol,
                RESULT_OUT_OF_RESOURCES,
                epoch_secs(),
                internal_port,
                external_port,
                0,
            );
        }
    };

    let request = MappingRequest {
        client_ip: client,
        external_port,
        internal_port,
        protocol,
        description: "NAT-PMP".to_string(),
        // 内部统一用 0 表示永久，NAT-PMP 的永久由「请求值大于上限」逼近，这里直接给租约。
        lease_secs: lease,
    };

    match try_add(state, &request, &lan_cidrs, &manual).await {
        Ok(mapping) => encode_map(
            protocol,
            RESULT_SUCCESS,
            epoch_secs(),
            internal_port,
            mapping.external_port,
            mapping.lease_secs,
        ),
        Err(err) => {
            let result = match &err {
                AddMappingError::Rejected(UpnpReject::Disabled)
                | AddMappingError::Rejected(UpnpReject::ReservedPort)
                | AddMappingError::Rejected(UpnpReject::NotLanClient)
                | AddMappingError::Rejected(UpnpReject::InvalidArgs)
                | AddMappingError::Rejected(UpnpReject::LeaseTooLong) => RESULT_REFUSED,
                // 端口冲突：换一个空闲端口再试一次，这是 NAT-PMP 允许的「网关自行分配」。
                AddMappingError::Rejected(UpnpReject::Conflict) => {
                    let fallback = choose_external_port(
                        0,
                        &state.upnp.mappings().await,
                        &config.reserved_ports,
                        protocol,
                    );
                    if let Some(port) = fallback {
                        let retry = MappingRequest { external_port: port, ..request };
                        return match try_add(state, &retry, &lan_cidrs, &manual).await {
                            Ok(mapping) => encode_map(
                                protocol,
                                RESULT_SUCCESS,
                                epoch_secs(),
                                internal_port,
                                mapping.external_port,
                                mapping.lease_secs,
                            ),
                            Err(_) => encode_map(
                                protocol,
                                RESULT_OUT_OF_RESOURCES,
                                epoch_secs(),
                                internal_port,
                                0,
                                0,
                            ),
                        };
                    }
                    RESULT_OUT_OF_RESOURCES
                }
                AddMappingError::Internal(_) => RESULT_OUT_OF_RESOURCES,
            };
            encode_map(protocol, result, epoch_secs(), internal_port, 0, 0)
        }
    }
}

/// 选一个外部端口：建议端口可用就用它，否则在 [1024, 65535] 里挑第一个空闲的。
/// 保留端口无论如何都不给。
fn choose_external_port(
    suggested: u16,
    used: &[UpnpMapping],
    reserved: &BTreeSet<u16>,
    protocol: UpnpProtocol,
) -> Option<u16> {
    let taken = |port: u16| {
        reserved.contains(&port)
            || used.iter().any(|m| m.protocol == protocol && m.external_port == port)
    };
    // 优先贴近客户端给的建议值（它可能已经把这个端口告诉了别的程序），
    // 往后找不到再从头扫——顺序确定，不随机，出问题能复现。
    let start = suggested.max(MIN_EXTERNAL_PORT);
    if !taken(start) {
        return Some(start);
    }
    (start..=u16::MAX).chain(MIN_EXTERNAL_PORT..start).find(|port| !taken(*port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_address_request_is_two_bytes() {
        assert_eq!(parse_request(&[0, 0]), Ok(NatPmpRequest::PublicAddress));
    }

    #[test]
    fn map_request_fields_are_big_endian() {
        // 版本 0、opcode 2(TCP)、保留 0、内部 8080、建议外部 40000、租约 3600
        let bytes = [0u8, 2, 0, 0, 0x1F, 0x90, 0x9C, 0x40, 0, 0, 0x0E, 0x10];
        assert_eq!(
            parse_request(&bytes),
            Ok(NatPmpRequest::Map {
                protocol: UpnpProtocol::Tcp,
                internal_port: 8080,
                suggested_external_port: 40000,
                lifetime: 3600,
            })
        );
    }

    #[test]
    fn zero_lifetime_is_a_delete() {
        let bytes = [0u8, 1, 0, 0, 0x1F, 0x90, 0, 0, 0, 0, 0, 0];
        match parse_request(&bytes) {
            Ok(NatPmpRequest::Map { lifetime, protocol, .. }) => {
                assert_eq!(lifetime, 0);
                assert_eq!(protocol, UpnpProtocol::Udp);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn unsupported_version_and_opcode_report_rfc_codes() {
        assert_eq!(
            parse_request(&[1, 0]),
            Err(ParseFailure { opcode: 0, result: RESULT_UNSUPPORTED_VERSION })
        );
        assert_eq!(
            parse_request(&[0, 9]),
            Err(ParseFailure { opcode: 9, result: RESULT_UNSUPPORTED_OPCODE })
        );
        // 短包不能当成 lifetime=0 的合法删除请求。
        assert_eq!(
            parse_request(&[0, 1, 0, 0]),
            Err(ParseFailure { opcode: 1, result: RESULT_UNSUPPORTED_OPCODE })
        );
        assert_eq!(
            parse_request(&[]),
            Err(ParseFailure { opcode: 0, result: RESULT_UNSUPPORTED_OPCODE })
        );
    }

    #[test]
    fn responses_have_the_flag_bit_and_exact_lengths() {
        let error = encode_error(OP_MAP_TCP, RESULT_REFUSED, 7);
        assert_eq!(error.len(), 8);
        assert_eq!(error[1], OP_MAP_TCP | RESPONSE_FLAG);

        let public = encode_public_address(RESULT_SUCCESS, 7, Ipv4Addr::new(203, 0, 113, 9));
        assert_eq!(public.len(), 12);
        assert_eq!(&public[8..12], &[203, 0, 113, 9]);

        let map = encode_map(UpnpProtocol::Udp, RESULT_SUCCESS, 7, 8080, 40000, 3600);
        assert_eq!(map.len(), 16);
        assert_eq!(map[1], OP_MAP_UDP | RESPONSE_FLAG);
        assert_eq!(&map[8..10], &8080u16.to_be_bytes());
        assert_eq!(&map[10..12], &40000u16.to_be_bytes());
        assert_eq!(&map[12..16], &3600u32.to_be_bytes());
    }

    #[test]
    fn reserved_ports_are_never_handed_out() {
        let reserved: BTreeSet<u16> = [1024u16, 1025].into_iter().collect();
        assert_eq!(choose_external_port(1024, &[], &reserved, UpnpProtocol::Tcp), Some(1026));
        assert_eq!(choose_external_port(5000, &[], &reserved, UpnpProtocol::Tcp), Some(5000));
    }

    #[test]
    fn used_ports_are_skipped_per_protocol() {
        let used = vec![UpnpMapping {
            rule_id: uuid::Uuid::new_v4(),
            client_ip: Ipv4Addr::new(192, 168, 5, 20),
            external_port: 5000,
            internal_port: 8080,
            protocol: UpnpProtocol::Tcp,
            description: String::new(),
            lease_secs: 60,
            created_at: 0.0,
            expires_at: Some(60.0),
        }];
        let reserved = BTreeSet::new();
        assert_eq!(choose_external_port(5000, &used, &reserved, UpnpProtocol::Tcp), Some(5001));
        // UDP 是独立的端口空间。
        assert_eq!(choose_external_port(5000, &used, &reserved, UpnpProtocol::Udp), Some(5000));
        // 低于 1024 的建议值直接忽略。
        assert_eq!(choose_external_port(80, &used, &reserved, UpnpProtocol::Tcp), Some(1024));
    }
}
