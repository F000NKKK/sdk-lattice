# SDK Lattice architecture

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
Git revisions must remain coherent across the dependency graph so that
identical domain types retain their identity.

Packet adapters combine borrowed Ethernet/VLAN, IP and TCP/UDP views;
policy adapters borrow metadata from the application. This is structural
decoding, not checksum validation or IP reassembly. Materia is the planned
shared memory foundation; the end-to-end migration remains incomplete.

See [FEATURES.md](FEATURES.md) for feature selection and [RULES.md](RULES.md)
for engineering policy.
