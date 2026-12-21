use ip_lattice::{
    IpPacketRef, PacketError,
    path_mtu::{TrackedPathMtu, Update},
};
use std::{
    fmt,
    sync::{Mutex, MutexGuard},
    time::Instant,
};
use tunnel_lattice::{AsyncPacketSink, AsyncPacketSource};

/// Why an IP packet was not fully sent on the selected path.
#[derive(Debug)]
#[non_exhaustive]
pub enum SendError {
    /// The owner does not contain a valid IP packet.
    InvalidPacket(PacketError),
    /// The owner includes bytes beyond the declared IP packet.
    TrailingBytes,
    /// The packet endpoints do not match the selected outbound path.
    WrongPath,
    /// The packet exceeds the current estimate and was not sent.
    TooLarge {
        /// Full IP packet length in bytes.
        packet_len: usize,
        /// Current Path MTU in bytes.
        mtu: u32,
    },
    /// The provider failed or did not report a complete write. No history was recorded.
    Io(tunnel_lattice::Error),
}

impl fmt::Display for SendError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPacket(error) => error.fmt(out),
            Self::TrailingBytes => out.write_str("bytes after the declared IP packet"),
            Self::WrongPath => out.write_str("packet endpoints do not match this path"),
            Self::TooLarge { packet_len, mtu } => write!(
                out,
                "{packet_len}-byte packet exceeds the path MTU of {mtu} bytes"
            ),
            Self::Io(error) => error.fmt(out),
        }
    }
}

impl std::error::Error for SendError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidPacket(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// An explicitly paired raw IP packet source and sink for one resolved path.
///
/// The source must supply inbound packets and the sink must represent successful
/// outgoing transmission on that same path. A write to a host-injection TUN
/// endpoint is not proof that the host sent the packet onwards.
/// The caller owns provider setup and must replace this value on a route change.
/// Does not open native interfaces, configure routes or send upward MTU probes.
pub struct TunnelPath<'io, R, S, const N: usize> {
    source: &'io R,
    sink: &'io S,
    state: Mutex<TrackedPathMtu<N>>,
}

impl<'io, R, S, const N: usize> TunnelPath<'io, R, S, N> {
    /// Binds the path to existing packet providers without allocating storage.
    pub fn new(source: &'io R, sink: &'io S, tracker: TrackedPathMtu<N>) -> Self {
        Self {
            source,
            sink,
            state: Mutex::new(tracker),
        }
    }

    /// The estimated maximum full IP packet length in bytes.
    pub fn mtu(&self) -> u32 {
        self.state().current()
    }

    fn state(&self) -> MutexGuard<'_, TrackedPathMtu<N>> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Sends one complete raw IP packet. Returns its original owner on every
    /// completion. Oversized packets are returned without I/O.
    ///
    /// The tracker stores only a prefix and only after a full successful
    /// write. Unsupported packet types may be sent, but are not tracked.
    /// With concurrent receive, updates apply to the next admission check;
    /// they do not revoke an already admitted write.
    pub async fn send<B>(&self, packet: B) -> (B, Result<(), SendError>)
    where
        B: AsRef<[u8]> + Send,
        S: AsyncPacketSink<B>,
    {
        let expected = match self.admit(packet.as_ref()) {
            Ok(expected) => expected,
            Err(error) => return (packet, Err(error)),
        };
        let (packet, result) = self.sink.send_packet(packet).await;
        let result = match result {
            Err(error) => Err(SendError::Io(error)),
            Ok(actual) if actual != expected => {
                Err(SendError::Io(tunnel_lattice::Error::InvalidSendCount {
                    expected,
                    actual,
                }))
            }
            Ok(_) => {
                if let Ok(view) = IpPacketRef::parse(packet.as_ref()) {
                    let _ = self.state().record_sent(&view, Instant::now());
                }
                Ok(())
            }
        };
        (packet, result)
    }

    fn admit(&self, bytes: &[u8]) -> Result<usize, SendError> {
        let view = IpPacketRef::parse(bytes).map_err(SendError::InvalidPacket)?;
        if view.bytes().len() != bytes.len() {
            return Err(SendError::TrailingBytes);
        }
        let state = self.state();
        if !state.is_outbound(&view) {
            return Err(SendError::WrongPath);
        }
        let mtu = state.current();
        if bytes.len() > mtu as usize {
            return Err(SendError::TooLarge {
                packet_len: bytes.len(),
                mtu,
            });
        }
        Ok(bytes.len())
    }
}

impl<R: AsyncPacketSource, S, const N: usize> TunnelPath<'_, R, S, N> {
    /// Receives the native owner and, when feedback changes this path, its new
    /// MTU. Does not swallow ordinary traffic or malformed/unmatched feedback.
    /// The packet stays available for inspection by the caller.
    pub async fn recv(&self) -> tunnel_lattice::Result<(R::Packet, Option<Update>)> {
        let packet = self.source.recv_packet().await?;
        let update = IpPacketRef::parse(packet.as_ref()).ok().and_then(|view| {
            let is_icmp = match &view {
                IpPacketRef::V4(packet) => packet.protocol() == 1,
                IpPacketRef::V6(packet) => packet.next_header() == 58,
            };
            // Ordinary TCP/UDP does not contend on the receive-side tracker.
            if !is_icmp {
                return None;
            }
            self.state().observe(&view, Instant::now()).ok().flatten()
        });
        Ok((packet, update))
    }
}
