#![cfg(all(feature = "tunnel-pmtu", feature = "memory"))]

use sdk_lattice::network::{
    ip::{
        ipv6,
        model::Ipv6Address,
        path_mtu::{PathMtu, TrackedPathMtu, Update},
    },
    tunnel::{self, AsyncPacketSink, MateriaPacket, MateriaPool, PooledPacketSource},
    tunnel_path::{SendError, TunnelPath},
};
use std::{
    alloc::Layout,
    future::Future,
    task::{Context, Waker},
    time::Duration,
};

mod support;
use support::{complete, loopback};

const LOCAL: Ipv6Address = Ipv6Address::new([0x2001, 0xdb8, 1, 0, 0, 0, 0, 1]);
const REMOTE: Ipv6Address = Ipv6Address::new([0x2001, 0xdb8, 2, 0, 0, 0, 0, 2]);
const ROUTER: Ipv6Address = Ipv6Address::new([0x2001, 0xdb8, 1, 0, 0, 0, 0, 254]);

fn send_pool() -> MateriaPool {
    MateriaPool::new(Layout::from_size_align(1536, 64).unwrap(), 1).unwrap()
}

fn packet(pool: &MateriaPool, full_len: usize) -> MateriaPacket {
    // Use the canonical Materia owner returned by Tunnel's packet source.
    let mut packet = sdk_lattice::memory::Buffer::new(pool.try_acquire().unwrap());
    packet.retain(0..full_len).unwrap();
    let payload_len = full_len - 40;
    let mut view =
        ipv6::Ipv6PacketMut::encode(packet.as_mut(), payload_len, LOCAL, REMOTE, 17, 64).unwrap();
    view.payload_mut().fill(0);
    view.payload_mut()[..8].copy_from_slice(&[0x91, 0x20, 1, 0xbb, 5, 0xb4, 0xac, 0x72]);
    packet
}

fn tracker() -> TrackedPathMtu<4> {
    TrackedPathMtu::new(
        PathMtu::new(LOCAL.into(), REMOTE.into(), 1500).unwrap(),
        Duration::from_secs(10),
    )
}

fn feedback(sent: &[u8], mtu: u32) -> [u8; 96] {
    let mut buffer = [0; 96];
    let mut view = ipv6::Ipv6PacketMut::encode(&mut buffer, 56, ROUTER, LOCAL, 58, 64).unwrap();
    view.payload_mut()[8..].copy_from_slice(&sent[..48]);
    assert!(ipv6::icmp::encode_packet_too_big(
        view.payload_mut(),
        mtu,
        ROUTER,
        LOCAL
    ));
    buffer
}

#[test]
fn original_owner_returns_and_loopback_feedback_caps_the_next_write() {
    let (port, peer) = loopback();
    let tx = send_pool();
    let rx = send_pool();
    let source = PooledPacketSource::new(&port, &rx).unwrap();
    let path = TunnelPath::new(&source, &port, tracker());

    let outgoing = packet(&tx, 1500);
    let base = outgoing.as_ref().as_ptr();
    let (outgoing, result) = complete(path.send(outgoing));
    result.unwrap();
    assert_eq!(outgoing.as_ref().as_ptr(), base);
    drop(outgoing); // The actual transmitted slot can already be reused.

    let mut wire = [0; 1536];
    assert_eq!(peer.recv(&mut wire).unwrap(), 1500);
    let response = feedback(&wire, 1280);
    let receive_slot = rx.try_acquire().unwrap();
    let rx_base = receive_slot.as_ref().as_ptr();
    drop(receive_slot);
    assert_eq!(peer.send(&response).unwrap(), response.len());
    let (received, update) = complete(path.recv()).unwrap();
    assert_eq!(received.as_ref().as_ptr(), rx_base);
    assert_eq!(received.as_ref(), response);
    assert_eq!(
        update,
        Some(Update {
            previous: 1500,
            current: 1280
        })
    );
    assert_eq!(path.mtu(), 1280);

    let oversized = packet(&tx, 1500);
    let (oversized, result) = complete(path.send(oversized));
    assert_eq!(oversized.as_ref().as_ptr(), base);
    assert!(matches!(
        result,
        Err(SendError::TooLarge {
            packet_len: 1500,
            mtu: 1280
        })
    ));
    drop(oversized);
    let (_, result) = complete(path.send(packet(&tx, 1280)));
    result.unwrap();
    assert_eq!(peer.recv(&mut wire).unwrap(), 1280);
}

struct RefuseWrite(bool);

impl AsyncPacketSink<MateriaPacket> for RefuseWrite {
    async fn send_packet(&self, packet: MateriaPacket) -> (MateriaPacket, tunnel::Result<usize>) {
        let result = if self.0 {
            Ok(packet.as_ref().len() - 1)
        } else {
            Err(tunnel::Error::Disconnected)
        };
        (packet, result)
    }
}

#[test]
fn failed_and_short_writes_cannot_create_a_feedback_record() {
    let (port, peer) = loopback();
    let tx = send_pool();
    let rx = send_pool();
    let source = PooledPacketSource::new(&port, &rx).unwrap();
    for short in [false, true] {
        let sink = RefuseWrite(short);
        let path = TunnelPath::new(&source, &sink, tracker());
        let outgoing = packet(&tx, 1500);
        let base = outgoing.as_ref().as_ptr();
        let response = feedback(outgoing.as_ref(), 1280);
        let (outgoing, result) = complete(path.send(outgoing));
        assert_eq!(outgoing.as_ref().as_ptr(), base);
        if short {
            assert!(matches!(
                result,
                Err(SendError::Io(tunnel::Error::InvalidSendCount {
                    expected: 1500,
                    actual: 1499
                }))
            ));
        } else {
            assert!(matches!(
                result,
                Err(SendError::Io(tunnel::Error::Disconnected))
            ));
        }
        peer.send(&response).unwrap();
        let (received, update) = complete(path.recv()).unwrap();
        assert_eq!(received.as_ref(), response);
        assert_eq!(update, None);
        assert_eq!(path.mtu(), 1500);
    }
}

struct PendingWrite;

impl AsyncPacketSink<MateriaPacket> for PendingWrite {
    async fn send_packet(&self, packet: MateriaPacket) -> (MateriaPacket, tunnel::Result<usize>) {
        std::future::pending::<()>().await;
        (packet, Ok(0))
    }
}

#[test]
fn cancelled_write_returns_the_slot_and_does_not_authorize_feedback() {
    let (port, peer) = loopback();
    let tx = send_pool();
    let rx = send_pool();
    let source = PooledPacketSource::new(&port, &rx).unwrap();
    let path = TunnelPath::new(&source, &PendingWrite, tracker());
    let outgoing = packet(&tx, 1500);
    let response = feedback(outgoing.as_ref(), 1280);
    let base = outgoing.as_ref().as_ptr();
    {
        let mut future = std::pin::pin!(path.send(outgoing));
        assert!(
            future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending()
        );
        assert!(tx.try_acquire().is_err());
    }
    assert_eq!(tx.try_acquire().unwrap().as_ref().as_ptr(), base);
    peer.send(&response).unwrap();
    assert_eq!(complete(path.recv()).unwrap().1, None);
    assert_eq!(path.mtu(), 1500);
}
