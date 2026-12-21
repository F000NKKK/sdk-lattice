# SDK Lattice

Application-facing facade for Async, Transport, TLS, HTTP, Net, Tunnel, DNS, Flow, Link and IP Lattice, without
duplicate types or an implicit runtime. Enable `runtime` or `native-async`
for Async Lattice; select `linux`, `windows` or `macos` to activate the matching
backend throughout enabled components; use `transport` for socket-provider contracts, `http` for
HTTP models and contracts, and `http1` to opt into the HTTP/1 backend.
Use `tls` for backend-neutral session contracts or `https` for the HTTP/1
provider with an application-supplied TLS handshake.
Use `net` for operating-system networking or `net-async` for asynchronous
change notifications.
Use `tunnel` for device contracts and add an OS selector for its native
provider. External async runtimes are not exposed. Use `dns` for the canonical DNS facade, and opt into provider or DNSSEC
features independently. `dns-lattice-http3` exposes the DoH/3 GET/POST
client adapter over a caller-supplied QUIC endpoint; it does not select a
production endpoint or open the SDK HTTP and QUIC facades. Use `flow` for policy evaluation and versioned
snapshots without OS changes. Use `link` and `ip` for their canonical packet
views. No SDK features are enabled by default.

Use `sdk_lattice::protocols`, `sdk_lattice::network`,
`sdk_lattice::runtime`, or `sdk_lattice::policy` with the corresponding
feature. Implicit dependencies do not expose additional SDK modules.
