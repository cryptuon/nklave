# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Backup, restore and disaster-recovery runbook for signer state (#47).
- Import Cosmos double-sign state from tmkms and CometBFT `priv_validator_state.json` (#87).
- CI: `cargo fmt`, clippy with `-D warnings` (default and all features) and tests on a pinned toolchain.
- `AGENTS.md`, issue templates and a Contributors section.

### Changed

- README gains a banner, diagram and contributor-friendly structure (#63).
- README, docs and site state what works today, drop the drop-in-replacement claim and soften unbacked security claims; pages that describe planned features are flagged.
- `Cargo.lock` is committed.

### Fixed

- EIP-3076 import checks `genesis_validators_root` and the format version before merging (#66).
- Checkpoints store attestation history as lists, so saves succeed after signing (#65).
- Startup without a checkpoint replays the decision log instead of forgetting signing history (#75).
- Decisions are appended under the integrity lock, so concurrent signing keeps a gap-free log (#76).
- EIP-3076 low watermarks are enforced for blocks and attestations.
- The Ethereum policy now uses history stored in `chain_state`.
- `[server]` and `[api]` config sections are applied instead of ignored.
- TLS startup no longer panics on an ambiguous rustls crypto provider.

### Security

- mTLS authentication no longer trusts the `X-Client-Cert-DN` header.

## [0.1.0] - 2026-02-06

First version, published to crates.io as `nklave-core` 0.1.0 (no git tag).

### Added

- Remote signer that checks every signing request against a slashing policy and refuses slashable Ethereum requests (double proposal, double vote, surround vote) with HTTP 412.
- Hash-chained decision log and validator state storage.
- Web3Signer-style HTTP API, server and CLI crates, plus Cosmos support.
- Docker files, a Helm chart, and Prometheus/Grafana monitoring configs.

[Unreleased]: https://github.com/cryptuon/nklave/commits/main
