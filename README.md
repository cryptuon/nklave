[![CI](https://github.com/cryptuon/nklave/actions/workflows/ci.yml/badge.svg)](https://github.com/cryptuon/nklave/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)
[![Docs](https://img.shields.io/badge/docs-cryptuon.com-blue)](https://docs.cryptuon.com/nklave)
[![Crates.io](https://img.shields.io/crates/v/nklave-core.svg)](https://crates.io/crates/nklave-core)

# nklave

**[🌐 Site](https://nklave.cryptuon.com/) · [📚 Docs](https://docs.cryptuon.com/nklave/) · [📦 crates.io package](https://crates.io/crates/nklave-core) · [🔬 Cryptuon Research](https://github.com/cryptuon)**

**Web3Signer-style remote signer in Rust that refuses slashable validator signatures (EIP-3076). Experimental.**

nklave sits between a validator client and its signing keys. Every signing request goes through a policy check first, and a request that would be slashable (a double proposal, a double vote or a surround vote on Ethereum) is refused with HTTP 412 before the key is used. Every decision is written to a hash-chained log.

> **Status: experimental and unaudited. Do not use it with mainnet keys.**
> In particular, nklave currently signs the `signingRoot` sent by the client without recomputing it from the request body ([#1](https://github.com/cryptuon/nklave/issues/1)). Until that lands, nklave protects against honest mistakes (two validator clients running the same keys, restored databases, migrations) but **not** against a malicious or compromised validator client. nklave also holds keys in its own process, so it only adds isolation if it runs on a separate, hardened host.
>
> **Token:** none. This project has no token, and none is planned.

## Why a slashing-protection signer matters now

Most real slashings are operational mistakes, not attacks. On 10 September 2025, 39 validators in one SSV cluster were slashed after a maintenance error started a second copy of the same validators outside the cluster ([SSV post-mortem](https://ssv.network/blog/slashing-post-mortem-september-2025)). A signer that keeps its own signing history and refuses conflicting requests is the last line of defence against this kind of mistake, whatever runs the validator duties: a single client, a DVT node or a restaking operator setup.

Restaking adds more slashing conditions on top of the consensus layer, and the ePBS changes in Ethereum's Glamsterdam upgrade add new signing duties. nklave today only enforces consensus-layer rules. AVS-specific conditions are not built in, and the new Glamsterdam signing types are not supported yet ([#3](https://github.com/cryptuon/nklave/issues/3)). See [ROADMAP.md](ROADMAP.md).

```
┌─────────────────┐         ┌─────────────────────────────────┐         ┌─────────────────┐
│ Validator Client│         │            nklave               │         │  Signing Keys   │
│                 │  Sign   │  ┌───────────────────────────┐  │         │                 │
│  - Lighthouse   │ ──────▶ │  │     Policy Engine         │  │ ──────▶ │  - BLS (ETH)    │
│  - Teku         │         │  │  ┌─────────────────────┐  │  │         │  - Ed25519      │
│  - Prysm        │ ◀────── │  │  │ Slashing Protection │  │  │ ◀────── │    (Cosmos)     │
│  - Lodestar     │  Sig/   │  │  └─────────────────────┘  │  │  Sign   │                 │
│                 │  Refuse │  └───────────────────────────┘  │         │                 │
└─────────────────┘         └─────────────────────────────────┘         └─────────────────┘
                                         │
                                         ▼
                            ┌───────────────────────┐
                            │   Append-Only Log     │
                            │   + Checkpoints       │
                            └───────────────────────┘
```

Validator client compatibility has not been tested end to end against current client releases yet. Post-Electra request types such as `AGGREGATE_AND_PROOF_V2` are not supported ([#2](https://github.com/cryptuon/nklave/issues/2)).

## Quick start (local, test keys only)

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

## What works today

- **Ethereum slashing rules**: double proposal, double vote and surround vote checks, plus EIP-3076 low watermarks (requests below the lowest signed slot or epoch are refused). Covered by unit tests in `crates/nklave-core/src/policy/ethereum.rs`.
- **Web3Signer-style HTTP API**: `GET /api/v1/eth2/publicKeys`, `POST /api/v1/eth2/sign/:pubkey` for the pre-Electra request types.
- **EIP-3076 import and export** with the `slashing-protection` binary.
- **Decision log and checkpoints**: hash-chained decision log and periodic checkpoints that detect rollback of the state files. Detection relies on files on the same host; there is no hardware anchoring.
- **Bearer-token auth and TLS** on the API. mTLS for the API is not implemented ([#5](https://github.com/cryptuon/nklave/issues/5)).
- **Prometheus metrics and an embedded Vue dashboard.**

## In progress or planned

- Recomputing signing roots from the request instead of trusting the client ([#1](https://github.com/cryptuon/nklave/issues/1)).
- High availability: primary/passive replication code exists in `nklave-core`, but the server does not start it ([#4](https://github.com/cryptuon/nklave/issues/4)).
- Key providers: an AWS KMS key-wrapping provider exists behind the `aws-kms` feature, but the server only loads local EIP-2335 keystores ([#4](https://github.com/cryptuon/nklave/issues/4)).
- Cosmos/CometBFT: a privval signer library with height/round double-sign checks exists in `nklave-cosmos`. It is not started by the server and does not yet speak SecretConnection or sign vote extensions ([#8](https://github.com/cryptuon/nklave/issues/8)).
- Running the shared EIP-3076 conformance tests in CI ([#7](https://github.com/cryptuon/nklave/issues/7)).
- Restaking-aware policies (exploratory, see [ROADMAP.md](ROADMAP.md)).

## Crates

| Crate | Description |
|-------|-------------|
| [`nklave-core`](crates/nklave-core) | Slashing policies, validator state, BLS/Ed25519 keys, signing service |
| [`nklave-api`](crates/nklave-api) | Web3Signer-style HTTP API with auth and embedded UI |
| [`nklave-storage`](crates/nklave-storage) | Decision log, checkpoints, EIP-3076 interchange |
| [`nklave-server`](crates/nklave-server) | Server binary, config, `slashing-protection` import/export tool |
| [`nklave-cosmos`](crates/nklave-cosmos) | CometBFT privval signer library (not wired into the server yet) |
| [`nklave-cli`](crates/nklave-cli) | Operator CLI that talks to the HTTP API |

## API endpoints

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

## Configuration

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

## Documentation

- User docs: [docs.cryptuon.com/nklave](https://docs.cryptuon.com/nklave/) (being rewritten to match the code, [#9](https://github.com/cryptuon/nklave/issues/9))
- Engineering docs in this repo: [architecture](docs/architecture.md), [threat model](docs/threat-model.md), [slashing policy](docs/slashing-policy.md), [state integrity](docs/state-integrity.md), [deployment](docs/deployment.md), [backup and restore runbook](docs/backup-restore.md)
- [ROADMAP.md](ROADMAP.md): vision, milestones and the path to a production pilot

## Contributing

Open work is on the [roadmap board](https://github.com/orgs/cryptuon/projects/1). Start with [`good first issue`](https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) or [`agent-ready`](https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready) issues, and see [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md). Questions go in [Discussions](https://github.com/cryptuon/nklave/discussions). Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

```bash
cargo fmt --all -- --check
RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets
cargo test --workspace
cargo bench -p nklave-core     # BLS sign/keygen micro-benchmarks
```

## Contributors

Thanks to everyone who has contributed. Pick an issue labelled [`good first issue`](https://github.com/cryptuon/nklave/issues?q=is%3Aopen+label%3A%22good+first+issue%22)
or browse the [roadmap board](https://github.com/orgs/cryptuon/projects/1) to join them.

[![Contributors](https://contrib.rocks/image?repo=cryptuon/nklave)](https://github.com/cryptuon/nklave/graphs/contributors)

See the [org-wide contributors wall](https://github.com/cryptuon/.github/blob/main/CONTRIBUTORS.md).

## License

MIT License - [Cryptuon Research](https://www.cryptuon.com) · [contact@cryptuon.com](mailto:contact@cryptuon.com)

---

## Part of Cryptuon Research

`nklave` is one of [20 open-source blockchain-infrastructure projects](https://www.cryptuon.com/projects) from **[Cryptuon Research](https://www.cryptuon.com)** — blockchain theory, shipped as protocols.

**Related projects:** [Tesseract](https://tesseract.cryptuon.com/) · [Switchboard](https://switchboard.cryptuon.com/) · [StreamSync](https://streamsync.cryptuon.com/)

Docs: [docs.cryptuon.com/nklave](https://docs.cryptuon.com/nklave/) · Contact: [contact@cryptuon.com](mailto:contact@cryptuon.com)
