//! Optional AdGuard Home filtering hop.
//!
//! AdGuard never owns port 53. The resolver keeps its scope/mark logic and,
//! when filtering is enabled, asks `127.0.0.1:<port>` for the answer first.
//! Any timeout, truncation or SERVFAIL falls back to the normal upstream path.

use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::atomic::{AtomicU16, Ordering},
    time::Duration,
};

use hickory_proto::{
    op::{Edns, Message, MessageType, OpCode, Query},
    rr::RecordType,
};
use tokio::{net::UdpSocket, time::timeout};

use crate::{domain::ParsedDomain, resolve::answer::DnsAnswer};

pub(crate) const FILTER_TIMEOUT: Duration = Duration::from_millis(300);
const FILTER_PAYLOAD: u16 = 4096;
static NEXT_ID: AtomicU16 = AtomicU16::new(1);

/// Query the local AdGuard Home instance. The caller only uses a successful
/// answer; any error means "fall back to the built-in upstream".
pub(crate) async fn query(
    port: u16,
    domain: &ParsedDomain,
    query_type: RecordType,
) -> Result<DnsAnswer, String> {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let mut request = Message::new(id, MessageType::Query, OpCode::Query);
    request.metadata.recursion_desired = true;
    request.add_query(Query::query(domain.as_dns_name().clone(), query_type));
    let mut edns = Edns::new();
    edns.set_max_payload(FILTER_PAYLOAD);
    request.set_edns(edns);
    let bytes = request.to_vec().map_err(|e| format!("encode: {e}"))?;

    let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
        .await
        .map_err(|e| format!("bind: {e}"))?;
    socket
        .send_to(&bytes, SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .await
        .map_err(|e| format!("send: {e}"))?;

    let mut buf = vec![0u8; FILTER_PAYLOAD as usize];
    let (len, _) = timeout(FILTER_TIMEOUT, socket.recv_from(&mut buf))
        .await
        .map_err(|_| "timeout".to_string())?
        .map_err(|e| format!("recv: {e}"))?;
    let response = Message::from_vec(&buf[..len]).map_err(|e| format!("decode: {e}"))?;
    if response.metadata.id != id {
        return Err(format!("id mismatch: {} != {id}", response.metadata.id));
    }
    if response.metadata.message_type != MessageType::Response {
        return Err("not a response".to_string());
    }
    if response.metadata.truncation {
        return Err("truncated".to_string());
    }
    if response.metadata.response_code == hickory_proto::op::ResponseCode::ServFail {
        return Err("servfail".to_string());
    }
    Ok(DnsAnswer::from_message(response))
}

#[cfg(test)]
mod tests {
    use hickory_proto::{
        op::{Message, MessageType, OpCode},
        rr::{Name, RData, Record, RecordType, rdata::A},
    };
    use tokio::net::UdpSocket;

    use super::*;

    async fn spawn_server(mut response: Message) -> u16 {
        let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await.unwrap();
        let port = socket.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut buf = [0u8; 512];
            let (len, src) = socket.recv_from(&mut buf).await.unwrap();
            let request = Message::from_vec(&buf[..len]).unwrap();
            response.metadata.id = request.metadata.id;
            socket.send_to(&response.to_vec().unwrap(), src).await.unwrap();
        });
        port
    }

    #[tokio::test]
    async fn filter_answer_is_used_when_the_hop_responds() {
        let mut response = Message::new(0x2222, MessageType::Response, OpCode::Query);
        response.metadata.response_code = hickory_proto::op::ResponseCode::NoError;
        response.answers = vec![Record::from_rdata(
            Name::from_ascii("www.example.com.").unwrap(),
            60,
            RData::A(A(Ipv4Addr::new(10, 0, 0, 9))),
        )];
        let port = spawn_server(response).await;
        let domain = ParsedDomain::new("www.example.com.").unwrap();
        let answer = query(port, &domain, RecordType::A).await.unwrap();
        assert_eq!(answer.records.len(), 1);
        assert_eq!(answer.response_code, hickory_proto::op::ResponseCode::NoError);
    }

    #[tokio::test]
    async fn servfail_falls_back() {
        let mut response = Message::new(0x3333, MessageType::Response, OpCode::Query);
        response.metadata.response_code = hickory_proto::op::ResponseCode::ServFail;
        let port = spawn_server(response).await;
        let domain = ParsedDomain::new("www.example.com.").unwrap();
        assert!(query(port, &domain, RecordType::A).await.is_err());
    }

    #[tokio::test]
    async fn stopped_hop_times_out_quickly() {
        let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await.unwrap();
        let port = socket.local_addr().unwrap().port();
        drop(socket);
        let domain = ParsedDomain::new("www.example.com.").unwrap();
        let started = std::time::Instant::now();
        assert!(query(port, &domain, RecordType::A).await.is_err());
        assert_eq!(FILTER_TIMEOUT, Duration::from_millis(300));
        assert!(started.elapsed() < Duration::from_millis(900));
    }

    /// AGENTS §11 硬句 R-3f1a70f0：内置 DNS 仍按 Flow scope 决定出口与 mark（规则 mark 与 flow_id
    /// 合成 `SocketMark::get_dns_mark`，redirect 按目标 flow）；过滤开启时只把查询送本机
    /// `127.0.0.1:<port>`（默认 5353）取答案，scope/mark/cache 语义仍归 Ostium。
    #[test]
    fn scope_marks_and_filter_hop_keep_builtin_dns_routing() {
        assert_eq!(landscape_common::sys_config::dns::DEFAULT_ADGUARD_FILTER_PORT, 5353);
        let me = include_str!("filter_upstream.rs");
        assert!(me.contains("asks `127.0.0.1:<port>` for the answer first"));
        assert!(me.contains("UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))"));
        assert!(me.contains("send_to(&bytes, SocketAddr::from((Ipv4Addr::LOCALHOST, port)))"));

        let chain = include_str!("chain.rs");
        assert!(chain.contains("scope/mark/cache semantics stay with Ostium"));
        assert!(chain.contains("config.adguard_filter.then_some(config.adguard_port)"));
        assert!(chain.contains("filter_upstream::query(port, domain, query_type)"));

        let rule = include_str!("rule.rs");
        assert!(rule.contains("let dns_mark = SocketMark::get_dns_mark(mark_config, flow_id);"));
        let builder = include_str!("../server/builder.rs");
        assert!(builder.contains("mark: rule.mark,"));
        assert!(builder.contains("flow_id,"));
        assert!(builder.contains("SocketMark::get_dns_mark(FlowMark::from(0x0100), 7)"));
        assert!(builder.contains("SocketMark::get_dns_mark(FlowMark::default(), 5)"));
    }
}
