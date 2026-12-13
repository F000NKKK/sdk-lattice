# SDK Lattice

The application-facing facade for the Lattice networking framework: one dependency for native asynchronous I/O, link and IP packets, transport, TLS, QUIC, HTTP, DNS, OS network management, tunnels and flow policy.

## Status

**Bootstrap stage.** This repository currently contains repository workflow,
policies, and packaging scaffolding ported from
[net-lattice](https://github.com/F000NKKK/net-lattice), the first crate in the
Lattice networking ecosystem. The `0.1.0` crate is a placeholder: no SDK
implementation or functional public API has landed yet.

The development workspace requires Rust 1.100 or newer.

## Framework contract

The intended application dependency is `sdk-lattice`. Its feature groups
will select protocol layers and native providers, rather than force every
application to declare the underlying crates separately. Individual Lattice
crates remain independently usable. All exposed types must retain canonical
type identity: no wrapper or conversion layer just for the SDK.

The facade will use Async Lattice for readiness, scheduling and timers.
Native platform providers are replaceable through shared traits. Crypto
uses verified backends; there is no requirement for applications to declare
a separate async runtime or protocol implementation. This is the intended
architecture, not a currently available SDK API. The coordinated release
will remove legacy duplication rather than preserve obsolete compatibility
facades.

## The Lattice ecosystem

Net Lattice and DNS Lattice have stable 1.x releases; Tunnel Lattice has
published pre-1.0 releases. Flow Lattice and SDK Lattice remain bootstrap
projects. See each repository for its current release and development status.

| Crate | Purpose |
| --- | --- |
| [async-lattice](https://github.com/F000NKKK/async-lattice) | Async primitives and native readiness |
| [link-lattice](https://github.com/F000NKKK/link-lattice) | Link-layer frames and MAC models |
| [ip-lattice](https://github.com/F000NKKK/ip-lattice) | IP packet codecs and addressing |
| [transport-lattice](https://github.com/F000NKKK/transport-lattice) | Socket providers and transport protocols |
| [tls-lattice](https://github.com/F000NKKK/tls-lattice) | Secure session contracts |
| [quic-lattice](https://github.com/F000NKKK/quic-lattice) | QUIC engines |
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
