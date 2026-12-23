//! 只读 SNMP agent（v2c + v3 USM），监听 UDP。
//!
//! 报文处理路径全部是纯函数（`handle_message`），网络循环只负责收包、
//! 取快照、回包——这样协议行为可以在单测里直接喂字节验证，不依赖 socket。
//!
//! 只读的落地方式：
//! - `SetRequest` 一律拒绝：v1 回 `readOnly(4)`，v2c/v3 回 `noAccess(6)`；
//! - `InformRequest` / `Trap` 不实现（那是通知接收端，不是 agent 的职责）；
//! - 其余未知 PDU 直接丢弃，不回错误。
//!
//! 安全落地方式：
//! - 来源白名单（`allowed_sources`）先于任何解析，不在名单内的源直接丢包；
//! - v2c 的 community 用常数时间比较；
//! - v3 的 engineID / boots / time 检查按 RFC 3414：引擎未知回
//!   `usmStatsUnknownEngineIDs`，时间窗（150 s）外回 `usmStatsNotInTimeWindows`，
//!   认证摘要不符则静默丢弃（回错误等于给攻击者一个计数器）。

pub mod ber;
pub mod mib;
pub mod usm;

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use landscape_common::observability::{
    SnmpAuthProtocol, SnmpConfig, SnmpPrivProtocol, current as current_config,
};
use once_cell::sync::Lazy;
use serde::Serialize;
use tokio::net::UdpSocket;

use mib::{MibTable, Value};

/// USM 时间窗（RFC 3414 §3.1：150 秒）。
const TIME_WINDOW_SECS: i64 = 150;
/// 单次 GETBULK 的最大重复数，防止被当成放大器。
const MAX_REPETITIONS: usize = 64;
/// 应答包目标上限；超过就少放几个 varbind。
const MAX_RESPONSE_BYTES: usize = 1472;
/// 表快照刷新间隔。
const SNAPSHOT_TTL: Duration = Duration::from_secs(5);

const OID_USM_UNKNOWN_ENGINE_IDS: [u32; 11] = [1, 3, 6, 1, 6, 3, 15, 1, 1, 4, 0];
const OID_USM_NOT_IN_TIME_WINDOWS: [u32; 11] = [1, 3, 6, 1, 6, 3, 15, 1, 1, 2, 0];
const OID_USM_UNSUPPORTED_SEC_LEVELS: [u32; 11] = [1, 3, 6, 1, 6, 3, 15, 1, 1, 1, 0];
/// 目标测试取的标量：`sysDescr.0`，只要 agent 活着就一定有值。
const SYS_DESCR_OID: [u32; 9] = [1, 3, 6, 1, 2, 1, 1, 1, 0];
/// 目标测试等回包的上限。
const PROBE_WAIT: Duration = Duration::from_secs(1);

// ---------------------------------------------------------------- 运行状态

#[derive(Debug, Default, Clone, Serialize, utoipa::ToSchema)]
pub struct SnmpRuntimeStatus {
    pub enabled: bool,
    pub listening: bool,
    pub port: u16,
    pub mib_entries: usize,
    pub engine_boots: u32,
    pub engine_time_secs: u64,
    pub requests_total: u64,
    pub v2c_requests: u64,
    pub v3_requests: u64,
    pub rejected_sets: u64,
    pub rejected_auth: u64,
    pub reports_sent: u64,
    pub last_error: Option<String>,
    pub last_request_at: Option<u64>,
}

#[derive(Default)]
struct StatusCells {
    listening: AtomicBool,
    port: AtomicU64,
    mib_entries: AtomicU64,
    requests_total: AtomicU64,
    v2c_requests: AtomicU64,
    v3_requests: AtomicU64,
    rejected_sets: AtomicU64,
    rejected_auth: AtomicU64,
    reports_sent: AtomicU64,
    last_request_at: AtomicU64,
}

static STATUS: Lazy<StatusCells> = Lazy::new(StatusCells::default);
static LAST_ERROR: Lazy<std::sync::Mutex<Option<String>>> =
    Lazy::new(|| std::sync::Mutex::new(None));
static ENGINE_START: Lazy<Instant> = Lazy::new(Instant::now);
/// 私有盐计数器：每加密一次自增，绝不复用同一个盐。
static SALT: AtomicU64 = AtomicU64::new(0x5a5a_0000_0000_0001);

pub fn runtime_status(config: &SnmpConfig) -> SnmpRuntimeStatus {
    SnmpRuntimeStatus {
        enabled: config.enabled,
        listening: STATUS.listening.load(Ordering::Relaxed),
        port: STATUS.port.load(Ordering::Relaxed) as u16,
        mib_entries: STATUS.mib_entries.load(Ordering::Relaxed) as usize,
        engine_boots: config.v3_engine_boots,
        engine_time_secs: engine_time(),
        requests_total: STATUS.requests_total.load(Ordering::Relaxed),
        v2c_requests: STATUS.v2c_requests.load(Ordering::Relaxed),
        v3_requests: STATUS.v3_requests.load(Ordering::Relaxed),
        rejected_sets: STATUS.rejected_sets.load(Ordering::Relaxed),
        rejected_auth: STATUS.rejected_auth.load(Ordering::Relaxed),
        reports_sent: STATUS.reports_sent.load(Ordering::Relaxed),
        last_error: LAST_ERROR.lock().ok().and_then(|guard| guard.clone()),
        last_request_at: match STATUS.last_request_at.load(Ordering::Relaxed) {
            0 => None,
            value => Some(value),
        },
    }
}

fn engine_time() -> u64 {
    ENGINE_START.elapsed().as_secs()
}

fn set_error(message: Option<String>) {
    if let Ok(mut guard) = LAST_ERROR.lock() {
        *guard = message;
    }
}

/// 生成 16 进制 engineID：`80000000 05` + 5 字节随机。
pub fn generate_engine_id() -> String {
    let mut bytes = vec![0x80u8, 0x00, 0x00, 0x00, 0x05];
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15);
    let mix = std::process::id() as u64 ^ nanos.rotate_left(17);
    for index in 0..5 {
        bytes.push(((mix >> (index * 8)) & 0xff) as u8);
    }
    hex(&bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    for index in (0..bytes.len()).step_by(2) {
        let high = (bytes[index] as char).to_digit(16)?;
        let low = (bytes[index + 1] as char).to_digit(16)?;
        out.push((high * 16 + low) as u8);
    }
    Some(out)
}

