//! Application-facing Lattice SDK, organized by networking layer.
//!
//! Features select public modules explicitly. Lower-layer dependencies may
//! still be used internally without exposing their APIs through this facade.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// A domain-tagged query interface over the explicitly enabled providers.
pub mod capability;

/// Canonical memory types and explicitly selected providers.
#[cfg(feature = "memory")]
pub use mem_materia as memory;

/// Async primitives and optionally native platform readiness.
#[cfg(feature = "runtime")]
pub use async_lattice as runtime;

/// Application and session protocols.
#[cfg(any(feature = "http", feature = "tls", feature = "dns", feature = "quic"))]
pub mod protocols {
    /// HTTP messages and provider contracts, plus explicitly selected codecs.
    #[cfg(feature = "http")]
    pub mod http {
        pub use http_lattice::*;

        /// HTTPS constructors with an explicit crypto backend and trust anchors.
        #[cfg(any(feature = "https-tls-ring", feature = "https-tls-aws-lc"))]
        pub mod https {
            pub use crate::https_client::*;
        }
    }

    /// TLS session metadata and provider contracts; crypto engines are opt-in.
    #[cfg(feature = "tls")]
    pub use tls_lattice as tls;

    /// DNS protocols and resolver/server contracts.
    #[cfg(feature = "dns")]
    pub use dns_lattice as dns;

    /// QUIC models, wire codecs and replaceable endpoint/stream contracts.
    #[cfg(feature = "quic")]
    pub use quic_lattice as quic;
}

/// Packets, transport, OS network management and tunnel interfaces.
#[cfg(any(
    feature = "link",
    feature = "ip",
    feature = "transport",
    feature = "net",
    feature = "tunnel"
))]
pub mod network {
    /// Link-layer models, MAC addresses and Ethernet frame views.
    #[cfg(feature = "link")]
    pub use link_lattice as link;

    /// Internet-layer models and borrowed IPv4 and IPv6 packet views.
    #[cfg(feature = "ip")]
    pub use ip_lattice as ip;

    /// Transport models, wire codecs and socket provider contracts.
    #[cfg(feature = "transport")]
    pub use transport_lattice as transport;

    /// Borrowed IP-to-transport packet decoding.
    #[cfg(all(feature = "ip", feature = "transport"))]
    pub mod packet {
        pub use crate::packet::*;
    }

    /// Operating-system network inspection, configuration and monitoring.
    #[cfg(feature = "net")]
    pub use net_lattice as net;

    /// Tunnel devices, packet I/O and independently selected backends.
    #[cfg(feature = "tunnel")]
    pub use tunnel_lattice as tunnel;

    /// Path MTU tracking at an explicit userspace tunnel I/O boundary.
    #[cfg(feature = "tunnel-pmtu")]
    pub mod tunnel_path {
        pub use crate::tunnel_path::*;
    }

    /// IPv6 neighbor and route state driven by an explicit Ethernet ingress.
    #[cfg(feature = "tunnel-ndp")]
    pub mod ipv6_ingress {
        pub use crate::ipv6_ingress::*;
    }
}

/// Rule compilation and policy queries.
#[cfg(feature = "flow")]
pub mod policy {
    /// Runtime-independent policy compilation, matching and immutable snapshots.
    pub use flow_lattice as flow;

