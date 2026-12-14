# SDK Lattice project index

Single application-facing facade for Async, Transport, TLS, HTTP, Net, Tunnel, DNS, Flow, Link and IP Lattice.
The public feature groups and their limitations are documented in the
[README](README.md). Additional networking layers remain planned.

## Workspace map

```text
sdk-lattice/
├── crates/
│   └── sdk-lattice/                Optional runtime, transport, TLS, HTTP, Net, Tunnel, DNS, Flow, Link and IP facade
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

The SDK is experimental. The first slice implements no protocol itself and
does not yet re-export all Lattice layers.

## Useful commands

```text
cargo fmt --all -- --check
cargo test --workspace --features net-async,https,tunnel-tun-rs
cargo clippy --workspace --all-targets --features net-async,https,tunnel-tun-rs -- -D warnings
cargo doc --workspace --features net-async,https,tunnel-tun-rs --no-deps
git diff --check
```
