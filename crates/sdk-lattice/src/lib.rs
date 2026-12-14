//! Application-facing Lattice facade. Feature groups re-export canonical
//! lower-layer APIs instead of wrapping or duplicating their types.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Async primitives and optionally native Linux/macOS readiness.
#[cfg(feature = "runtime")]
pub use async_lattice as runtime;

/// HTTP types and provider contracts; the HTTP/1 engine is opt-in.
#[cfg(feature = "http")]
pub use http_lattice as http;

/// Transport types, wire codecs and replaceable socket provider contracts.
#[cfg(feature = "transport")]
pub use transport_lattice as transport;

/// TLS session metadata and provider contracts, without a selected TLS engine.
#[cfg(feature = "tls")]
pub use tls_lattice as tls;

/// Operating-system network inspection, configuration and monitoring.
#[cfg(feature = "net")]
pub use net_lattice as net;

/// Tunnel devices, packet I/O and independently selected backends.
#[cfg(feature = "tunnel")]
pub use tunnel_lattice as tunnel;

/// DNS protocols, resolver and server contracts; runtime integrations are opt-in.
#[cfg(feature = "dns")]
pub use dns_lattice as dns;

/// Runtime-independent policy compilation, matching and immutable snapshots.
#[cfg(feature = "flow")]
pub use flow_lattice as flow;

/// Canonical Internet-layer models and borrowed IPv4 and IPv6 packet views.
#[cfg(feature = "ip")]
pub use ip_lattice as ip;

/// Canonical link-layer models and Ethernet frame views.
#[cfg(feature = "link")]
pub use link_lattice as link;

/// Runtime-independent QUIC models and replaceable endpoint/stream contracts.
#[cfg(feature = "quic")]
pub use quic_lattice as quic;
