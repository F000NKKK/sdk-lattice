//! Application-facing Lattice SDK, organized by networking layer.
//!
//! Features select public modules explicitly. Lower-layer dependencies may
//! still be used internally without exposing their APIs through this facade.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Async primitives and optionally native Linux/macOS readiness.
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

    /// Operating-system network inspection, configuration and monitoring.
    #[cfg(feature = "net")]
    pub use net_lattice as net;

    /// Tunnel devices, packet I/O and independently selected backends.
    #[cfg(feature = "tunnel")]
    pub use tunnel_lattice as tunnel;
}

/// Rule compilation and policy queries.
#[cfg(feature = "flow")]
pub mod policy {
    /// Runtime-independent policy compilation, matching and immutable snapshots.
    pub use flow_lattice as flow;
}

#[cfg(any(feature = "https-tls-ring", feature = "https-tls-aws-lc"))]
mod https_client;
