# AGENTS.md

Notes for coding agents (and humans) working on nklave, a Rust remote signer for proof-of-stake validators. It sits between a validator client and its keys and refuses slashable signing requests (EIP-3076 rules for Ethereum, height/round double-sign checks for CometBFT) before a key is used.

nklave is experimental and unaudited. Do not point it at mainnet keys, and do not write docs or code comments that imply otherwise.

## Commands

These match `.github/workflows/ci.yml`, which sets `RUSTFLAGS=-Dwarnings` (warnings fail CI) and pins Rust 1.100.1.

```sh
cargo fmt --all -- --check                                   # format check
cargo clippy --workspace --all-targets                       # lint (set RUSTFLAGS=-Dwarnings to match CI)
cargo clippy --workspace --all-targets --all-features        # also lints the aws-kms provider
cargo test --workspace                                       # all tests
cargo test -p nklave-core policy                             # slashing policy tests only
cargo run -p nklave-server --bin nklave                      # run the server (reads NKLAVE_CONFIG or ./config.toml)
```

The UI (`ui/`, Vue 3 + Vite) is not built in CI. The server embeds the committed build in `crates/nklave-api/ui-dist/`; see #15.

## Layout

- `crates/nklave-core`: the security-critical part.
  - `policy/ethereum.rs`, `policy/cosmos.rs`: allow/refuse decisions. `policy/types.rs` has `RefusalCode` and `SigningType`.
  - `state/validator.rs`: per-validator signing history (legacy top-level fields and the newer `chain_state`; use the `eth_*` accessors so both layouts work).
  - `state/integrity.rs`: hash-chained state and rollback detection.
  - `service.rs`: `SigningService`, which runs policy, then signs, then records.
  - `keys/`: BLS and Ed25519 keys, EIP-2335 keystores, the `KeyProvider` trait, and the AWS KMS provider (feature `aws-kms`).
  - `replication/`: primary/passive replication. A library only; `nklave-server` does not start it yet (#4).
- `crates/nklave-api`: axum HTTP API, Web3Signer-style (`/api/v1/eth2/sign/:pubkey`), auth (`auth.rs`), roles (`authz.rs`), embedded UI.
- `crates/nklave-storage`: decision log, checkpoints, checkpoint scheduler, EIP-3076 interchange (`eip3076.rs`).
- `crates/nklave-server`: the `nklave` server binary (`main.rs`, `config.rs`) plus `slashing-protection` (EIP-3076 import/export) and `generate-test-keys`.
- `crates/nklave-cosmos`: CometBFT privval signer library. Not wired into the server (#8).
- `crates/nklave-cli`: operator CLI that talks to the HTTP API. Its binary is also named `nklave` (#11).
- `docs/`: engineering docs (architecture, threat model, protocol). `documentation/`: the MkDocs user site, which is out of date (#9).
- `deploy/`: Helm chart, Prometheus alerts, Grafana dashboard. `docker/`: Dockerfile and compose files.

## Conventions

- Any change to `policy/`, `state/` or the signing path in `service.rs` or `routes.rs` needs tests that show both the allowed and the refused case.
- Fail closed. If a request, config value or state file is ambiguous, refuse or exit with an error; do not guess or silently ignore it.
- Errors: library crates use `thiserror`, binaries use `anyhow`.
- Logging uses `tracing`. Never log secret keys, keystore passwords or bearer tokens.
- Tests must not need network access, Docker, a beacon node or real keys. Use `generate-test-keys` style throwaway keys and `tempfile`.
- Keep GitHub Actions pinned by commit SHA, as in `ci.yml`.

## Do not touch

- `README.md` security and performance claims. Do not add guarantees or numbers without a test or a reproducible benchmark in the repo.
- `scripts/publish-crates.sh` and any release workflow, unless the issue is about releases.
- `Cargo.lock` beyond what your change needs.
- `crates/nklave-core/tests/fixtures/test-only-*.pem`: throwaway TLS test material, never use it elsewhere.
- Never commit real keys, keystores, passwords, `.env` files, `target/` or `node_modules/`.

## Picking work

- Look for issues labelled [`agent-ready`](https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready): they name the files involved and list "Done when" criteria.
- All open work is on the roadmap board: https://github.com/orgs/cryptuon/projects/1
- Comment on the issue to claim it, keep the PR to one issue, and link it with `Fixes #N`.
- Security issues: follow `SECURITY.md` (public issues with the `security` label by default; private reporting only when a finding must stay private).
- See `CONTRIBUTING.md` for the PR flow.
