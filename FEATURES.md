# SDK features, extensions, and backends

The SDK starts with no features. A base feature opens the corresponding
public module. A protocol extension or named backend enables only the code
it needs and its own module, not unrelated lower-layer SDK modules. For
example, `http1` is enough for the HTTP/1.1 client API; add `transport` only
to import `sdk_lattice::network::transport` directly.

| SDK area | Base and public API | Extensions and backend choices | Limits |
| --- | --- | --- | --- |
| Async | `runtime` → `runtime` | `native-async`, `runtime-test-support`, `runtime-materia-pool` | Native readiness and explicit worker pool on Linux, Windows and macOS; test support is not a backend. |
| Link | `link` → `network::link` | None | Ethernet models and codecs, not packet capture. |
| IP | `ip` → `network::ip` | None | IPv4/IPv6 packet views, not a socket provider. |
| Transport | `transport` → `network::transport` | `transport-native` | Native TCP/UDP providers on Linux, Windows and macOS. |
| Net | `net` → `network::net` | `net-async` | The target selects the OS implementation. Selecting the feature performs no OS mutation. |
| Tunnel | `tunnel` → `network::tunnel` | `tunnel-ethernet`, `tunnel-pmtu`, `tunnel-ndp` | `tunnel-pmtu` tracks Path MTU for a paired raw packet path; `tunnel-ndp` tracks IPv6 neighbor and route state on one Ethernet/VLAN ingress. Neither changes OS routes. Native Linux TUN/TAP, macOS utun and feth/BPF, Windows Wintun TUN with a trusted DLL supplied by the caller. Windows TAP is not available. |
| TLS | `tls` → `protocols::tls` | `tls-ring`, `tls-aws-lc` | Both can compile together; choose the provider on config creation. No implicit global provider or system trust store. |
| HTTP | `http` → `protocols::http` | `http1`, `http2`, `http2-server`, `http3-wire`, `http3`, `http-hpack`, `https`, `https-tls-ring`, `https-tls-aws-lc` | HTTP/2 client and optional server support one request per connection; named HTTPS constructors are HTTP/1.1. HPACK also works independently. `http3-wire` exposes framing, SETTINGS, static QPACK and message decoding. `http3` adds a one-shot client over an explicit QUIC provider. Neither opens the QUIC facade or supplies a production native endpoint. |
| DNS | `dns` → `protocols::dns` | Lattice integration: `dns-lattice-transport`, `dns-native-transport`, `dns-lattice-tls`, `dns-lattice-http`, `dns-lattice-http2`, `dns-lattice-http3`, `dns-lattice-doq`, `dns-lattice-tls-ring`, `dns-lattice-tls-aws-lc`. Validation: `dnssec-sha2`, `dnssec-ring`, `dnssec-validation`. | `dns-lattice-http` provides native HTTP/1.1 DoH. `dns-lattice-http2` enables DoH/2 GET and POST with mandatory h2 ALPN, without opening the SDK HTTP facade. The native client/default listener remain one-shot; `protocols::dns::server::RequestHandler::serve_transport_doh_http2_sequential_until` opts into several replies per connection with one I/O deadline. Native TCP and DoT servers bound query resolution separately from reads and writes. UDP may borrow a caller-owned Materia slab via `DatagramBackend::with_buffer_pool`; `memory-native` exposes the allocator only on request. `dns-lattice-doq` provides client and server exchanges over caller-supplied QUIC without opening the SDK QUIC facade. `dns-lattice-http3` provides a DoH/3 GET/POST client adapter over a caller-supplied QUIC endpoint without opening the SDK HTTP or QUIC facade. No native endpoint or default crypto provider is selected; native DoQ and DoH/3 still need a QUIC engine. Legacy external-runtime adapters are not exposed. |
| QUIC | `quic` → `protocols::quic` | `quic-tls-ring`, `quic-tls-aws-lc` | The portable model includes sent-packet tracking, RTT estimates and loss/PTO deadlines. Select a packet-protection provider without opening the SDK TLS facade; no production QUIC endpoint. |
| Flow | `flow` → `policy::flow` | None | Compiles and evaluates rules; no OS actions. |

## Platform selection

