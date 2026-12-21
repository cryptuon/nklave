# Contributing

Thanks for your interest in contributing. nklave is experimental: APIs, config and on-disk formats may change between releases. Issues and PRs are welcome.

## Pick an issue

- All open work is on the public roadmap board: https://github.com/orgs/cryptuon/projects/1 (filter by repository `nklave`).
- Labels: [`good first issue`](https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) for small, self-contained items; [`help wanted`](https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) for work the maintainers would welcome; [`agent-ready`](https://github.com/cryptuon/nklave/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready) for issues that name the files involved and have "Done when" criteria, so they also suit a coding agent.
- Comment on an issue to claim it before you start, keep each PR to one issue, and link it with `Fixes #N`.
- [`AGENTS.md`](AGENTS.md) lists the exact build, lint and test commands CI runs, and the crate layout.
- The org-wide guide is at https://github.com/cryptuon/.github/blob/main/CONTRIBUTING.md and the code of conduct at https://github.com/cryptuon/.github/blob/main/CODE_OF_CONDUCT.md.
- Questions are welcome in [Q&A](https://github.com/cryptuon/nklave/discussions/categories/q-a); design questions go in [Ideas](https://github.com/cryptuon/nklave/discussions/categories/ideas).

## Before you push

```sh
cargo fmt --all -- --check
RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets
cargo test --workspace
```

Changes to the slashing policy, validator state or signing path need tests for both the allowed and the refused case. Never use real validator keys in tests, issues or PRs.

## Reporting issues

When opening an issue, please include:

- The version (or commit) you're on
- Your platform / language runtime version
- A minimal reproduction
- What you expected vs. what happened

If you have a fix or workaround, mention it — even partial information helps.

## Pull requests

1. **Fork** the repository and create a feature branch from `main`.
2. **Make focused changes**: keep each PR scoped to one logical change.
3. **Add tests** for new behavior or bug fixes when there's a reasonable place to put them.
4. **Run existing tests** locally and ensure they pass.
5. **Write a clear commit message** that explains *why* the change is needed, not just *what* changed.
6. **Open a PR** with a description that covers motivation, approach, and any tradeoffs.

Smaller, well-described PRs are merged faster than large multi-purpose ones.

## Code style

- Match the existing style in the file you're editing.
- If the repo has a formatter or linter configured (`rustfmt`, `black`, `prettier`, etc.), run it before pushing.
- Add type annotations where the language supports them.
- Avoid drive-by reformatting unrelated code in the same PR.

## Tests

- Add tests for new behavior when there's a reasonable place to put them.
- Update tests that the change breaks rather than deleting them; if behavior is genuinely deprecated, document why in the PR.

## Documentation

- Update the README or docs site (`documentation/`) when public behavior changes.
- Do not add security guarantees or performance numbers to the README without a test or reproducible benchmark that backs them.
- New features that are reachable from the public API need at least a one-paragraph note.

## Areas that need help

- Validator client compatibility (Lighthouse, Teku, Prysm, Lodestar, Nimbus) on Hoodi
- EIP-3076 conformance and adversarial tests
- CometBFT remote-signer compatibility
- Docs that match the code (#9)

## Releasing

1. Move the `## [Unreleased]` entries in [CHANGELOG.md](CHANGELOG.md) into a new `## [X.Y.Z] - YYYY-MM-DD` section, bump `version` in the root `Cargo.toml`, and update the links at the bottom.
2. Tag the release commit `vX.Y.Z` and push the tag (`git tag vX.Y.Z && git push origin vX.Y.Z`).
3. The `Release` workflow creates the GitHub Release with that changelog section as its notes. It fails if the section is missing. Publishing to crates.io stays a manual step.

## Code of conduct

- Be respectful and constructive.
- Focus on technical merit.
- Help others learn and improve.
- Don't tolerate harassment.

## Questions

Ask in [Discussions Q&A](https://github.com/cryptuon/nklave/discussions/categories/q-a) if you're unsure about:

- Whether a contribution is in scope
- How to set up the development environment
- Architecture or design decisions
- Whether a feature is planned

Reaching the maintainers privately: **contact@cryptuon.com**. Security findings go in public issues with the `security` label by default; see [SECURITY.md](SECURITY.md) for when to report privately instead.
