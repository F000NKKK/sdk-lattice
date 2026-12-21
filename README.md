<div align="center">

<a id="top"></a>

# 🧩 SDK Lattice

### One application-facing facade for the Lattice networking stack

[![CI](https://github.com/F000NKKK/sdk-lattice/actions/workflows/ci.yml/badge.svg)](https://github.com/F000NKKK/sdk-lattice/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![MSRV](https://img.shields.io/badge/MSRV-1.100-lightgrey.svg)](Cargo.toml)

🇺🇸 **English** | 🇷🇺 [Русский](README.ru.md)

[Architecture](ARCHITECTURE.md) • [Source](crates/) • [Development](#-development)

</div>

---

## 📖 Overview

The application-facing facade for the Lattice networking stack: one dependency for native asynchronous I/O, link and IP packets, transport, TLS, QUIC, HTTP, DNS, OS network management, tunnels and flow policy.

## Status

One SDK dependency exposes Async, Transport, TLS, HTTP, Net, Tunnel, DNS,
Flow, Link, IP and QUIC Lattice.
The development workspace requires Rust 1.100 or newer.

The workspace pins published Mem Materia 0.5.0, Async Lattice 0.5.0,
Cap Potentia Core 0.1.0 and Link Lattice 0.1.0 from crates.io.
Other components remain pinned to coordinated Git revisions. Link provides
frame codecs and models; tunnel device I/O belongs to Tunnel Lattice.

## API layout

- `sdk_lattice::protocols`: `http`, `dns`, `tls`, `quic`.
- `sdk_lattice::network`: `link`, `ip`, `transport`, `net`, `tunnel`.
- `sdk_lattice::runtime`: async I/O and runtime utilities.
- `sdk_lattice::policy::flow`: traffic policies and snapshots.

Each module appears only with its feature. For example,
`features = ["http"]` exposes `sdk_lattice::protocols::http`
without exposing the lower-layer modules.

## Platform selection

Use `features = ["http1", "linux"]` (or `windows`, `macos`) to forward the
platform choice through the selected components without exposing lower-layer
SDK modules. Native Async and Transport implementations exist on Linux, Windows and macOS. See [platform selection](FEATURES.md#platform-selection).

To run native tasks on multiple threads, enable `native-async` and construct
`sdk_lattice::runtime::native::ThreadPool` with a nonzero worker count.
With `transport-native`, construct a Transport provider using the selected
worker's reactor, and use that worker's handle for related socket futures.

## Feature groups

| Feature | Exposes |
| --- | --- |
| `runtime` | Portable Async Lattice I/O traits, tasks and timers |
| `runtime-test-support` | Async Lattice utilities for deterministic tests |
| `runtime-materia-pool` | Optional Async Lattice integration with the Materia pool |
| `native-async` | Native reactor and explicit worker pool |
| `transport` | Canonical transport types, codecs and provider traits |
| `transport-native` | Native Transport Lattice provider on the selected OS |
| `http` | HTTP messages and contracts, without a protocol engine |
| `http1` | Explicit one-shot HTTP/1.1 provider; enables the `http` API |
| `http2` | HTTP/2 one-shot client, frames, settings, flow control, stream state and HPACK |
| `http2-server` | HTTP/2 server: one exchange on an accepted stream |
| `http3-wire` | HTTP/3 frames, initial SETTINGS and static QPACK; does not open the QUIC facade |
| `http3` | One-shot HTTP/3 client over an explicit QUIC provider; no native endpoint or public QUIC facade is enabled. |
| `http-hpack` | Standalone HPACK codecs without selecting HTTP/2 |
| `tls` | TLS handshake and session contracts, without a TLS engine |
| `tls-ring` / `tls-aws-lc` | Explicit Rustls crypto provider options |
| `https` | HTTP/1.1 TLS provider over an explicitly supplied handshake |
| `https-tls-ring` / `https-tls-aws-lc` | Named HTTPS constructors with explicit trust, without exposing TLS facade |
| `net` | OS network inspection, configuration and synchronous monitoring |
| `net-async` | Net Lattice asynchronous monitoring; enables `net` |
| `tunnel` | Tunnel contracts and device models, no backend |
| `tunnel-pmtu` | Path MTU over explicitly paired raw packet providers |
| `tunnel-ndp` | Userspace IPv6 neighbor and route updates on one Ethernet/VLAN ingress |
| `dns` | DNS models and resolver/server contracts without selecting a runtime |
| `dns-lattice-transport` / `dns-native-transport` | Shared and native Transport Lattice providers |
| `dns-lattice-tls` | DNS over caller-supplied TLS Lattice handshake |
| `dns-lattice-http` | DNS-over-HTTPS POST over the shared HTTP Lattice client, without Tokio |
| `dns-lattice-http2` | DoH/2 client and listener (GET and POST), with mandatory h2 ALPN and no public HTTP facade; opt-in bounded sequential listener |
| `dns-lattice-http3` | DoH/3 GET and POST over a caller-supplied QUIC endpoint, without opening HTTP or QUIC facades |
| `dns-lattice-doq` | DNS-over-QUIC over a caller-supplied QUIC provider, without exposing the SDK QUIC facade |
| `dnssec-sha2` / `dnssec-ring` / `dnssec-validation` | Independent DNSSEC support options |
| `flow` | Compile and evaluate policies; publish immutable snapshots without OS changes |
| `link` | Ethernet frame views and link-layer types |
| `ip` | IPv4 and IPv6 packet views and address types |
| `quic` | QUIC identifiers, header and frame decoding, and provider contracts; no protocol engine |
| `quic-tls-ring`, `quic-tls-aws-lc` | QUIC packet protection through Ring or AWS-LC, without exposing the TLS facade |

For a bounded UDP wire pool, construct `memory::native::SlabPool` with `memory-native` and pass it to `protocols::dns::upstream::DatagramBackend::with_buffer_pool`. One lease covers send, receive and EDNS retry and is returned before TCP fallback. Pool exhaustion fails before opening a socket.

Native DoH keeps TLS certificate/identity errors distinct from transport errors, without requiring the public HTTP or runtime facade.

With `https`, supply a TLS backend configured to verify the peer identity
and trust roots. The SDK does not select a backend, load roots, or fall back
to plaintext when the handshake fails.

Selecting `http` brings Async, Transport, IP and Link Lattice into the
build without exporting those modules from the SDK. Use explicit
`runtime`, `transport`, `ip` or `link` to access their APIs. Likewise,
`https` uses TLS internally but only `tls` (or its explicit provider
features) opens the TLS facade.

No feature is enabled by default. All SDK feature combinations must exclude
external asynchronous runtimes from the normal dependency graph. The SDK preserves lower-layer type
identity and does not choose an executor, open connections, or start a
task by itself. The HTTP/1 backend comes from HTTP Lattice and can be
swapped at the provider boundary. This revision uses the native bounded
HTTP Lattice codec. That path does not require Hyper, Tokio, or async-io;
the SDK does not expose external runtime adapters. The native Async and Transport providers are available on all three supported operating systems. Net uses the selected OS backend; enabling the
feature does not open or modify anything until the application requests it.

With `tunnel`, platform selectors expose native Linux TUN/TAP, macOS utun and feth/BPF, and Windows Wintun TUN. Windows TAP is not available.
For Wintun the application explicitly supplies an absolute path to a trusted DLL.
With `tunnel-pmtu`, `network::tunnel_path::TunnelPath` composes an IP Path MTU
tracker and explicitly paired packet source/sink for a single resolved path.
It records full successful writes only and limits the next matching send.
Receive always returns the original owner, including a Packet Too Big message.
Use a sink that represents egress for that path: writing into a host TUN
only injects a packet into the host and is not proof of network egress.
Route changes need a new tracker; this feature never changes OS routes.

With `tunnel-ndp`, `network::ipv6_ingress::EthernetIpv6Ingress` borrows caller
leases for one Ethernet interface and exact VLAN stack. The caller authorizes
the frame source MAC and IPv6 source address. Accepted advertisements update
the configured leases before the original frame owner is returned; they never
modify the OS network configuration. Scheduling neighbor probes remains with
the caller.

No third-party tunnel backend or runtime is selectable through SDK features.

DNS options use the shared Transport, TLS and HTTP Lattice providers.
Choose `dns-lattice-tls-ring` or `dns-lattice-tls-aws-lc` for an explicit
Rustls backend. The native DNS transport uses cross-platform Transport Lattice.
With `dns-lattice-doq`, supply a QUIC provider that authenticates TLS 1.3
with ALPN `doq` and disables early data. The SDK exposes
`LatticeDoqBackend`, `resolve_lattice_doq_on_connection`, and the server's
`RequestHandler::serve_lattice_doq_exchange` through `protocols::dns`.
Enable `quic` separately to access the QUIC facade. This profile does not
supply a native endpoint or connection pool; native DoQ and DoH/3 still
need a QUIC engine. Legacy DNS and Tunnel adapters
are not exposed through the SDK.

See [Feature and backend selection](FEATURES.md) for all components and extension rules.

## Packet and policy integration

With `ip,transport`, `network::packet::PacketRef` decodes borrowed IP and TCP/UDP views. Add `link` for Ethernet/VLAN encapsulation and `flow` for policy metadata. The `policy::flow_from_ip` and `policy::evaluate_ip` helpers require `ip,flow` and do not require transport decoding. These are structural views; checksum verification and reassembly are not implied. With `memory-aligned-pool,transport-native`, native UDP can receive directly into a bounded Materia lease via `UdpSocket::recv_from_owned`. This is opt-in; borrowing a reusable slice remains supported.

## The Lattice ecosystem

Net Lattice and DNS Lattice have stable 1.x releases; Tunnel Lattice has
published pre-1.0 releases. Flow Lattice is in active development; this SDK facade is experimental. See each repository for its current release and development status.

| Crate | Purpose |
| --- | --- |
| [async-lattice](https://github.com/F000NKKK/async-lattice) | Async primitives and native readiness |
| [link-lattice](https://github.com/F000NKKK/link-lattice) | Link-layer frames and MAC models |
| [ip-lattice](https://github.com/F000NKKK/ip-lattice) | IP packet codecs and addressing |
| [transport-lattice](https://github.com/F000NKKK/transport-lattice) | Socket providers and transport protocols |
| [tls-lattice](https://github.com/F000NKKK/tls-lattice) | Secure session contracts |
| [quic-lattice](https://github.com/F000NKKK/quic-lattice) | QUIC wire model and provider contracts |
| [http-lattice](https://github.com/F000NKKK/http-lattice) | HTTP engines and models |
| [net-lattice](https://github.com/F000NKKK/net-lattice) | OS networking inspection and configuration (routes, DNS, interfaces) |
| [tunnel-lattice](https://github.com/F000NKKK/tunnel-lattice) | TUN/TAP tunnel interfaces |
| [dns-lattice](https://github.com/F000NKKK/dns-lattice) | Programmable DNS control plane |
| [flow-lattice](https://github.com/F000NKKK/flow-lattice) | Policy compiler: rules -> platform-neutral network plans |
| [sdk-lattice](https://github.com/F000NKKK/sdk-lattice) | Application-facing SDK composing the crates above |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Feedback on scope and API direction is
the most valuable contribution at this stage.

## License

Licensed under the [Mozilla Public License 2.0](LICENSE).

## 🛠️ Development

```sh
cargo check --workspace
cargo test --workspace
```

See the architecture and repository CI for the supported feature matrix.
