# Security Policy

nklave is security software: its job is to refuse slashable signatures. A bug that lets a slashable message get signed, lets keys leak, or bypasses authentication is a vulnerability, even though the project is experimental.

## Reporting a vulnerability

Please report vulnerabilities privately. Do not open a public issue, pull request or discussion.

1. **Preferred:** use GitHub private vulnerability reporting. Go to the [Security tab](https://github.com/cryptuon/nklave/security) and choose **Report a vulnerability**.
2. **Fallback:** email **contact@cryptuon.com** with "nklave security" in the subject.

Please include:

- A description of the problem and its impact (for example "a client can obtain a signature for a conflicting attestation")
- Steps to reproduce or a proof of concept, using test keys only
- The commit or version you tested
- Any mitigation you know of

We aim to acknowledge reports within 3 working days.

## Coordinated disclosure

We will work with you to confirm the issue, agree on severity and prepare a fix. Please:

- Allow a reasonable window for a fix before public disclosure
- Use throwaway keys on a local setup or a public testnet (Hoodi or Ephemery), never real validator keys or other people's infrastructure
- Do not use the issue beyond what is needed to demonstrate it

We are happy to credit reporters in the release notes unless you would rather stay anonymous.

## Scope

In scope: the code in this repository, including the Helm chart and Docker files.

Out of scope:

- Vulnerabilities in third-party dependencies (please report those upstream first; tell us if nklave is affected)
- Problems caused only by running without authentication or TLS, which the README marks as development-only
- Attacks that need physical access to the machine

Known limitations are tracked in public issues, for example signing-root verification (#1). Reporting a new way to exploit one of them is still welcome through the private channels above.

## Supported versions

nklave has not had a stable release. Fixes land on `main` and in the next tagged release. There are no backports to older versions.

## Bug bounty

There is no bug bounty programme. Valid reports are credited.
