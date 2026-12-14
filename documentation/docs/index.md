# nklave

**Policy-enforcing trust boundary for PoS validators.**

nklave is an experimental, Web3Signer-style remote signer written in Rust. It sits between validator clients and signing keys and refuses slashable signing requests before a key is used, and it writes every decision to a hash-chained log.

!!! warning "Experimental, unaudited"
    Do not use nklave with mainnet keys. It currently signs the `signingRoot` supplied by the client without recomputing it from the request ([#1](https://github.com/cryptuon/nklave/issues/1)), so it protects against honest mistakes but not against a malicious validator client. Parts of this site describe planned features and are being rewritten to match the code ([#9](https://github.com/cryptuon/nklave/issues/9)).

## What problem does nklave solve?

Most slashings are operational mistakes rather than attacks: two machines running the same keys during a migration, a restored database that forgot recent signatures, a key rotation that went wrong. A signer that keeps its own signing history and refuses conflicting requests catches these, even when the validator client asks for the conflicting signature.

## Architecture at a glance

```
Validator client ─┐                                       ┌─ Signing key
                  │   ┌──────────────────────────────┐    │
                  ├──▶│  Nklave policy engine        │───▶│
                  │   │  ┌────────────────────────┐  │    │
                  │   │  │ Slashing protection DB │  │    │
                  │   │  └────────────────────────┘  │    │
                  │   └──────────────────────────────┘    │
                  └─────────────────  Sign / refuse  ─────┘
                                  │
                                  ▼
                       ┌──────────────────────┐
                       │  Append-only log     │
                       │  + Merkle checkpoints│
                       └──────────────────────┘
```

## What nklave does today

- **Ethereum slashing rules.** Refuses double proposals, double votes and surround votes, and requests below the lowest signed slot or epoch (EIP-3076 low watermarks).
- **Web3Signer-style HTTP API.** `/api/v1/eth2/sign/:pubkey` for the pre-Electra request types. End-to-end tests against current Lighthouse, Teku, Prysm and Lodestar releases have not been done yet.
- **Decision log and checkpoints.** Hash-chained log and periodic checkpoints that detect rollback of the state files on the same host.
- **EIP-3076 import and export** for migrating from another signer.

Planned or in progress: signing-root verification, Glamsterdam signing types, high availability, KMS/HSM key providers, and a CometBFT remote signer. See the [README](https://github.com/cryptuon/nklave#in-progress-or-planned) for the current list.

## Start here

- [Getting started](./getting-started.md) — install nklave and route your first validator through it
- [Policy engine](./topics/policy-engine.md) — how policies are evaluated
- [Slashing protection](./topics/slashing-protection.md) — the database design
- [Deployment](./topics/deployment.md) — running nklave in production