    /// Builds a policy input directly from a validated IP packet.
    ///
    /// The destination is copied as a small address value; supplied domain
    /// and application metadata are borrowed unchanged. No transport
    /// decoding, DNS lookup, allocation or payload copy is performed.
    /// IP fragments can be classified by their destination without
    /// requiring transport reassembly. Metadata is supplied by the caller,
    /// not inferred from untrusted packet contents.
    #[cfg(feature = "ip")]
    pub fn flow_from_ip<'a>(
        packet: &ip_lattice::IpPacketRef<'_>,
        domain: Option<&'a str>,
        application: Option<&'a str>,
    ) -> flow::Flow<'a> {
        use ip_lattice::model::IpAddress;
        use std::net::IpAddr;

        let destination = match packet.destination() {
            IpAddress::V4(address) => IpAddr::V4(address.into()),
            IpAddress::V6(address) => IpAddr::V6(address.into()),
        };
        flow::Flow {
            destination: Some(destination),
            domain,
            application,
        }
    }

    /// Evaluates a policy directly against an IP packet and caller metadata.
    ///
    /// The decision borrows the policy, not the packet or metadata. It may
    /// therefore outlive the receive buffer, while that policy remains alive.
    #[cfg(feature = "ip")]
    pub fn evaluate_ip<'p>(
        policy: &'p flow::Policy,
        packet: &ip_lattice::IpPacketRef<'_>,
        domain: Option<&str>,
        application: Option<&str>,
    ) -> flow::Decision<'p> {
        policy.evaluate(&flow_from_ip(packet, domain, application))
    }

    #[cfg(all(test, feature = "ip"))]
    mod tests {
        use super::*;
        use flow::{Action, DomainMatch, IpPrefix, Policy, Rule};
        use ip_lattice::IpPacketRef;

        #[test]
        fn classifies_fragments_without_transport_and_borrows_metadata() {
            let mut bytes = [0; 20];
            bytes[0] = 0x45;
            bytes[3] = 20;
            bytes[6] = 0x20;
            bytes[9] = 17;
            bytes[16..20].copy_from_slice(&[192, 0, 2, 9]);
            let packet = IpPacketRef::parse(&bytes).unwrap();
            let domain = String::from("example.test");
            let application = String::from("client");
            let input = flow_from_ip(&packet, Some(&domain), Some(&application));
            assert_eq!(input.domain.unwrap().as_ptr(), domain.as_ptr());
            assert_eq!(input.application.unwrap().as_ptr(), application.as_ptr());

            let policy = Policy::new(
                vec![Rule {
                    destination: IpPrefix::new("192.0.2.0".parse().unwrap(), 24),
                    domain: Some(DomainMatch::Exact("example.test".into())),
                    application: Some("client".into()),
                    action: Action::Route("local".into()),
                }],
                Action::Block,
            );
            let decision = evaluate_ip(&policy, &packet, Some(&domain), Some(&application));
            assert_eq!(decision.rule_index, Some(0));
            assert!(std::ptr::eq(decision.action, &policy.rules()[0].action));
            assert_eq!(
                evaluate_ip(&policy, &packet, None, Some(&application)).action,
                &Action::Block
            );
        }

        #[test]
        fn ipv6_decision_borrows_policy_not_receive_buffer() {
            let policy = Policy::new(
                vec![Rule {
                    destination: IpPrefix::new("2001:db8::".parse().unwrap(), 32),
                    domain: None,
                    application: None,
                    action: Action::Direct,
                }],
                Action::Block,
            );
            let decision = {
                let mut bytes = [0; 40];
                bytes[0] = 0x60;
                bytes[6] = 59;
                bytes[24..28].copy_from_slice(&[0x20, 1, 0x0d, 0xb8]);
                let packet = IpPacketRef::parse(&bytes).unwrap();
                evaluate_ip(&policy, &packet, None, None)
            };
            assert_eq!(decision.rule_index, Some(0));
            assert_eq!(decision.action, &Action::Direct);
        }
    }
}

#[cfg(any(feature = "https-tls-ring", feature = "https-tls-aws-lc"))]
mod https_client;

#[cfg(all(feature = "ip", feature = "transport"))]
mod packet {
    use ip_lattice::{IpPacketRef, PacketError, ipv6::ExtensionError};
    use transport_lattice::tcp::{SegmentError, TcpSegmentRef};
    use transport_lattice::udp::{DatagramError, UdpDatagramRef};

