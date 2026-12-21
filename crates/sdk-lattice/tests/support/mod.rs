use sdk_lattice::network::tunnel::{self, AsyncPacketIo, AsyncPacketSink, MateriaPacket};
use std::{
    future::Future,
    net::UdpSocket,
    task::{Context, Poll, Waker},
    time::Duration,
};

pub fn complete<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("test providers only complete synchronously"),
    }
}

// Real local socket I/O implementing the public Tunnel provider contracts.
// The datagram is an opaque carrier for a raw IP packet; no host TUN is opened.
pub struct LoopbackPort(UdpSocket);

impl AsyncPacketIo for LoopbackPort {
    async fn recv(&self, out: &mut [u8]) -> tunnel::Result<usize> {
        self.0.recv(out).map_err(|_| tunnel::Error::Disconnected)
    }

    async fn send(&self, packet: &[u8]) -> tunnel::Result<usize> {
        self.0.send(packet).map_err(|_| tunnel::Error::Disconnected)
    }
}

impl AsyncPacketSink<MateriaPacket> for LoopbackPort {
    async fn send_packet(&self, packet: MateriaPacket) -> (MateriaPacket, tunnel::Result<usize>) {
        let written = self.send(packet.as_ref()).await;
        (packet, written)
    }
}

pub fn loopback() -> (LoopbackPort, UdpSocket) {
    let local = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    let peer = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    local.connect(peer.local_addr().unwrap()).unwrap();
    peer.connect(local.local_addr().unwrap()).unwrap();
    for socket in [&local, &peer] {
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
    }
    (LoopbackPort(local), peer)
}