Select exactly the platform needed for your build alongside the desired
capabilities, for example `features = ["http1", "linux"]` or
`features = ["net", "windows"]`. The selectors `linux`, `windows` and
`macos` weakly forward the same feature to each enabled Lattice dependency
(`dependency?/platform`). They never open a public SDK module or activate
an otherwise unused dependency. Each library forwards the selection to
its own runtime or transport dependencies; no per-component OS flags
are needed at the application boundary.

Native Async and Transport backends are available on Linux (epoll),
Windows (WSAPoll) and macOS (kqueue). The selected target controls
which system backend is built. No third-party executor is required.
Net uses target-specific backends on the three OSes. Linux and macOS Tunnel select
their native providers automatically. Use `features = ["tunnel", "runtime", "linux"]`
and `Tunnel::with_reactor(runtime.handle().reactor().clone())` to compose
it with an application-owned runtime (use `macos` on macOS). Darwin accepts
automatically named TUN devices and initial MTU; TAP is not yet available.
On Windows use the native provider with an absolute trusted Wintun DLL path and an application-owned reactor. TLS crypto providers remain explicit. Link, IP and Flow
are portable and accept the platform selectors without changing behavior.
Existing native feature names remain available for explicit use.

## Choosing an HTTPS backend

- `https`: use your own handshake implementation (no selected crypto).
- `https-tls-ring`: `protocols::http::https::ring` constructs a Ring client.
- `https-tls-aws-lc`: `protocols::http::https::aws_lc` constructs an AWS-LC client.

Each constructor takes a caller-provided TCP connector and deadline clock.
It verifies the supplied peer name against the supplied DER trust anchors and
offers HTTP/1.1 ALPN. There is no automatic trust-store loading, plaintext
fallback or global provider selection. Enable `tls-ring` or `tls-aws-lc`
separately only if you want to use the TLS facade directly. Enable
`runtime` and `transport` separately to work with those lower-layer APIs.

## Adding an extension or backend

1. Put shared semantics and codecs in the owning protocol crate. Add a
   backend only at the existing I/O or crypto contract; the SDK composes it.
2. Name a single component option `<component>-<option>`, and a named
   cross-layer profile `<capability>-<backend-kind>-<backend>` when it offers
   a usable entry point. Do not add a flag for an unimplemented capability.
3. Use a scoped module or constructor. Backend selection must be explicit
   when multiple implementations are built; a Cargo feature should never
   silently override another provider. Test each profile independently.
4. Use Async Lattice for I/O. All public SDK features must compose without external async runtimes. Check the minimal build,
   the individual extension, the named composition, and that unrelated
   facade paths still fail to import. Mark target support explicitly.

## Runtime policy and first-release gate

Async Lattice is the only supported Lattice runtime. No Tokio or async-io
integration is part of the target architecture, including tests, examples,
benchmarks and transitive dependencies. Use caller-owned Async Lattice
reactors, clocks and tasks. A synchronous system provider is allowed only
for explicitly synchronous operations; it must not masquerade as native
async I/O. SDK CI rejects external runtimes across all public features,
including build and SDK development dependency edges. Remaining legacy
code in the owning DNS and Tunnel libraries must be migrated and removed
before the first Lattice SDK release; hiding its flags in the SDK is not
sufficient for this gate. No compatibility requirement applies to those
retired runtime APIs.

The Windows stable CI profile also exercises a real Wintun adapter on an
SDK-owned native worker: cancelled reads are rearmed with the same reactor,
and MTU mutation preserves the interface identity. The driver is downloaded
from the official distribution for the privileged test, not bundled in SDK.

## Capability composition

`memory` exposes the canonical Materia facade; `memory-native` selects its
native storage backend and `memory-runtime-dispatch` also enables runtime
CPU detection. `memory-aligned-pool` opts into bounded, aligned leases.
`memory-sharded-pool` explicitly enables Materia sharded pools.
`tunnel-ethernet` explicitly forwards the Tunnel Ethernet extension.
With `transport-native`, pass a lease to `UdpSocket::recv_from_owned`
to receive directly into it. Leases and their shared slices keep the slot
checked out until the last view is dropped. The pool is not enabled by
`transport-native` or `capabilities`.
`capabilities` exposes the four domain contracts (memory,
Async, Net, Tunnel), without selecting optional native backends. The
`capability` module is always available, but provider variants exist only
for explicitly enabled public domains. Native Async requires `native-async`
or its existing explicit runtime and target selection.
