//! Save-time reachability probe for the optional AdGuard filtering hop.
//!
//! Enabling the filter must not be allowed unless the local instance really
//! answers a DNS query; otherwise every request would pay a 300 ms timeout
//! before falling back to the built-in upstream.

use std::{
    net::{Ipv4Addr, SocketAddr},
    time::Duration,
};

use hickory_proto::{
    op::{Edns, Message, MessageType, OpCode, Query, ResponseCode},
    rr::{Name, RecordType},
};
use tokio::{net::UdpSocket, time::timeout};

use crate::dns::error::DnsServiceError;

const PROBE_NAME: &str = "example.com.";
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const PROBE_PAYLOAD: u16 = 4096;

pub async fn probe_filter_upstream(port: u16) -> Result<(), DnsServiceError> {
    let unreachable = || DnsServiceError::AdguardUnreachable { port };
    let mut request = Message::new(0x4f53, MessageType::Query, OpCode::Query);
    request.metadata.recursion_desired = true;
    request
        .add_query(Query::query(Name::from_ascii(PROBE_NAME).expect("static name"), RecordType::A));
    let mut edns = Edns::new();
    edns.set_max_payload(PROBE_PAYLOAD);
    request.set_edns(edns);
    let bytes = request.to_vec().map_err(|_| unreachable())?;

    let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
        .await
        .map_err(|_| unreachable())?;
    socket
        .send_to(&bytes, SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .await
        .map_err(|_| unreachable())?;

    let mut buf = vec![0u8; PROBE_PAYLOAD as usize];
    let (len, _) = timeout(PROBE_TIMEOUT, socket.recv_from(&mut buf))
        .await
        .map_err(|_| unreachable())?
        .map_err(|_| unreachable())?;
    let response = Message::from_vec(&buf[..len]).map_err(|_| unreachable())?;
    if response.metadata.message_type != MessageType::Response {
        return Err(unreachable());
    }
    if response.metadata.response_code != ResponseCode::NoError || response.answers.is_empty() {
        return Err(unreachable());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_proto::rr::{RData, Record, rdata::A};

    #[tokio::test]
    async fn probe_accepts_an_answering_hop_and_rejects_a_dead_port() {
        let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await.unwrap();
        let port = socket.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut buf = [0u8; 512];
            let (len, src) = socket.recv_from(&mut buf).await.unwrap();
            let request = Message::from_vec(&buf[..len]).unwrap();
            let mut response =
                Message::new(request.metadata.id, MessageType::Response, OpCode::Query);
            response.metadata.recursion_desired = true;
            response.answers = vec![Record::from_rdata(
                Name::from_ascii(PROBE_NAME).unwrap(),
                60,
                RData::A(A(Ipv4Addr::new(93, 184, 216, 34))),
            )];
            socket.send_to(&response.to_vec().unwrap(), src).await.unwrap();
        });
        assert!(probe_filter_upstream(port).await.is_ok());

        let dead = UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await.unwrap();
        let dead_port = dead.local_addr().unwrap().port();
        drop(dead);
        assert!(probe_filter_upstream(dead_port).await.is_err());
    }
}
