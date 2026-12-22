<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-dark.svg">
    <img src=".github/assets/banner-light.svg" alt="nklave: remote signer that refuses slashable validator signatures" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/cryptuon/nklave/actions/workflows/ci.yml"><img src="https://github.com/cryptuon/nklave/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/status-experimental-orange" alt="Status: experimental">
  <img src="https://img.shields.io/badge/token-none-lightgrey" alt="Token: none">
  <a href="https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22"><img src="https://img.shields.io/github/issues/cryptuon/nklave/good%20first%20issue?label=good%20first%20issues" alt="Good first issues"></a>
  <a href="https://github.com/cryptuon/nklave/discussions"><img src="https://img.shields.io/github/discussions/cryptuon/nklave" alt="Discussions"></a>
  <img src="https://img.shields.io/badge/Rust-1.100.1-orange" alt="Rust 1.100.1">
</p>

<p align="center">
  <a href="https://docs.cryptuon.com/nklave/">Docs</a> ·
  <a href="https://nklave.cryptuon.com/">Website</a> ·
  <a href="https://github.com/orgs/cryptuon/projects/1">Roadmap board</a> ·
  <a href="https://github.com/cryptuon/nklave/discussions">Discussions</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="https://github.com/cryptuon/talent">Talent hub</a>
</p>

# nklave

**Web3Signer-style remote signer in Rust that refuses slashable validator signatures (EIP-3076). Experimental.**

> **Not for mainnet keys yet.** nklave is experimental and unaudited. Use it only with test keys on testnets or local setups.

nklave sits between a validator client and its signing keys. Every signing request goes through a policy check first, and a request that would be slashable (a double proposal, a double vote or a surround vote on Ethereum) is refused with HTTP 412 before the key is used. Every decision is written to a hash-chained log. It is for staking operators and client developers who want a signer that keeps its own signing history and says no to conflicting requests.

<p align="center"><img src=".github/assets/terminal.svg" alt="Terminal session: importing EIP-3076 history, then nklave refusing a second block for slot 100 with HTTP 412 and signing slot 101" width="860"></p>

## Status

