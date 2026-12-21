# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

- Compose the published Async Lattice and Mem Materia 0.2.0 foundations.
  Verify the exact version and crates.io source of every resolved foundation
  package in the all-feature SDK graph.

- Native DNS shares one timeout budget across UDP, an EDNS retry and TCP fallback.
- Expose provider-injected DoQ client and server exchanges with the
  `dns-lattice-doq` feature, without enabling the public QUIC facade.
- Forward `dns-lattice-http3` to the provider-injected DoH/3 client adapter
  without opening the SDK HTTP or QUIC facade. Check its private dependency
  graph across platforms and review the PMTU/NDP composition feature contracts.

## [0.1.0]

- Initial placeholder release; the SDK is not implemented yet.
- Raise the minimum supported Rust version to 1.100 and test it in CI.
- Repository bootstrap: workflow, policies, and packaging scaffolding.