// ---------------------------------------------------------------- 报文模型

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarBind {
    pub oid: Vec<u32>,
    pub value: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct Pdu {
    pub tag: u8,
    /// 请求 ID；GETBULK 时这个位置是非重复者个数。
    pub request_id: i64,
    pub error_status: i64,
    pub error_index: i64,
    pub varbinds: Vec<VarBind>,
}

#[derive(Debug, Clone)]
pub struct V3Security {
    pub engine_id: Vec<u8>,
    pub engine_boots: i64,
    pub engine_time: i64,
    pub user: Vec<u8>,
    pub auth_params: Vec<u8>,
    /// `auth_params` 在原始报文里的起始偏移；认证校验要就地清零原始字节。
    pub auth_offset: usize,
    pub priv_params: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum Body {
    /// v1 / v2c 的 community。
    Community(Vec<u8>),
    V3 {
        msg_id: i64,
        max_size: i64,
        flags: u8,
        security: V3Security,
        /// 明文 scoped PDU（未加密时）或密文。
        scoped: Vec<u8>,
        encrypted: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Message {
    pub version: i64,
    pub body: Body,
    pub pdu: Option<Pdu>,
}

/// 解析一条 UDP 报文；任何结构问题都返回 `None`（静默丢弃）。
pub fn parse_message(raw: &[u8]) -> Option<Message> {
    let mut cursor = 0usize;
    let outer = ber::Tlv::parse(raw, &mut cursor)?;
    if cursor != raw.len() || outer.tag != ber::tag::SEQUENCE {
        return None;
    }
    let parts = outer.children()?;
    if parts.len() < 3 {
        return None;
    }
    let version = ber::decode_int(parts[0].value);
    match version {
        0 | 1 => {
            let community = parts[1].value.to_vec();
            let pdu = parse_pdu(&parts[2])?;
            Some(Message {
                version,
                body: Body::Community(community),
                pdu: Some(pdu),
            })
        }
        3 => {
            let header = parts[1].children()?;
            if header.len() != 4 {
                return None;
            }
            let msg_id = ber::decode_int(header[0].value);
            let max_size = ber::decode_int(header[1].value);
            let flags = header[2].value.first().copied().unwrap_or(0);
            let security_wrapper = parts[2].children()?;
            if security_wrapper.len() != 1 {
                return None;
            }
            let security = security_wrapper[0].children()?;
            if security.len() != 6 {
                return None;
            }
            let usm = V3Security {
                engine_id: security[0].value.to_vec(),
                engine_boots: ber::decode_int(security[1].value),
                engine_time: ber::decode_int(security[2].value),
                user: security[3].value.to_vec(),
                auth_params: security[4].value.to_vec(),
                auth_offset: security[4].value.as_ptr() as usize - raw.as_ptr() as usize,
                priv_params: security[5].value.to_vec(),
            };
            let encrypted = flags & 0x02 != 0;
            // `scopedPduData` 是 CHOICE：加密时是 OCTET STRING，明文时是 ScopedPDU SEQUENCE 本身。
            // 明文分支要把整个 TLV（含 tag/长度）留下，下游 `rewrap_scoped` 还要按 SEQUENCE 再拆。
            let scoped = if encrypted {
                parts[3].value.to_vec()
            } else {
                ber::encode_tlv(parts[3].tag, parts[3].value)
            };
            let pdu = if encrypted { None } else { parse_scoped_pdu(&scoped) };
            Some(Message {
                version,
                body: Body::V3 {
                    msg_id,
                    max_size: if max_size <= 0 { 1472 } else { max_size },
                    flags,
                    security: usm,
                    scoped,
                    encrypted,
                },
                pdu,
            })
        }
        _ => None,
    }
}

fn parse_scoped_pdu(scoped: &[u8]) -> Option<Pdu> {
    let mut cursor = 0usize;
    let outer = ber::Tlv::parse(scoped, &mut cursor)?;
    let parts = outer.children()?;
    if parts.len() != 3 {
        return None;
    }
    parse_pdu(&parts[2])
}

fn parse_pdu(tlv: &ber::Tlv<'_>) -> Option<Pdu> {
    let parts = tlv.children()?;
    if parts.len() != 4 {
        return None;
    }
    let request_id = ber::decode_int(parts[0].value);
    let error_status = ber::decode_int(parts[1].value);
    let error_index = ber::decode_int(parts[2].value);
    let bindings = parts[3].children()?;
    let mut varbinds = Vec::with_capacity(bindings.len());
    for binding in bindings {
        let pair = binding.children()?;
        if pair.len() != 2 {
            return None;
        }
        let oid = ber::decode_oid(pair[0].value)?;
        let value = decode_value(&pair[1]);
        varbinds.push(VarBind { oid, value });
    }
    Some(Pdu {
        tag: tlv.tag,
        request_id,
        error_status,
        error_index,
        varbinds,
    })
}

fn decode_value(tlv: &ber::Tlv<'_>) -> Option<Value> {
    match tlv.tag {
        ber::tag::INTEGER => Some(Value::Integer(ber::decode_int(tlv.value))),
        ber::tag::OCTET_STRING => Some(Value::OctetString(tlv.value.to_vec())),
        ber::tag::OID => Some(Value::Oid(ber::decode_oid(tlv.value)?)),
        ber::tag::IPADDRESS => {
            if tlv.value.len() != 4 {
                return None;
            }
            Some(Value::IpAddress([tlv.value[0], tlv.value[1], tlv.value[2], tlv.value[3]]))
        }
        ber::tag::COUNTER32 => Some(Value::Counter32(ber::decode_u64(tlv.value) as u32)),
        ber::tag::GAUGE32 => Some(Value::Gauge32(ber::decode_u64(tlv.value) as u32)),
        ber::tag::TIMETICKS => Some(Value::TimeTicks(ber::decode_u64(tlv.value) as u32)),
        ber::tag::COUNTER64 => Some(Value::Counter64(ber::decode_u64(tlv.value))),
        ber::tag::NULL => None,
        // noSuchObject / noSuchInstance / endOfMibView
        0x80..=0x82 => None,
        _ => None,
    }
}

fn encode_varbind(oid: &[u32], value: &Option<Value>) -> Vec<u8> {
    let encoded = match value {
        Some(value) => value.encode(),
        None => vec![ber::tag::NULL, 0x00],
    };
    ber::encode_sequence(&[ber::encode_oid(oid), encoded])
}

/// 例外值：v2 的 three exceptions（noSuchObject 0x80 / noSuchInstance 0x81 /
/// endOfMibView 0x82）。
fn encode_exception(oid: &[u32], tag: u8) -> Vec<u8> {
    ber::encode_sequence(&[ber::encode_oid(oid), ber::encode_tlv(tag, &[])])
}

fn encode_pdu(pdu: &Pdu, binds: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for bind in binds {
        body.extend_from_slice(bind);
    }
    ber::encode_tlv(
        pdu.tag,
        &[
            ber::encode_int(pdu.request_id),
            ber::encode_int(pdu.error_status),
            ber::encode_int(pdu.error_index),
            ber::encode_tlv(ber::tag::SEQUENCE, &body),
        ]
        .concat(),
    )
}

fn encode_community_message(version: i64, community: &[u8], pdu: &[u8]) -> Vec<u8> {
    ber::encode_sequence(&[
        ber::encode_int(version),
        ber::encode_octet_string(community),
        pdu.to_vec(),
    ])
}

struct V3Out<'a> {
    msg_id: i64,
    max_size: i64,
    flags: u8,
    engine_id: &'a [u8],
    engine_boots: i64,
    engine_time: i64,
    user: &'a [u8],
    auth_params: &'a [u8],
    priv_params: &'a [u8],
    scoped: &'a [u8],
    /// `scopedPduData` 是 BER 的 CHOICE：加密时是 `encryptedPDU OCTET STRING`，
    /// 不加密时必须是**明文 ScopedPDU SEQUENCE 本身**，不能再包一层 OCTET STRING。
    encrypted: bool,
}

fn encode_v3_message(out: &V3Out<'_>) -> Vec<u8> {
    let header = ber::encode_sequence(&[
        ber::encode_int(out.msg_id),
        ber::encode_int(out.max_size),
        ber::encode_octet_string(&[out.flags]),
        ber::encode_int(3),
    ]);
    let usm = ber::encode_sequence(&[
        ber::encode_octet_string(out.engine_id),
        ber::encode_int(out.engine_boots),
        ber::encode_int(out.engine_time),
        ber::encode_octet_string(out.user),
        ber::encode_octet_string(out.auth_params),
        ber::encode_octet_string(out.priv_params),
    ]);
    let scoped =
        if out.encrypted { ber::encode_octet_string(out.scoped) } else { out.scoped.to_vec() };
    ber::encode_sequence(&[ber::encode_int(3), header, ber::encode_octet_string(&usm), scoped])
}

// ---------------------------------------------------------------- 应答构造

struct Answer {
    bytes: Vec<u8>,
}

/// 处理一条已经通过来源白名单的报文，返回要回送的字节。
/// `None` 表示「静默丢弃」。
pub fn handle_message(
    raw: &[u8],
    peer: IpAddr,
    config: &SnmpConfig,
    table: &MibTable,
) -> Option<Vec<u8>> {
    // 先确认来源：不在白名单内直接丢，连解析都不做。
    if !config.source_allowed(peer) {
        STATUS.rejected_auth.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    let message = parse_message(raw)?;
    STATUS.requests_total.fetch_add(1, Ordering::Relaxed);
    STATUS.last_request_at.store(landscape_common::observability::now_secs(), Ordering::Relaxed);
    match (&message.body, message.version) {
        (Body::Community(_), 0 | 1) => {
            handle_community(&message, raw, config, table).map(|a| a.bytes)
        }
        (Body::V3 { .. }, 3) => handle_v3(&message, raw, config, table).map(|a| a.bytes),
        _ => None,
    }
}

fn handle_community(
    message: &Message,
    _raw: &[u8],
    config: &SnmpConfig,
    table: &MibTable,
) -> Option<Answer> {
    let Body::Community(community) = &message.body else {
        return None;
    };
    STATUS.v2c_requests.fetch_add(1, Ordering::Relaxed);
    if !config.v2c_enabled {
        return None;
    }
    if !constant_time_eq(community, config.community.as_bytes()) {
        STATUS.rejected_auth.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    let pdu = message.pdu.as_ref()?;
    let v1 = message.version == 0;
    let mut response = pdu.clone();
    let binds = match pdu.tag {
        ber::tag::GET_REQUEST => resolve_get(pdu, table, v1, &mut response),
        ber::tag::GET_NEXT_REQUEST => resolve_next(pdu, table, v1, &mut response),
        ber::tag::GET_BULK_REQUEST if !v1 => resolve_bulk(pdu, table, &mut response),
        ber::tag::SET_REQUEST => {
            STATUS.rejected_sets.fetch_add(1, Ordering::Relaxed);
            response.error_status = if v1 { 4 } else { 6 };
            response.error_index = 0;
            pdu.varbinds.iter().map(|bind| encode_varbind(&bind.oid, &bind.value)).collect()
        }
        // Inform / Trap / Response 等不是 agent 需要应答的 PDU。
        _ => return None,
    };
    response.tag = ber::tag::GET_RESPONSE;
    let encoded = encode_pdu(&response, &binds);
    Some(Answer {
        bytes: encode_community_message(message.version, community, &encoded),
    })
}

fn resolve_get(pdu: &Pdu, table: &MibTable, v1: bool, response: &mut Pdu) -> Vec<Vec<u8>> {
    let mut binds = Vec::with_capacity(pdu.varbinds.len());
    for (index, bind) in pdu.varbinds.iter().enumerate() {
        match table.get(&bind.oid) {
            Some(value) => binds.push(encode_varbind(&bind.oid, &Some(value.clone()))),
            None => {
                if response.error_status == 0 {
                    response.error_status = if v1 { 2 } else { 0 };
                    response.error_index = if v1 { index as i64 + 1 } else { 0 };
                }
                binds.push(if v1 {
                    encode_varbind(&bind.oid, &None)
                } else {
                    encode_exception(&bind.oid, 0x80)
                });
            }
        }
    }
    binds
}

fn resolve_next(pdu: &Pdu, table: &MibTable, v1: bool, response: &mut Pdu) -> Vec<Vec<u8>> {
    let mut binds = Vec::with_capacity(pdu.varbinds.len());
    for (index, bind) in pdu.varbinds.iter().enumerate() {
        match table.next(&bind.oid) {
            Some((oid, value)) => binds.push(encode_varbind(oid, &Some(value.clone()))),
            None => {
                if v1 {
                    if response.error_status == 0 {
                        response.error_status = 2;
                        response.error_index = index as i64 + 1;
                    }
                    binds.push(encode_varbind(&bind.oid, &None));
                } else {
                    binds.push(encode_exception(&bind.oid, 0x82));
                }
            }
        }
    }
    binds
}

fn resolve_bulk(pdu: &Pdu, table: &MibTable, response: &mut Pdu) -> Vec<Vec<u8>> {
    // GETBULK 的字段是 [request-id, non-repeaters, max-repetitions]，
    // 解析时被存进 request_id / error_status / error_index。
    let non_repeaters = pdu.error_status.max(0) as usize;
    let max_repetitions = (pdu.error_index.max(0) as usize).min(MAX_REPETITIONS);
    let mut binds: Vec<Vec<u8>> = Vec::new();
    let mut budget = MAX_RESPONSE_BYTES;
    let total = pdu.varbinds.len();
    let non_repeaters = non_repeaters.min(total);
    for bind in pdu.varbinds.iter().take(non_repeaters) {
        let encoded = match table.next(&bind.oid) {
            Some((oid, value)) => encode_varbind(oid, &Some(value.clone())),
            None => encode_exception(&bind.oid, 0x82),
        };
        budget = budget.saturating_sub(encoded.len());
        if budget == 0 {
            break;
        }
        binds.push(encoded);
    }
    let mut cursors: Vec<Vec<u32>> =
        pdu.varbinds.iter().skip(non_repeaters).map(|bind| bind.oid.clone()).collect();
    let mut done = vec![false; cursors.len()];
    for _ in 0..max_repetitions {
        let mut produced = false;
        for index in 0..cursors.len() {
            if done[index] {
                continue;
            }
            match table.next(&cursors[index]) {
                Some((oid, value)) => {
                    let encoded = encode_varbind(oid, &Some(value.clone()));
                    budget = budget.saturating_sub(encoded.len());
                    if budget == 0 {
                        done[index] = true;
                        continue;
                    }
                    binds.push(encoded);
                    cursors[index] = oid.clone();
                    produced = true;
                }
                None => {
                    let encoded = encode_exception(&cursors[index], 0x82);
                    if budget >= encoded.len() {
                        budget -= encoded.len();
                        binds.push(encoded);
                        produced = true;
                    }
                    done[index] = true;
                }
            }
        }
        if !produced || done.iter().all(|flag| *flag) {
            break;
        }
    }
    if binds.is_empty() && response.varbinds.is_empty() {
        // 空白请求：回一个 endOfMibView，避免对端把空应答当超时。
        binds.push(encode_exception(&[], 0x82));
    }
    binds
}

fn handle_v3(
    message: &Message,
    raw: &[u8],
    config: &SnmpConfig,
    table: &MibTable,
) -> Option<Answer> {
    let Body::V3 {
        msg_id,
        max_size,
        flags,
        security,
        scoped,
        encrypted,
    } = &message.body
    else {
        return None;
    };
    STATUS.v3_requests.fetch_add(1, Ordering::Relaxed);
    if !config.v3_enabled {
        return None;
    }
    let engine_id = unhex(&config.v3_engine_id).unwrap_or_default();
    if engine_id.is_empty() {
        set_error(Some("v3 已开启但 engine_id 缺失".into()));
        return None;
    }
    let want_auth = flags & 0x01 != 0;
    let want_priv = flags & 0x02 != 0;
    // 引擎发现：engineID 为空或不是我们的，回 REPORT(usmStatsUnknownEngineIDs)。
    if security.engine_id.is_empty() || security.engine_id != engine_id {
        return Some(build_report(
            *msg_id,
            *max_size,
            &engine_id,
            config,
            &security.user,
            OID_USM_UNKNOWN_ENGINE_IDS,
            1,
            false,
        ));
    }
    // 用户名、认证/加密级别必须是配置里那一套。
    if security.user != config.v3_username.as_bytes() {
        STATUS.rejected_auth.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    // 安全级别只许升、不许降：配了认证/加密的用户必须按配置的级别来，
    // 否则任何能连上 161 的源都能用 noAuthNoPriv 白拿数据（net-snmp createUser 也是这个口径）。
    let need_auth = config.v3_auth_protocol != SnmpAuthProtocol::None;
    let need_priv = config.v3_priv_protocol != SnmpPrivProtocol::None;
    if (need_auth && !want_auth) || (need_priv && !want_priv) {
        STATUS.rejected_auth.fetch_add(1, Ordering::Relaxed);
        return Some(build_report(
            *msg_id,
            *max_size,
            &engine_id,
            config,
            &security.user,
            OID_USM_UNSUPPORTED_SEC_LEVELS,
            1,
            false,
        ));
    }
    if want_priv && config.v3_priv_protocol == SnmpPrivProtocol::None {
        return Some(build_report(
            *msg_id,
            *max_size,
            &engine_id,
            config,
            &security.user,
            OID_USM_UNSUPPORTED_SEC_LEVELS,
            1,
            false,
        ));
    }
    if want_auth && config.v3_auth_protocol == SnmpAuthProtocol::None {
        return Some(build_report(
            *msg_id,
            *max_size,
            &engine_id,
            config,
            &security.user,
            OID_USM_UNSUPPORTED_SEC_LEVELS,
            1,
            false,
        ));
    }
    let auth_key = if config.v3_auth_protocol != SnmpAuthProtocol::None {
        usm::localize_key(config.v3_auth_protocol, &config.v3_auth_secret, &engine_id)?
    } else {
        Vec::new()
    };
    // 隐私密钥必须用「加密口令」独立本地化（RFC 3414 §8.1.1），不能复用认证密钥；
    // 本地化用的摘要算法仍是认证协议那一套——USM 只有一种哈希在场上。
    let priv_key = if config.v3_priv_protocol != SnmpPrivProtocol::None {
        usm::localize_key(config.v3_auth_protocol, &config.v3_priv_secret, &engine_id)?
    } else {
        Vec::new()
    };
    // 认证校验：把原始报文里的 auth 参数就地清零后重算摘要。
    // 不改用「重编码」——对端可能用了非最短整数编码，重编码会改变字节，
    // 摘要必然对不上。
    if want_auth {
        let mac_len = config.v3_auth_protocol.mac_len();
        if security.auth_params.len() != mac_len {
            STATUS.rejected_auth.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let offset = security.auth_offset;
        if offset + mac_len > raw.len() {
            STATUS.rejected_auth.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let mut zeroed = raw.to_vec();
        for byte in &mut zeroed[offset..offset + mac_len] {
            *byte = 0;
        }
        let expected = usm::auth_mac(config.v3_auth_protocol, &auth_key, &zeroed)?;
        if !constant_time_eq(&expected, &security.auth_params) {
            STATUS.rejected_auth.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        // 时间窗：boots 必须一致，时间差不超过 150 秒。
        let local_boots = config.v3_engine_boots as i64;
        let local_time = engine_time() as i64;
        if security.engine_boots != local_boots
            || (security.engine_time - local_time).abs() > TIME_WINDOW_SECS
        {
            return Some(build_report(
                *msg_id,
                *max_size,
                &engine_id,
                config,
                &security.user,
                OID_USM_NOT_IN_TIME_WINDOWS,
                1,
                want_auth,
            ));
        }
    }
    // 解密（若需要）并拿回明文 scoped PDU。
    let scoped_plain = if *encrypted {
        decrypt_scoped(config, &priv_key, security, scoped, &engine_id)?
    } else {
        scoped.clone()
    };
    let pdu = parse_scoped_pdu(&scoped_plain)?;
    let mut response = pdu.clone();
    let binds = match pdu.tag {
        ber::tag::GET_REQUEST => resolve_get(&pdu, table, false, &mut response),
        ber::tag::GET_NEXT_REQUEST => resolve_next(&pdu, table, false, &mut response),
        ber::tag::GET_BULK_REQUEST => resolve_bulk(&pdu, table, &mut response),
        ber::tag::SET_REQUEST => {
            STATUS.rejected_sets.fetch_add(1, Ordering::Relaxed);
            response.error_status = 6;
            response.error_index = 0;
            pdu.varbinds.iter().map(|bind| encode_varbind(&bind.oid, &bind.value)).collect()
        }
        _ => return None,
    };
    response.tag = ber::tag::GET_RESPONSE;
    let encoded_pdu = encode_pdu(&response, &binds);
    // 回包的 scopedPDU：contextEngineID / contextName 沿用请求里的。
    let scoped_response = rewrap_scoped(&scoped_plain, &encoded_pdu);
    build_v3_response(
        *msg_id,
        *max_size,
        *flags,
        &config.v3_username,
        &engine_id,
        config,
        &auth_key,
        &priv_key,
        &scoped_response,
        raw,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_v3_response(
    msg_id: i64,
    max_size: i64,
    flags: u8,
    user: &str,
    engine_id: &[u8],
    config: &SnmpConfig,
    // 认证密钥与隐私密钥是两把（分别由 auth secret / priv secret 本地化），
    // 摘要必须用认证密钥、加密必须用隐私密钥，串用会让对端判「认证失败」。
    auth_key: &[u8],
    priv_key: &[u8],
    scoped: &[u8],
    _raw: &[u8],
) -> Option<Answer> {
    let boots = config.v3_engine_boots as i64;
    let time = engine_time() as i64;
    let want_auth = flags & 0x01 != 0;
    let want_priv = flags & 0x02 != 0 && config.v3_priv_protocol != SnmpPrivProtocol::None;
    let (priv_params, payload) = if want_priv {
        let salt = SALT.fetch_add(1, Ordering::Relaxed);
        let ctx = usm::PrivContext {
            engine_boots: boots as u32,
            engine_time: time as u32,
            salt,
        };
        let (params, cipher) = usm::encrypt(config.v3_priv_protocol, priv_key, ctx, scoped)?;
        (params, cipher)
    } else {
        (Vec::new(), scoped.to_vec())
    };
    // 回包（Response）不带 reportable 位：那是「请用 report 回错」的请求方位。
    let out_flags = (if want_auth { 0x01 } else { 0 }) | (if want_priv { 0x02 } else { 0 });
    let mac_len = if want_auth { config.v3_auth_protocol.mac_len() } else { 0 };
    let zeros = vec![0u8; mac_len];
    let mut bytes = encode_v3_message(&V3Out {
        msg_id,
        max_size,
        flags: out_flags,
        engine_id,
        engine_boots: boots,
        engine_time: time,
        user: user.as_bytes(),
        auth_params: &zeros,
        priv_params: &priv_params,
        scoped: &payload,
        encrypted: want_priv,
    });
    if want_auth && mac_len > 0 {
        let mac = usm::auth_mac(config.v3_auth_protocol, auth_key, &bytes)?;
        // 把摘要替换回 0 长占位处：重新编码比就地改字节更不容易错位。
        bytes = encode_v3_message(&V3Out {
            msg_id,
            max_size,
            flags: out_flags,
            engine_id,
            engine_boots: boots,
            engine_time: time,
            user: user.as_bytes(),
            auth_params: &mac,
            priv_params: &priv_params,
            scoped: &payload,
            encrypted: want_priv,
        });
    }
    Some(Answer { bytes })
}

fn decrypt_scoped(
    config: &SnmpConfig,
    auth_key: &[u8],
    security: &V3Security,
    cipher: &[u8],
    _engine_id: &[u8],
) -> Option<Vec<u8>> {
    if config.v3_priv_protocol == SnmpPrivProtocol::None {
        return None;
    }
    usm::decrypt(
        config.v3_priv_protocol,
        auth_key,
        usm::PrivContext {
            engine_boots: security.engine_boots as u32,
            engine_time: security.engine_time as u32,
            salt: 0,
        },
        &security.priv_params,
        cipher,
    )
}

/// 把 `encoded_pdu` 换回请求里的 contextEngineID / contextName。
fn rewrap_scoped(scoped: &[u8], encoded_pdu: &[u8]) -> Vec<u8> {
    let mut cursor = 0usize;
    let Some(outer) = ber::Tlv::parse(scoped, &mut cursor) else {
        return ber::encode_sequence(&[
            ber::encode_octet_string(&[]),
            ber::encode_octet_string(&[]),
            encoded_pdu.to_vec(),
        ]);
    };
    let Some(parts) = outer.children() else {
        return ber::encode_sequence(&[
            ber::encode_octet_string(&[]),
            ber::encode_octet_string(&[]),
            encoded_pdu.to_vec(),
        ]);
    };
    if parts.len() != 3 {
        return ber::encode_sequence(&[
            ber::encode_octet_string(&[]),
            ber::encode_octet_string(&[]),
            encoded_pdu.to_vec(),
        ]);
    }
    ber::encode_sequence(&[
        ber::encode_octet_string(parts[0].value),
        ber::encode_octet_string(parts[1].value),
        encoded_pdu.to_vec(),
    ])
}

#[allow(clippy::too_many_arguments)]
fn build_report(
    msg_id: i64,
    max_size: i64,
    engine_id: &[u8],
    config: &SnmpConfig,
    user: &[u8],
    counter_oid: [u32; 11],
    counter: u32,
    auth: bool,
) -> Answer {
    STATUS.reports_sent.fetch_add(1, Ordering::Relaxed);
    let boots = config.v3_engine_boots as i64;
    let time = engine_time() as i64;
    let varbinds = vec![encode_varbind(&counter_oid, &Some(Value::Counter32(counter)))];
    let pdu = Pdu {
        tag: ber::tag::REPORT,
        request_id: msg_id,
        error_status: 0,
        error_index: 0,
        varbinds: Vec::new(),
    };
    let encoded = encode_pdu(&pdu, &varbinds);
    let scoped = ber::encode_sequence(&[
        ber::encode_octet_string(engine_id),
        ber::encode_octet_string(&[]),
        encoded,
    ]);
    // report 一律明文（引擎发现阶段还没有可用密钥），但**该签名的必须签名**：
    // 请求带了认证时，回包不带 auth 位或不带摘要，对端会把它判成认证失败，
    // 而不是「不知道我这个引擎 / 时间不同步」，诊断信息就丢了。
    let sign = auth && config.v3_auth_protocol != SnmpAuthProtocol::None;
    let mac_len = if sign { config.v3_auth_protocol.mac_len() } else { 0 };
    let zeros = vec![0u8; mac_len];
    let flags = (if sign { 0x01 } else { 0 }) | 0x04;
    let mut bytes = encode_v3_message(&V3Out {
        msg_id,
        max_size,
        flags,
        engine_id,
        engine_boots: boots,
        engine_time: time,
        user,
        auth_params: &zeros,
        priv_params: &[],
        scoped: &scoped,
        encrypted: false,
    });
    if sign {
        let key = usm::localize_key(config.v3_auth_protocol, &config.v3_auth_secret, engine_id);
        if let Some(mac) = key.and_then(|key| usm::auth_mac(config.v3_auth_protocol, &key, &bytes))
        {
            bytes = encode_v3_message(&V3Out {
                msg_id,
                max_size,
                flags,
                engine_id,
                engine_boots: boots,
                engine_time: time,
                user,
                auth_params: &mac,
                priv_params: &[],
                scoped: &scoped,
                encrypted: false,
            });
        }
    }
    Answer { bytes }
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

// ---------------------------------------------------------------- 服务循环

struct SnapshotCache {
    table: Arc<MibTable>,
    taken_at: Instant,
    contact: String,
    location: String,
}

impl SnapshotCache {
    fn empty() -> Self {
        SnapshotCache {
            table: Arc::new(MibTable::default()),
            taken_at: Instant::now() - SNAPSHOT_TTL,
            contact: String::new(),
            location: String::new(),
        }
    }

    fn refresh_if_stale(&mut self, config: &SnmpConfig) {
        let stale = self.taken_at.elapsed() >= SNAPSHOT_TTL;
        if !stale
            && self.contact == config.sys_contact
            && self.location == config.sys_location
            && !self.table.is_empty()
        {
            return;
        }
        let snapshot = mib::collect(&config.sys_contact, &config.sys_location);
        let table = mib::build_table(&snapshot);
        STATUS.mib_entries.store(table.len() as u64, Ordering::Relaxed);
        self.table = Arc::new(table);
        self.contact = config.sys_contact.clone();
        self.location = config.sys_location.clone();
        self.taken_at = Instant::now();
    }
}

/// agent 主循环：配置关闭时纯等待，开启后绑定端口收包。
/// 端口、认证参数、来源白名单每轮都从运行态重读，改配置立即生效。
pub async fn run_agent() {
    mib::mark_process_start();
    // 盐从进程启动时刻起随机化：固定初值会让不同启动的两个进程在引擎时间恰好相同时
    // 用同一把 key + 同一 IV（CFB 复用 IV 直接泄明文）。
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x5a5a_0000_0000_0001);
    SALT.store(seed | 1, Ordering::Relaxed);
    let mut cache = SnapshotCache::empty();
    let mut bound_port: Option<u16> = None;
    let mut socket: Option<UdpSocket> = None;
    loop {
        let config = current_config().snmp.clone();
        if !config.enabled {
            if socket.take().is_some() {
                STATUS.listening.store(false, Ordering::Relaxed);
                set_error(None);
            }
            bound_port = None;
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }
        if bound_port != Some(config.port) || socket.is_none() {
            match UdpSocket::bind(("0.0.0.0", config.port)).await {
                Ok(new_socket) => {
                    STATUS.listening.store(true, Ordering::Relaxed);
                    STATUS.port.store(config.port as u64, Ordering::Relaxed);
                    set_error(None);
                    socket = Some(new_socket);
                    bound_port = Some(config.port);
                }
                Err(error) => {
                    STATUS.listening.store(false, Ordering::Relaxed);
                    set_error(Some(format!("绑定 UDP {} 失败：{error}", config.port)));
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                }
            }
        }
        let Some(active) = socket.as_ref() else {
            continue;
        };
        cache.refresh_if_stale(&config);
        let mut buffer = [0u8; 2048];
        match tokio::time::timeout(Duration::from_secs(1), active.recv_from(&mut buffer)).await {
            Err(_) => continue,
            Ok(Err(error)) => {
                set_error(Some(format!("收包失败：{error}")));
                socket = None;
                continue;
            }
            Ok(Ok((size, peer))) => {
                let Some(reply) = handle_message(&buffer[..size], peer.ip(), &config, &cache.table)
                else {
                    continue;
                };
                if let Err(error) = active.send_to(&reply, peer).await {
                    set_error(Some(format!("回包到 {peer} 失败：{error}")));
                }
            }
        }
    }
}

/// 本机自测：向 `127.0.0.1:<port>` 发一次请求，用回包证明 agent 真的在应答。
///
/// 走本机回环有两个好处：不依赖 `allowed_sources` 里是否有外部网段，也不给
/// 外部留任何口子。v2c 可用时取 `sysDescr.0` 的真实值；只有 v3 时做一次
/// 无认证的引擎发现，收到 `REPORT` 即证明 agent 在监听——但**不能**证明口令正确，
/// 这一点会在结论里写明，避免把「服务活着」冒充「凭据可用」。
pub async fn probe(config: &SnmpConfig) -> landscape_common::observability::ProbeOutcome {
    use landscape_common::observability::ProbeOutcome;

    let started = std::time::Instant::now();
    if !config.enabled {
        return ProbeOutcome::failed("snmp", "SNMP 服务当前未启用", started);
    }
    let endpoint = format!("127.0.0.1:{}", config.port);
    let socket = match tokio::net::UdpSocket::bind("127.0.0.1:0").await {
        Ok(socket) => socket,
        Err(error) => {
            return ProbeOutcome::failed("snmp", format!("创建探测 socket 失败：{error}"), started);
        }
    };
    if let Err(error) = socket.connect(&endpoint).await {
        return ProbeOutcome::failed("snmp", format!("连接 {endpoint} 失败：{error}"), started);
    }

    let v2c_usable = config.v2c_enabled && !config.community.is_empty();
    let (request, expect) = if v2c_usable {
        let pdu = Pdu {
            tag: ber::tag::GET_REQUEST,
            request_id: 0x4f53_5449,
            error_status: 0,
            error_index: 0,
            varbinds: vec![VarBind { oid: SYS_DESCR_OID.to_vec(), value: None }],
        };
        let bind = encode_varbind(&SYS_DESCR_OID, &None);
        let message =
            encode_community_message(1, config.community.as_bytes(), &encode_pdu(&pdu, &[bind]));
        (message, "v2c")
    } else {
        (encode_v3_discovery(0x4f53_5449), "v3")
    };

    if let Err(error) = socket.send(&request).await {
        return ProbeOutcome::failed(
            "snmp",
            format!("发送探测报文到 {endpoint} 失败：{error}"),
            started,
        );
    }
    let mut buffer = [0u8; MAX_RESPONSE_BYTES];
    let received = match tokio::time::timeout(PROBE_WAIT, socket.recv(&mut buffer)).await {
        Ok(Ok(size)) => size,
        Ok(Err(error)) => {
            // 回环上收到 ICMP 端口不可达会以 ConnectionRefused 冒出来。
            return ProbeOutcome::failed(
                "snmp",
                format!("{endpoint} 无应答：{error}（服务未监听该端口）"),
                started,
            );
        }
        Err(_) => {
            return ProbeOutcome::failed(
                "snmp",
                format!(
                    "{endpoint} 在 {} 毫秒内无应答：端口未监听、来源不在白名单，或 community 不匹配",
                    PROBE_WAIT.as_millis()
                ),
                started,
            );
        }
    };

    let Some(message) = parse_message(&buffer[..received]) else {
        return ProbeOutcome::failed(
            "snmp",
            format!("{endpoint} 回了 {received} 字节，但不是可解析的 SNMP 报文"),
            started,
        );
    };
    let Some(pdu) = message.pdu else {
        return ProbeOutcome::failed("snmp", format!("{endpoint} 的回包没有 PDU"), started);
    };
    if expect == "v2c" {
        if pdu.tag != ber::tag::GET_RESPONSE {
            return ProbeOutcome::failed(
                "snmp",
                format!("{endpoint} 回的不是 GetResponse（tag 0x{:02x}）", pdu.tag),
                started,
            );
        }
        if pdu.error_status != 0 {
            return ProbeOutcome::failed(
                "snmp",
                format!(
                    "{endpoint} 返回错误 status={} index={}",
                    pdu.error_status, pdu.error_index
                ),
                started,
            );
        }
        let sys_descr = pdu
            .varbinds
            .first()
            .and_then(|bind| match &bind.value {
                Some(Value::OctetString(bytes)) => Some(String::from_utf8_lossy(bytes).to_string()),
                _ => None,
            })
            .unwrap_or_default();
        return ProbeOutcome::ok(
            "snmp",
            format!(
                "v2c GET sysDescr.0 已回包：{}",
                if sys_descr.is_empty() { "（空值）".to_string() } else { sys_descr }
            ),
            started,
        );
    }
    if pdu.tag == ber::tag::REPORT {
        let reason = pdu
            .varbinds
            .first()
            .map(|bind| bind.oid.iter().map(u32::to_string).collect::<Vec<_>>().join("."))
            .unwrap_or_default();
        return ProbeOutcome::ok(
            "snmp",
            format!(
                "SNMPv3 引擎在线（引擎发现收到 REPORT {reason}）；这里只证明服务在应答，口令与加密档位请用 snmpget 验证"
            ),
            started,
        );
    }
    ProbeOutcome::ok("snmp", format!("{endpoint} 已回包（PDU tag 0x{:02x}）", pdu.tag), started)
}

/// 不带认证的 v3 引擎发现报文：security 全空、usmStatsUnknownEngineIDs 会让
/// agent 回一条 `REPORT`，正好用来判断「有没有人在听」。
fn encode_v3_discovery(request_id: i64) -> Vec<u8> {
    let header = ber::encode_sequence(&[
        ber::encode_int(0x5a5a_0001),      // msgID
        ber::encode_int(65507),            // msgMaxSize
        ber::encode_octet_string(&[0x04]), // msgFlags：reportable
        ber::encode_int(3),                // msgSecurityModel：USM
    ]);
    let security = ber::encode_octet_string(&ber::encode_sequence(&[
        ber::encode_octet_string(&[]), // engineID
        ber::encode_int(0),            // boots
        ber::encode_int(0),            // time
        ber::encode_octet_string(&[]), // user
        ber::encode_octet_string(&[]), // authParams
        ber::encode_octet_string(&[]), // privParams
    ]));
    let pdu = Pdu {
        tag: ber::tag::GET_REQUEST,
        request_id,
        error_status: 0,
        error_index: 0,
        varbinds: vec![VarBind { oid: SYS_DESCR_OID.to_vec(), value: None }],
    };
    let bind = encode_varbind(&SYS_DESCR_OID, &None);
    let scoped = ber::encode_sequence(&[
        ber::encode_octet_string(&[]),
        ber::encode_octet_string(&[]),
        encode_pdu(&pdu, &[bind]),
    ]);
    ber::encode_sequence(&[ber::encode_int(3), header, security, scoped])
}

#[cfg(test)]
mod tests {
    use super::*;
    use mib::{AddrRow, IfaceCounters, IfaceRow, SystemSnapshot};

    fn config() -> SnmpConfig {
        SnmpConfig {
            enabled: true,
            port: 161,
            v2c_enabled: true,
            community: "monitor-community".into(),
            v3_enabled: true,
            v3_engine_id: hex(&[0x80, 0, 0, 0, 5, 1, 2, 3, 4, 5]),
            v3_engine_boots: 1,
            v3_username: "monitor".into(),
            v3_auth_protocol: SnmpAuthProtocol::Sha256,
            v3_auth_secret: "authsecret".into(),
            v3_priv_protocol: SnmpPrivProtocol::Aes128,
            v3_priv_secret: "privsecret".into(),
            allowed_sources: vec!["10.0.0.0/24".into()],
            sys_contact: "ops".into(),
            sys_location: "lab".into(),
        }
    }

    /// 目标测试发出的 v3 发现报文必须能被自家解析器认成 v3：
    /// 这条测试卡的是「探测报文不是随手拼的字节」。
    #[test]
    fn v3_discovery_parses_as_v3_message() {
        let raw = encode_v3_discovery(7);
        let message = parse_message(&raw).expect("自家解析器应能吃下发现报文");
        assert_eq!(message.version, 3);
        match &message.body {
            Body::V3 { security, encrypted, .. } => {
                assert!(security.engine_id.is_empty(), "引擎发现阶段 engineID 必须为空");
                assert!(security.user.is_empty(), "引擎发现阶段不带用户名");
                assert!(!encrypted, "发现报文不加密");
            }
            Body::Community(_) => panic!("v3 报文被解析成了 community 报文"),
        }
        assert_eq!(message.pdu.map(|pdu| pdu.tag), Some(ber::tag::GET_REQUEST));
    }

    fn table() -> MibTable {
        mib::build_table(&SystemSnapshot {
            hostname: "ostium".into(),
            sys_descr: "Ostium test".into(),
            contact: "ops".into(),
            location: "lab".into(),
            ifaces: vec![IfaceRow {
                ifindex: 2,
                name: "ens18".into(),
                mtu: 1500,
                mac: vec![1, 2, 3, 4, 5, 6],
                speed_mbps: Some(1000),
                admin_up: true,
                oper_status: 1,
                if_type: 6,
                counters: IfaceCounters { rx_bytes: 10, tx_bytes: 20, ..Default::default() },
            }],
            addrs: vec![AddrRow {
                addr: "10.0.0.220".parse().unwrap(),
                mask: "255.255.255.0".parse().unwrap(),
                ifindex: 2,
            }],
            ip_forwarding: true,
        })
    }

    fn v2c_get(community: &str, oids: &[&[u32]]) -> Vec<u8> {
        let varbinds: Vec<Vec<u8>> = oids
            .iter()
            .map(|oid| ber::encode_sequence(&[ber::encode_oid(oid), ber::encode_null()]))
            .collect();
        let mut body = Vec::new();
        for bind in &varbinds {
            body.extend_from_slice(bind);
        }
        let pdu = ber::encode_tlv(
            ber::tag::GET_REQUEST,
            &[
                ber::encode_int(1234),
                ber::encode_int(0),
                ber::encode_int(0),
                ber::encode_tlv(ber::tag::SEQUENCE, &body),
            ]
            .concat(),
        );
        encode_community_message(1, community.as_bytes(), &pdu)
    }

    fn v2c_bulk(community: &str, oid: &[u32], non_repeaters: i64, max_reps: i64) -> Vec<u8> {
        let bind = ber::encode_sequence(&[ber::encode_oid(oid), ber::encode_null()]);
        let body = ber::encode_tlv(ber::tag::SEQUENCE, &bind);
        let pdu = ber::encode_tlv(
            ber::tag::GET_BULK_REQUEST,
            &[ber::encode_int(non_repeaters), ber::encode_int(0), ber::encode_int(max_reps), body]
                .concat(),
        );
        encode_community_message(1, community.as_bytes(), &pdu)
    }

    fn parse_response(bytes: &[u8]) -> Pdu {
        let message = parse_message(bytes).expect("response should parse");
        message.pdu.expect("response should carry a plain PDU")
    }

    const SYS_DESCR: [u32; 9] = [1, 3, 6, 1, 2, 1, 1, 1, 0];

    #[test]
    fn source_outside_allowlist_is_dropped() {
        let config = config();
        let request = v2c_get("monitor-community", &[&SYS_DESCR]);
        let reply = handle_message(&request, "192.168.9.9".parse().unwrap(), &config, &table());
        assert!(reply.is_none());
    }

    #[test]
    fn wrong_community_is_dropped() {
        let config = config();
        let request = v2c_get("public", &[&SYS_DESCR]);
        let reply = handle_message(&request, "10.0.0.50".parse().unwrap(), &config, &table());
        assert!(reply.is_none());
    }

    #[test]
    fn v2c_get_returns_value() {
        let config = config();
        let request = v2c_get("monitor-community", &[&SYS_DESCR]);
        let bytes = handle_message(&request, "10.0.0.50".parse().unwrap(), &config, &table())
            .expect("should answer");
        let pdu = parse_response(&bytes);
        assert_eq!(pdu.tag, ber::tag::GET_RESPONSE);
        assert_eq!(pdu.request_id, 1234);
        assert_eq!(pdu.error_status, 0);
        assert_eq!(pdu.varbinds.len(), 1);
        assert_eq!(pdu.varbinds[0].oid, SYS_DESCR.to_vec());
        assert!(matches!(pdu.varbinds[0].value, Some(Value::OctetString(_))));
    }

    #[test]
    fn v2c_missing_oid_yields_no_such_object() {
        let config = config();
        let missing: [u32; 9] = [1, 3, 6, 1, 2, 1, 1, 99, 0];
        let request = v2c_get("monitor-community", &[&missing]);
        let bytes = handle_message(&request, "10.0.0.50".parse().unwrap(), &config, &table())
            .expect("should answer");
        let message = parse_message(&bytes).unwrap();
        // noSuchObject 是例外值，解码成 value=None。
        assert!(message.pdu.unwrap().varbinds[0].value.is_none());
    }

    #[test]
    fn set_request_is_rejected_not_executed() {
        let config = config();
        let varbind = ber::encode_sequence(&[
            ber::encode_oid(&SYS_DESCR),
            ber::encode_octet_string(b"hacked"),
        ]);
        let pdu = ber::encode_tlv(
            ber::tag::SET_REQUEST,
            &[
                ber::encode_int(7),
                ber::encode_int(0),
                ber::encode_int(0),
                ber::encode_tlv(ber::tag::SEQUENCE, &varbind),
            ]
            .concat(),
        );
        let request = encode_community_message(1, b"monitor-community", &pdu);
        let bytes = handle_message(&request, "10.0.0.50".parse().unwrap(), &config, &table())
            .expect("should answer");
        let pdu = parse_response(&bytes);
        assert_eq!(pdu.error_status, 6, "SET 必须回 noAccess");
        assert_eq!(pdu.error_index, 0);
    }

    #[test]
    fn bulk_walk_returns_multiple_rows() {
        let config = config();
        let request = v2c_bulk("monitor-community", &[1, 3, 6, 1, 2, 1], 0, 10);
        let bytes = handle_message(&request, "10.0.0.50".parse().unwrap(), &config, &table())
            .expect("should answer");
        let pdu = parse_response(&bytes);
        assert!(pdu.varbinds.len() > 1, "bulk 应返回多行，实际 {}", pdu.varbinds.len());
        let mut previous: Option<Vec<u32>> = None;
        for bind in &pdu.varbinds {
            if let Some(prev) = &previous {
                assert!(bind.oid > *prev, "bulk 结果必须严格递增");
            }
            previous = Some(bind.oid.clone());
        }
    }

    #[test]
    fn engine_id_generation_is_hex_and_stable_shape() {
        let generated = generate_engine_id();
        assert_eq!(generated.len(), 20, "{generated}");
        assert!(generated.starts_with("8000000005"), "{generated}");
        assert!(unhex(&generated).is_some());
        assert!(unhex("xyz").is_none());
    }

    #[test]
    fn empty_engine_id_gets_report() {
        // 构造一个 engineID 为空的 v3 请求：模拟 net-snmp 的引擎发现。
        let header = ber::encode_sequence(&[
            ber::encode_int(1),
            ber::encode_int(65507),
            ber::encode_octet_string(&[0x04]),
            ber::encode_int(3),
        ]);
        let usm = ber::encode_sequence(&[
            ber::encode_octet_string(&[]),
            ber::encode_int(0),
            ber::encode_int(0),
            ber::encode_octet_string(b"monitor"),
            ber::encode_octet_string(&[]),
            ber::encode_octet_string(&[]),
        ]);
        let scoped = ber::encode_sequence(&[
            ber::encode_octet_string(&[]),
            ber::encode_octet_string(&[]),
            ber::encode_tlv(
                ber::tag::GET_REQUEST,
                &[
                    ber::encode_int(9),
                    ber::encode_int(0),
                    ber::encode_int(0),
                    ber::encode_tlv(ber::tag::SEQUENCE, &[]),
                ]
                .concat(),
            ),
        ]);
        let request = ber::encode_sequence(&[
            ber::encode_int(3),
            header,
            ber::encode_octet_string(&usm),
            ber::encode_octet_string(&scoped),
        ]);
        let config = config();
        let parsed = parse_message(&request);
        assert!(parsed.is_some(), "v3 请求应可解析");
        let bytes = handle_message(&request, "10.0.0.50".parse().unwrap(), &config, &table())
            .expect("discovery 必须回 report");
        let message = parse_message(&bytes).expect("report 应可解析");
        let Body::V3 { security, .. } = &message.body else {
            panic!("report 必须是 v3");
        };
        assert_eq!(security.engine_id, unhex(&config.v3_engine_id).unwrap());
        let pdu = message.pdu.expect("report 内含明文 PDU");
        assert_eq!(pdu.tag, ber::tag::REPORT);
        assert_eq!(pdu.varbinds[0].oid, OID_USM_UNKNOWN_ENGINE_IDS.to_vec());
    }

    /// 配了认证+加密的用户，不允许降级到 noAuthNoPriv 白拿数据。
    #[test]
    fn lower_security_level_is_rejected() {
        let config = config();
        let engine_id = unhex(&config.v3_engine_id).unwrap();
        let header = ber::encode_sequence(&[
            ber::encode_int(11),
            ber::encode_int(65507),
            ber::encode_octet_string(&[0x04]),
            ber::encode_int(3),
        ]);
        let usm = ber::encode_sequence(&[
            ber::encode_octet_string(&engine_id),
            ber::encode_int(1),
            ber::encode_int(0),
            ber::encode_octet_string(b"monitor"),
            ber::encode_octet_string(&[]),
            ber::encode_octet_string(&[]),
        ]);
        let scoped = ber::encode_sequence(&[
            ber::encode_octet_string(&engine_id),
            ber::encode_octet_string(&[]),
            ber::encode_tlv(
                ber::tag::GET_REQUEST,
                &[
                    ber::encode_int(21),
                    ber::encode_int(0),
                    ber::encode_int(0),
                    ber::encode_tlv(ber::tag::SEQUENCE, &[]),
                ]
                .concat(),
            ),
        ]);
        let request = ber::encode_sequence(&[
            ber::encode_int(3),
            header,
            ber::encode_octet_string(&usm),
            ber::encode_octet_string(&scoped),
        ]);
        let bytes = handle_message(&request, "10.0.0.50".parse().unwrap(), &config, &table())
            .expect("必须回 report 而不是静默丢弃");
        let message = parse_message(&bytes).expect("report 可解析");
        let pdu = message.pdu.expect("report 含明文 PDU");
        assert_eq!(pdu.tag, ber::tag::REPORT);
        assert_eq!(pdu.varbinds[0].oid, OID_USM_UNSUPPORTED_SEC_LEVELS.to_vec());
    }

    #[test]
    fn truncated_message_is_dropped() {
        let config = config();
        let request = v2c_get("monitor-community", &[&SYS_DESCR]);
        for cut in 0..request.len() {
            let _ =
                handle_message(&request[..cut], "10.0.0.50".parse().unwrap(), &config, &table());
        }
        // 只断言不 panic；截断包必须被丢弃而不是崩掉进程。
    }

    #[test]
    fn constant_time_eq_semantics() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }
}