> **Status: experimental and unaudited. Do not use it with mainnet keys.**
> In particular, nklave currently signs the `signingRoot` sent by the client without recomputing it from the request body ([#1](https://github.com/cryptuon/nklave/issues/1)). Until that lands, nklave protects against honest mistakes (two validator clients running the same keys, restored databases, migrations) but **not** against a malicious or compromised validator client. nklave also holds keys in its own process, so it only adds isolation if it runs on a separate, hardened host.
>
> **Token:** none. This project has no token, and none is planned.

| | |
|---|---|
| **Works** | Ethereum slashing checks with EIP-3076 low watermarks, Web3Signer-style HTTP API (pre-Electra request types), EIP-3076 import/export, hash-chained decision log and checkpoints, bearer-token auth and TLS, Prometheus metrics, embedded dashboard |
| **In progress** | Signing-root recomputation ([#1](https://github.com/cryptuon/nklave/issues/1)), Electra/Fulu request types ([#2](https://github.com/cryptuon/nklave/issues/2)), wiring replication and key providers into the server ([#4](https://github.com/cryptuon/nklave/issues/4)), mTLS ([#5](https://github.com/cryptuon/nklave/issues/5)), EIP-3076 conformance tests in CI ([#7](https://github.com/cryptuon/nklave/issues/7)) |
| **Planned** | Glamsterdam ePBS signing types ([#3](https://github.com/cryptuon/nklave/issues/3)), Cosmos/CometBFT signer in the server ([#8](https://github.com/cryptuon/nklave/issues/8)), restaking-aware policies (exploratory, [ROADMAP.md](ROADMAP.md)) |

The crates.io release [`nklave-core` 0.1.0](https://crates.io/crates/nklave-core) (and every other 0.1.0 crate) predates the December 2026 fixes (TLS startup panic, mTLS header bypass, ignored config sections, EIP-3076 low watermarks), so `cargo install` gets the vulnerable code. The Dockerfile is also out of date; build from source ([#10](https://github.com/cryptuon/nklave/issues/10)). Validator client compatibility has not been tested end to end against current client releases yet.

### Why a slashing-protection signer matters now

Most real slashings are operational mistakes, not attacks. On 10 September 2025, 39 validators in one SSV cluster were slashed after a maintenance error started a second copy of the same validators outside the cluster ([SSV post-mortem](https://ssv.network/blog/slashing-post-mortem-september-2025)). A signer that keeps its own signing history and refuses conflicting requests is the last line of defence against this kind of mistake, whatever runs the validator duties: a single client, a DVT node or a restaking operator setup.

Restaking adds more slashing conditions on top of the consensus layer, and the ePBS changes in Ethereum's Glamsterdam upgrade add new signing duties. nklave today only enforces consensus-layer rules. AVS-specific conditions are not built in, and the new Glamsterdam signing types are not supported yet ([#3](https://github.com/cryptuon/nklave/issues/3)). See [ROADMAP.md](ROADMAP.md).

## How it works

A signing request for an Ethereum validator, as handled by the code today:

```mermaid
sequenceDiagram
    participant VC as Validator client
    participant API as nklave-api routes.rs and auth.rs
    participant SVC as nklave-core SigningService (service.rs)
    participant POL as EthereumPolicy (policy/ethereum.rs)
    participant ST as Validator state (state/validator.rs)
    participant KEY as BLS key (keys/bls.rs)
    participant HC as Hash chain (state/integrity.rs)
    participant LOG as Decision log file (nklave-storage log.rs)

    VC->>API: POST /api/v1/eth2/sign/:pubkey (bearer token)
    API->>SVC: sign request with client signingRoot
    Note over API,SVC: Planned (issue 1) - recompute signingRoot from the typed request
    SVC->>POL: check proposal or attestation
    POL->>ST: compare with signing history and EIP-3076 watermarks
    alt allowed
        SVC->>KEY: sign signingRoot
        KEY-->>SVC: signature
        SVC->>ST: record new slot or epochs
        SVC->>HC: chain Allow record
        API->>LOG: append signed decision
        API-->>VC: 200 signature
    else slashable or below watermark
        SVC->>HC: chain Refuse record
        API-->>VC: 412 refused, key never used
    end
    Note over LOG: Checkpoint scheduler (nklave-storage checkpoint.rs) snapshots state to detect rollback
```

The Cosmos/CometBFT privval signer in `crates/nklave-cosmos` and the replication code in `crates/nklave-core/src/replication` exist as libraries but are not started by the server yet ([#8](https://github.com/cryptuon/nklave/issues/8), [#4](https://github.com/cryptuon/nklave/issues/4)).

## Features

| Feature | Status | Link |
|---|---|---|
| Double proposal, double vote and surround vote checks | ✅ | [`policy/ethereum.rs`](crates/nklave-core/src/policy/ethereum.rs) |
| EIP-3076 low watermarks (refuse below lowest signed slot/epoch) | ✅ | [`policy/ethereum.rs`](crates/nklave-core/src/policy/ethereum.rs) |
| Web3Signer-style API (pre-Electra request types) | ✅ | [`nklave-api`](crates/nklave-api) |
| EIP-3076 interchange import/export (`slashing-protection`) | ✅ | [`eip3076.rs`](crates/nklave-storage/src/eip3076.rs) |
| Hash-chained decision log and checkpoints (same-host rollback detection, no hardware anchoring) | ✅ | [state integrity](docs/state-integrity.md) |
| Bearer-token auth and TLS | ✅ | [`auth.rs`](crates/nklave-api/src/auth.rs) |
| Prometheus metrics and embedded Vue dashboard | ✅ | [`ui/`](ui) |
| Recompute signing roots instead of trusting the client | 🚧 | [#1](https://github.com/cryptuon/nklave/issues/1) |
| `AGGREGATE_AND_PROOF_V2` and Electra/Fulu formats | 🚧 | [#2](https://github.com/cryptuon/nklave/issues/2) |
| mTLS and per-token roles | 🚧 | [#5](https://github.com/cryptuon/nklave/issues/5) |
| Replication and AWS KMS provider wired into the server | 🚧 | [#4](https://github.com/cryptuon/nklave/issues/4) |
| EIP-3076 conformance suite in CI | 📋 | [#7](https://github.com/cryptuon/nklave/issues/7) |
| CometBFT signer (SecretConnection, vote extensions) | 📋 | [#8](https://github.com/cryptuon/nklave/issues/8) |
| Glamsterdam ePBS signing types | 📋 | [#3](https://github.com/cryptuon/nklave/issues/3) |
| Restaking-aware policies | 📋 | [ROADMAP.md](ROADMAP.md) |

## Quick start (local, test keys only)

Prerequisites: Rust 1.100.1 (the version CI pins), with `rustfmt` and `clippy`.

```bash
git clone https://github.com/cryptuon/nklave
cd nklave

# Generate two throwaway BLS keystores for testing
cargo run -p nklave-server --bin generate-test-keys -- --count 2 --output ./keys --password testpassword

# Run the server. It reads NKLAVE_CONFIG (default ./config.toml) and NKLAVE_* variables.
NKLAVE_KEYS_DIR=./keys NKLAVE_DATA_DIR=./data NKLAVE_KEYSTORE_PASSWORD=testpassword \
  cargo run -p nklave-server --bin nklave

curl -s http://127.0.0.1:9000/upcheck
```

There is no published container image yet, and the Dockerfile and crates.io 0.1.0 release are out of date ([#10](https://github.com/cryptuon/nklave/issues/10)).

Checks CI runs (`.github/workflows/ci.yml`, with `RUSTFLAGS=-Dwarnings`):

```bash
cargo fmt --all -- --check
RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets
RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets --all-features   # also lints the aws-kms provider
cargo test --workspace
cargo bench -p nklave-core     # BLS sign/keygen micro-benchmarks (not run in CI)
```

## Project layout

```
crates/
  nklave-core/      slashing policies, validator state, BLS/Ed25519 keys, signing service (security-critical)
  nklave-api/       Web3Signer-style axum HTTP API, auth, embedded UI
  nklave-storage/   decision log, checkpoints, EIP-3076 interchange
  nklave-server/    `nklave` server binary, `slashing-protection`, `generate-test-keys`
  nklave-cosmos/    CometBFT privval signer library (not wired into the server yet)
  nklave-cli/       operator CLI that talks to the HTTP API
ui/                 Vue 3 + Vite dashboard source (build is embedded in nklave-api)
docs/               engineering docs: architecture, threat model, slashing policy, runbooks
documentation/      MkDocs user site (out of date, #9)
deploy/             Helm chart, Prometheus alerts, Grafana dashboard
docker/             Dockerfile and compose files (stale, #10)
scripts/            test-key and release helpers
tests/mocks/        beacon node mock
```

## Contributing

nklave is a good place to learn validator signing and slashing protection in Rust, and the issues are written to be picked up.

- Start with a [`good first issue`](https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) or an [`agent-ready`](https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready) issue (each names the files involved and has "Done when" criteria).
- All open work is on the [roadmap board](https://github.com/orgs/cryptuon/projects/1); ask questions in [Discussions](https://github.com/cryptuon/nklave/discussions).
- Read [CONTRIBUTING.md](CONTRIBUTING.md) for the PR flow and [AGENTS.md](AGENTS.md) for commands, layout and conventions (fail closed; policy changes need tests for both the allowed and the refused case).
- Looking for longer-term involvement? See the [talent hub](https://github.com/cryptuon/talent).
- Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md), never in a public issue.

Cryptuon Research is community-driven and has no company behind it; any mainnet deployment or token happens only by community consensus, as set out in the [charter](https://github.com/cryptuon/.github/blob/main/CHARTER.md).

## Contributors

Thanks to everyone who has contributed. Pick an issue labelled [`good first issue`](https://github.com/cryptuon/nklave/issues?q=is%3Aopen+label%3A%22good+first+issue%22)
or browse the [roadmap board](https://github.com/orgs/cryptuon/projects/1) to join them.

[![Contributors](https://contrib.rocks/image?repo=cryptuon/nklave)](https://github.com/cryptuon/nklave/graphs/contributors)

See the [org-wide contributors wall](https://github.com/cryptuon/.github/blob/main/CONTRIBUTORS.md).

## Reference

### Crates

| Crate | Description |
|-------|-------------|
| [`nklave-core`](crates/nklave-core) | Slashing policies, validator state, BLS/Ed25519 keys, signing service |
| [`nklave-api`](crates/nklave-api) | Web3Signer-style HTTP API with auth and embedded UI |
| [`nklave-storage`](crates/nklave-storage) | Decision log, checkpoints, EIP-3076 interchange |
| [`nklave-server`](crates/nklave-server) | Server binary, config, `slashing-protection` import/export tool |
| [`nklave-cosmos`](crates/nklave-cosmos) | CometBFT privval signer library (not wired into the server yet) |
| [`nklave-cli`](crates/nklave-cli) | Operator CLI that talks to the HTTP API |

### API endpoints

```bash
# Health checks
GET  /upcheck                        # Web3Signer-compatible health check
GET  /livez                          # Liveness probe
GET  /readyz                         # Readiness probe
GET  /health                         # Detailed health status

# Web3Signer-style API
GET  /api/v1/eth2/publicKeys         # List validator public keys
POST /api/v1/eth2/sign/:pubkey       # Sign a message

# Admin
POST /reload                         # Reload keys from disk
GET  /status                         # Server status
GET  /admin/state                    # Validator watermarks
POST /admin/checkpoint               # Force checkpoint
```

### Configuration

The server reads a TOML file from `NKLAVE_CONFIG` (default `./config.toml`); see `crates/nklave-server/src/config.rs`. Common environment variables:

| Variable | Default | Description |
|----------|---------|-------------|
| `NKLAVE_LISTEN_ADDR` | `127.0.0.1:9000` | Server listen address |
| `NKLAVE_KEYS_DIR` | `./keys` | Validator keystores directory |
| `NKLAVE_DATA_DIR` | `./data` | State and logs directory |
| `NKLAVE_KEYSTORE_PASSWORD` | - | Password for encrypted keystores |
| `NKLAVE_API_TOKENS` | - | Comma-separated bearer tokens |
| `NKLAVE_METRICS_ADDR` | - | Prometheus metrics endpoint |
| `RUST_LOG` | `nklave=info` | Log level |

Without `NKLAVE_API_TOKENS` or an `[auth]` / `[api.auth]` section, the API is unauthenticated. Only do that on localhost for development.

### Documentation

- User docs: [docs.cryptuon.com/nklave](https://docs.cryptuon.com/nklave/) (being rewritten to match the code, [#9](https://github.com/cryptuon/nklave/issues/9))
- Engineering docs in this repo: [architecture](docs/architecture.md), [threat model](docs/threat-model.md), [slashing policy](docs/slashing-policy.md), [state integrity](docs/state-integrity.md), [deployment](docs/deployment.md), [backup and restore runbook](docs/backup-restore.md)
- [ROADMAP.md](ROADMAP.md): vision, milestones and the path to a production pilot

## License

MIT License - [Cryptuon Research](https://www.cryptuon.com) · [contact@cryptuon.com](mailto:contact@cryptuon.com)

---

## Part of Cryptuon Research

`nklave` is one of [20 open-source blockchain-infrastructure projects](https://www.cryptuon.com/projects) from **[Cryptuon Research](https://www.cryptuon.com)** — blockchain theory, shipped as protocols.

**Related projects:** [Tesseract](https://tesseract.cryptuon.com/) · [Switchboard](https://switchboard.cryptuon.com/) · [StreamSync](https://streamsync.cryptuon.com/)

Docs: [docs.cryptuon.com/nklave](https://docs.cryptuon.com/nklave/) · Contact: [contact@cryptuon.com](mailto:contact@cryptuon.com) · MIT licensed
