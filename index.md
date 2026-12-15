# SDK Lattice project index

Single application-facing facade for Async, Transport, TLS, HTTP, Net, Tunnel, DNS, Flow, Link, IP and QUIC Lattice.
The public feature groups and their limitations are documented in the
[README](README.md). Additional networking layers remain planned.

See [ARCHITECTURE.md](ARCHITECTURE.md) / [ARCHITECTURE.ru.md](ARCHITECTURE.ru.md)
and [RULES.md](RULES.md) for boundaries and ownership rules.

## Workspace map

```text
sdk-lattice/
├── crates/
│   └── sdk-lattice/                Optional runtime, transport, TLS, HTTP, Net, Tunnel, DNS, Flow, Link, IP and QUIC facade
├── .ai/<task-name>/            Ignored task plans, audits, and ADRs
├── .github/workflows/          CI
├── .codex/                     Reusable Codex rules, roles, and templates
├── README.md                   English user documentation
├── README.ru.md                Russian user documentation
├── CHANGELOG.md                Release history
├── SECURITY.md                 Vulnerability reporting policy
├── SUPPORT.md                  Support and project status
├── CONTRIBUTING.md             Contribution workflow
├── AGENTS.md                   Repository agent entry point
└── index.md                    This project map
```

## Lattice ecosystem

SDK Lattice is one crate in the Lattice networking ecosystem:

```text
net-lattice      OS networking inspection/configuration (routes, DNS, interfaces)
tunnel-lattice   TUN/TAP tunnel interfaces
dns-lattice      Programmable DNS control plane
flow-lattice     Policy compiler: rules -> platform-neutral network plans
sdk-lattice      Application-facing SDK composing the crates above
```

The SDK depends on the individual facades, never the reverse.
It preserves their canonical types and keeps engines behind features.

## Current status

The SDK is experimental. It exposes the eleven component facades through
explicit features and adds cross-component borrowed packet/policy adapters and
named HTTPS constructors. It does not own protocol engines.

## Useful commands

```text
python3 tools/check_architecture.py --self-test
python3 tools/check_architecture.py
python3 tools/check_architecture.py --resolved
cargo fmt --all -- --check
cargo test --workspace --features net-async,https,tunnel
cargo clippy --workspace --all-targets --features net-async,https,tunnel -- -D warnings
cargo doc --workspace --features net-async,https,tunnel --no-deps
git diff --check
```
