# SDK Lattice architecture

[Русский](ARCHITECTURE.ru.md)

SDK Lattice is the application-facing composition root of the networking
ecosystem. It re-exports canonical provider and domain types rather than
redefining them. The facade does not select an executor implicitly, open
connections, start tasks, or configure the host by itself.

| Module | Responsibility |
|---|---|
| runtime | Async Lattice scheduling and I/O |
| network | Link, IP, Transport, Net, Tunnel |
| protocols | TLS, QUIC, HTTP, DNS |
| policy | Flow policy compilation and snapshots |

Features control which modules are exposed. A transitive implementation
dependency must not automatically open an unrelated facade module. Shared
registry versions and Git revisions must remain coherent across the dependency graph so that
identical domain types retain their identity.

Packet adapters combine borrowed Ethernet/VLAN, IP and TCP/UDP views;
policy adapters borrow metadata from the application. This is structural
decoding, not checksum validation or IP reassembly. Materia is the planned
shared memory foundation; the end-to-end migration remains incomplete.

See [FEATURES.md](FEATURES.md) for feature selection and [RULES.md](RULES.md)
for engineering policy.

## Crate partition and feature contracts

The single SDK crate is intentional. Protocol models, codecs, provider
ports and implementations have independent owners already. Keep adapters
and constructors as cohesive modules; extract a crate only for demonstrated
independent reuse or a real dependency/isolation boundary. Do not introduce
SDK core/model/platform/backend crates merely for symmetry.

The default feature set is empty. Base features open public modules;
extensions activate required dependencies without opening unrelated modules.
Platform selectors weakly forward only to enabled dependencies. Explicit
backend constructors must not choose a global crypto provider, load trust
roots implicitly or fall back to plaintext.

## Ownership contracts

- PacketRef borrows IP and TCP/UDP views from the original allocation.
  Transport decoding rejects IP fragments; classification by destination
  does not require transport reassembly.
- flow_from_ip copies the small destination address value and borrows
  caller-supplied domain/application metadata. evaluate_ip returns a decision
  tied to the policy lifetime, not the receive buffer or metadata lifetime.
- Named HTTPS constructors take ownership of connector and clock and build
  a configured client using explicit peer identity and DER trust anchors.
  Configuration can allocate; construction starts no network I/O.
- Borrow for inspection and preserve lower-layer views. Consume providers
  and leases only when transferring ownership. Never flatten segmented
  data or clone a lease merely to cross the SDK boundary.

## Verification

Check minimal builds, isolated feature profiles, public module visibility,
canonical dependency identity and absence of external async runtimes per CI.
Exercise native integrations on the actual target OS. Coordinate revision
pins including integration and benchmark crates before release. This
architecture describes the development workspace, not a release guarantee.

## Executable declaration boundaries

The independent architecture CI job runs [tools/check_architecture.py](tools/check_architecture.py)
at the workspace MSRV. It verifies the single facade crate, the twelve optional
workspace dependencies with disabled defaults, exact registry releases for
Async, Materia, Link and Cap Potentia Core, canonical Git revision pins for the other components, and
the declared feature graph. Platform selectors are weak edges;
implementation dependencies must not select unrelated SDK modules. New crates,
feature edges or source overrides require architecture review. Revision hashes
may change through coordinated updates; this checker does not prove that the
resolved transitive graph has one identity for each shared type.

Run from the workspace root with Cargo and Python 3.11 or newer:

```sh
python3 tools/check_architecture.py --self-test
python3 tools/check_architecture.py
```

The existing resolved-graph and compile-visibility probes remain necessary:
`tools/check_feature_forwarding.py` and `tools/check_facade_visibility.py`.
The declaration check does not replace them or native integration tests.

## Capability composition

Each provider's domain type remains canonical. The capability module
re-exports the original flags and provider traits for memory, Async, Net
and Tunnel when their public features are enabled. A borrowed Providers
value routes tagged queries to exactly the selected provider. Missing
providers return None/false, even for empty requests. No global capability
union, raw bit casts, automatic OS connection, allocations or background
threads. Query adapters can wrap facade methods that do not implement a
provider trait directly. The capabilities convenience feature exposes all
four contracts, not native hardware detection or network connections.
The workspace uses exact published Materia and Async 0.5.0 releases,
Link 0.1.0 and Cap Potentia Core 0.1.0. Link owns frame codecs and models;
Tunnel owns tunnel device I/O. The all-feature resolved package identity gate checks every
foundation crate's version and crates.io source, not only its displayed name.
It rejects missing providers, duplicate identities and unreviewed family
members. Run it with `python3 tools/check_architecture.py --resolved`.

The capability migration pins Net, Tunnel, Transport, TLS, HTTP, DNS and
QUIC to coordinated dependency-only revisions. The resolved graph gate
also requires a single registry identity for each Async, Materia and Link
family member and Cap Potentia Core.
No high-level protocol algorithms or provider interfaces are changed.