    /// Failure to obtain a complete TCP or UDP packet from an IP buffer.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum DecodeError {
        /// Invalid IP packet.
        Ip(PacketError),
        /// IP fragments require separate handling before transport decoding.
        Fragmented,
        /// Invalid IPv6 extension-header chain.
        Ipv6Extensions(ExtensionError),
        /// This IP protocol or IPv6 next header is not decoded here.
        UnsupportedProtocol(u8),
        /// Invalid TCP segment.
        Tcp(SegmentError),
        /// Invalid UDP datagram.
        Udp(DatagramError),
    }

    impl core::fmt::Display for DecodeError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            match self {
                Self::Ip(error) => core::fmt::Display::fmt(error, f),
                Self::Fragmented => f.write_str("IP packet requires fragment handling"),
                Self::Ipv6Extensions(error) => core::fmt::Display::fmt(error, f),
                Self::UnsupportedProtocol(number) => {
                    write!(f, "unsupported transport protocol or next header {number}")
                }
                Self::Tcp(error) => core::fmt::Display::fmt(error, f),
                Self::Udp(error) => core::fmt::Display::fmt(error, f),
            }
        }
    }

    impl std::error::Error for DecodeError {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            match self {
                Self::Ip(error) => Some(error),
                Self::Ipv6Extensions(error) => Some(error),
                Self::Tcp(error) => Some(error),
                Self::Udp(error) => Some(error),
                _ => None,
            }
        }
    }

    /// Borrowed transport header and application payload.
    #[derive(Debug)]
    pub enum TransportRef<'a> {
        /// A TCP segment.
        Tcp(TcpSegmentRef<'a>),
        /// A UDP datagram.
        Udp(UdpDatagramRef<'a>),
    }

    impl<'a> TransportRef<'a> {
        /// Source and destination ports.
        pub fn ports(&self) -> (u16, u16) {
            match self {
                Self::Tcp(segment) => (segment.source_port(), segment.destination_port()),
                Self::Udp(datagram) => (datagram.source_port(), datagram.destination_port()),
            }
        }

        /// Application bytes borrowed directly from the original IP buffer.
        pub fn payload(&self) -> &'a [u8] {
            match self {
                Self::Tcp(segment) => segment.payload(),
                Self::Udp(datagram) => datagram.payload(),
            }
        }
    }

    /// IP and transport views over the same original allocation.
    ///
    /// Structural decoding only: checksums, TCP state, IP reassembly and
    /// IPv6 option semantics are not evaluated.
    #[derive(Debug)]
    pub struct PacketRef<'a> {
        ip: IpPacketRef<'a>,
        transport: TransportRef<'a>,
    }

    impl<'a> PacketRef<'a> {
        /// Parses an IPv4 or IPv6 packet containing TCP or UDP.
        ///
        /// Traverses supported IPv6 extensions, rejects IP fragments
        /// and does not decode opaque or unknown upper-layer protocols.
        /// Bytes outside the declared IP or UDP length are excluded.
        pub fn parse(bytes: &'a [u8]) -> Result<Self, DecodeError> {
            let ip = IpPacketRef::parse(bytes).map_err(DecodeError::Ip)?;
            let (protocol, payload) = match &ip {
                IpPacketRef::V4(packet) => {
                    if packet.is_fragmented() {
                        return Err(DecodeError::Fragmented);
                    }
                    (packet.protocol(), packet.payload())
                }
                IpPacketRef::V6(packet) => {
                    let upper = packet.upper_layer().map_err(|error| match error {
                        ExtensionError::Fragmented => DecodeError::Fragmented,
                        other => DecodeError::Ipv6Extensions(other),
                    })?;
                    (upper.protocol(), upper.payload())
                }
            };
            let transport = match protocol {
                6 => TransportRef::Tcp(TcpSegmentRef::parse(payload).map_err(DecodeError::Tcp)?),
                17 => TransportRef::Udp(UdpDatagramRef::parse(payload).map_err(DecodeError::Udp)?),
                number => return Err(DecodeError::UnsupportedProtocol(number)),
            };
            Ok(Self { ip, transport })
        }

        /// Validated Internet-layer packet.
        pub fn ip(&self) -> &IpPacketRef<'a> {
            &self.ip
        }

        /// Validated transport-layer view.
        pub fn transport(&self) -> &TransportRef<'a> {
            &self.transport
        }

        /// Builds a borrowed policy input from the IP view and caller metadata.
        #[cfg(feature = "flow")]
        pub fn flow<'m>(
            &self,
            domain: Option<&'m str>,
            application: Option<&'m str>,
        ) -> flow_lattice::Flow<'m> {
            crate::policy::flow_from_ip(&self.ip, domain, application)
        }
    }

    /// Failure to decode an Ethernet frame carrying an IP packet.
    #[cfg(feature = "link")]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum EthernetDecodeError {
        /// Invalid Ethernet or VLAN encapsulation.
        Frame(link_lattice::ethernet::FrameError),
        /// The innermost EtherType is not IPv4 or IPv6.
        UnsupportedEtherType(link_lattice::ethernet::EtherType),
        /// The IP version disagrees with the innermost EtherType.
        VersionMismatch,
        /// Invalid or unsupported IP/transport packet.
        Packet(DecodeError),
    }

    #[cfg(feature = "link")]
    impl core::fmt::Display for EthernetDecodeError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            match self {
                Self::Frame(error) => core::fmt::Display::fmt(error, f),
                Self::UnsupportedEtherType(kind) => {
                    write!(f, "unsupported EtherType 0x{:04x}", kind.get())
                }
                Self::VersionMismatch => f.write_str("EtherType and IP version disagree"),
                Self::Packet(error) => core::fmt::Display::fmt(error, f),
            }
        }
    }

    #[cfg(feature = "link")]
    impl std::error::Error for EthernetDecodeError {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            match self {
                Self::Frame(error) => Some(error),
                Self::Packet(error) => Some(error),
                _ => None,
            }
        }
    }

    /// Ethernet, VLAN, IP and transport views over the same original buffer.
    #[cfg(feature = "link")]
    #[derive(Debug)]
    pub struct EthernetPacketRef<'a> {
        frame: link_lattice::ethernet::EthernetFrameRef<'a>,
        encapsulated: link_lattice::ethernet::EncapsulatedRef<'a>,
        packet: PacketRef<'a>,
    }

    #[cfg(feature = "link")]
    impl<'a> EthernetPacketRef<'a> {
        /// Decodes Ethernet II (with optional stacked VLAN tags), IP and
        /// TCP/UDP without allocating or copying payload bytes.
        pub fn parse(bytes: &'a [u8]) -> Result<Self, EthernetDecodeError> {
            use link_lattice::ethernet::{EtherType, EthernetFrameRef};

            let frame = EthernetFrameRef::parse(bytes).map_err(EthernetDecodeError::Frame)?;
            let encapsulated = frame.encapsulated().map_err(EthernetDecodeError::Frame)?;
            let expected = match encapsulated.ether_type() {
                EtherType::IPV4 => 4,
                EtherType::IPV6 => 6,
                kind => return Err(EthernetDecodeError::UnsupportedEtherType(kind)),
            };
            let payload = encapsulated.payload();
            if payload.first().is_some_and(|byte| byte >> 4 != expected) {
                return Err(EthernetDecodeError::VersionMismatch);
            }
            let packet = PacketRef::parse(payload).map_err(EthernetDecodeError::Packet)?;
            Ok(Self {
                frame,
                encapsulated,
                packet,
            })
        }

        /// The original Ethernet frame view.
        pub fn frame(&self) -> &link_lattice::ethernet::EthernetFrameRef<'a> {
            &self.frame
        }

        /// VLAN tags and the innermost Ethernet payload.
        pub fn encapsulated(&self) -> &link_lattice::ethernet::EncapsulatedRef<'a> {
            &self.encapsulated
        }

        /// The IP and transport packet, excluding Ethernet padding.
        pub fn packet(&self) -> &PacketRef<'a> {
            &self.packet
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[cfg(feature = "link")]
        #[test]
        fn ethernet_vlan_ip_udp_share_original_bytes() {
            let mut bytes = [0; 64];
            bytes[12..14].copy_from_slice(&0x8100u16.to_be_bytes());
            bytes[14..16].copy_from_slice(&42u16.to_be_bytes());
            bytes[16..18].copy_from_slice(&0x0800u16.to_be_bytes());
            bytes[18] = 0x45;
            bytes[21] = 32;
            bytes[27] = 17;
            bytes[38..40].copy_from_slice(&1234u16.to_be_bytes());
            bytes[40..42].copy_from_slice(&53u16.to_be_bytes());
            bytes[43] = 12;
            bytes[46..50].copy_from_slice(b"data");

            let view = EthernetPacketRef::parse(&bytes).unwrap();
            assert_eq!(view.encapsulated().tags().next().unwrap().id(), 42);
            assert_eq!(view.packet().ip().bytes().as_ptr(), bytes[18..].as_ptr());
            assert_eq!(view.packet().transport().ports(), (1234, 53));
            let payload = view.packet().transport().payload();
            assert_eq!(payload, b"data");
            assert_eq!(payload.as_ptr(), bytes[46..].as_ptr());

            bytes[16..18].copy_from_slice(&0x86ddu16.to_be_bytes());
            assert!(matches!(
                EthernetPacketRef::parse(&bytes),
                Err(EthernetDecodeError::VersionMismatch)
            ));
        }

        #[cfg(feature = "link")]
        #[test]
        fn ethernet_rejects_non_ip_and_truncated_vlan() {
            let mut bytes = [0; 14];
            bytes[12..14].copy_from_slice(&0x0806u16.to_be_bytes());
            assert!(matches!(
                EthernetPacketRef::parse(&bytes),
                Err(EthernetDecodeError::UnsupportedEtherType(_))
            ));
            bytes[12..14].copy_from_slice(&0x8100u16.to_be_bytes());
            assert!(matches!(
                EthernetPacketRef::parse(&bytes),
                Err(EthernetDecodeError::Frame(_))
            ));
        }

        #[cfg(feature = "flow")]
        #[test]
        fn packet_policy_input_uses_ip_destination() {
            let mut bytes = [0; 28];
            bytes[0] = 0x45;
            bytes[3] = 28;
            bytes[9] = 17;
            bytes[16..20].copy_from_slice(&[203, 0, 113, 7]);
            bytes[25] = 8;
            let packet = PacketRef::parse(&bytes).unwrap();
            let input = packet.flow(None, Some("client"));
            assert_eq!(input.destination, Some("203.0.113.7".parse().unwrap()));
            assert_eq!(input.application, Some("client"));
            assert_eq!(input.domain, None);
        }

        #[test]
        fn ipv4_udp_borrows_the_original_application_bytes() {
            let mut bytes = [0; 40];
            bytes[0] = 0x45;
            bytes[3] = 32;
            bytes[9] = 17;
            bytes[20..22].copy_from_slice(&1234u16.to_be_bytes());
            bytes[22..24].copy_from_slice(&53u16.to_be_bytes());
            bytes[25] = 12;
            bytes[28..32].copy_from_slice(b"data");
            let packet = PacketRef::parse(&bytes).unwrap();
            assert_eq!(packet.ip().bytes().as_ptr(), bytes.as_ptr());
            assert_eq!(packet.transport().ports(), (1234, 53));
            assert_eq!(packet.transport().payload(), b"data");
            assert_eq!(packet.transport().payload().as_ptr(), bytes[28..].as_ptr());
        }

        #[test]
        fn ipv6_tcp_borrows_payload_after_tcp_options() {
            let mut bytes = [0; 72];
            bytes[0] = 0x60;
            bytes[5] = 28;
            bytes[6] = 6;
            bytes[40..42].copy_from_slice(&1234u16.to_be_bytes());
            bytes[42..44].copy_from_slice(&443u16.to_be_bytes());
            bytes[52] = 0x60;
            bytes[64..68].copy_from_slice(b"data");
            let packet = PacketRef::parse(&bytes).unwrap();
            assert_eq!(packet.ip().bytes().as_ptr(), bytes.as_ptr());
            assert_eq!(packet.transport().ports(), (1234, 443));
            assert_eq!(packet.transport().payload(), b"data");
            assert_eq!(packet.transport().payload().as_ptr(), bytes[64..].as_ptr());
        }

        #[test]
        fn ipv6_udp_after_extensions_borrows_original_payload() {
            let mut bytes = [0; 72];
            bytes[0] = 0x60;
            bytes[5] = 28;
            bytes[6] = 0;
            bytes[40] = 60;
            bytes[48] = 17;
            bytes[56..58].copy_from_slice(&1234u16.to_be_bytes());
            bytes[58..60].copy_from_slice(&53u16.to_be_bytes());
            bytes[61] = 12;
            bytes[64..68].copy_from_slice(b"data");
            let packet = PacketRef::parse(&bytes).unwrap();
            assert_eq!(packet.transport().ports(), (1234, 53));
            assert_eq!(packet.transport().payload(), b"data");
            assert_eq!(packet.transport().payload().as_ptr(), bytes[64..].as_ptr());

            bytes[49] = 3;
            assert!(matches!(
                PacketRef::parse(&bytes),
                Err(DecodeError::Ipv6Extensions(ExtensionError::Truncated))
            ));
        }

        #[test]
        fn rejects_fragments_extensions_and_truncated_transport() {
            let mut v4 = [0; 20];
            v4[0] = 0x45;
            v4[3] = 20;
            v4[9] = 17;
            v4[6] = 0x20;
            assert!(matches!(
                PacketRef::parse(&v4),
                Err(DecodeError::Fragmented)
            ));
            v4[6] = 0;
            assert!(matches!(
                PacketRef::parse(&v4),
                Err(DecodeError::Udp(DatagramError::Truncated))
            ));
            let mut v6 = [0; 48];
            v6[0] = 0x60;
            v6[5] = 8;
            v6[6] = 44;
            assert!(matches!(
                PacketRef::parse(&v6),
                Err(DecodeError::Fragmented)
            ));
        }
    }
}

#[cfg(feature = "tunnel-pmtu")]
mod tunnel_path;

#[cfg(feature = "tunnel-ndp")]
mod ipv6_ingress;
