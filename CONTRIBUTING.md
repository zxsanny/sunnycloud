# Contributing to sunnycloud

Thank you for helping. Bug reports, ideas, documentation and code are all welcome.

> **Status:** outside pull requests cannot be merged yet. The contributor agreement ([CLA.md](CLA.md)) is a draft and
> needs a legal review first. Issues are open, and you may open a pull request now; it can be merged once the agreement
> is in force and you have signed it.

## Before you write code

- **Bug:** open an issue with what you did, what you expected, what happened, and your version and platform.
- **Small fix:** open a pull request directly.
- **New feature or larger change:** open an issue first, so you do not spend time on something that does not fit.
- **Security problem:** do not describe it in public. Send a
  [private report](https://github.com/zxsanny/sunnycloud/security/advisories/new); only the maintainer sees it.

## Set up and check

[README.md](README.md) shows the repository layout. What to run depends on what you change:

| You change | You need | Run |
|---|---|---|
| Rust code (`src/`) | `rustup` (the toolchain version is pinned) and a throwaway PostgreSQL 18, see [scripts/ci/README.md](scripts/ci/README.md) | the commands in [README.md](README.md#local-pr-gate) |
| Web app (`src/web/`) | Bun 1.4.5 and Node 22 or newer | `bun run build:wasm` once, then `bun run lint`, `bun run typecheck`, `bun run test`, see [src/web/README.md](src/web/README.md) |
| Phone apps (`src/mobile/`) | Flutter, installed by `scripts/ci/mobile-setup.sh` | `scripts/ci/mobile-test.sh`, see [scripts/ci/README.md](scripts/ci/README.md) |

CI runs the same checks on every pull request.

## What a good change looks like

- It does one thing, in the simplest way that works, and follows the patterns already in that part of the code.
- It has tests for the product logic it changes. Tests that only exercise infrastructure are not needed.
- A new dependency has a good reason, a pinned version and a licence that `src/deny.toml` allows.
- It contains no secrets, logs or build output.
- AI tools are fine. You are still responsible for the change: understand it, test it, and make sure you have the right
  to submit it.

## Pull requests

1. Fork the repository and branch from `dev`.
2. Open the pull request against `dev` and say what changes and why.
3. In your first pull request, sign the contributor agreement (below).
4. Make sure CI passes.

Commit subjects in the history start with an internal ticket number such as `[AZ-1234]`. You do not need one.

## Licence and contributor agreement

sunnycloud is licensed under AGPL-3.0-only ([LICENSE](LICENSE)). The sunnycloud in this repository stays open source
under that licence.

The project also has to pay for itself, for example through paid hosting, support or commercial licences. That is why
contributors sign an agreement ([CLA.md](CLA.md)):

- You keep the copyright to your work.
- The project owner may also license your contribution under other terms, including commercial ones, and may earn money
  from it. You are not paid for it.
- Your contribution always stays available under the open source licence as well.
- It also lets the owner give the permission needed to publish the AGPL apps in Apple's App Store.

You sign once, by adding a line to [CLA-SIGNATURES.md](CLA-SIGNATURES.md) in your first pull request. If you contribute
as part of your job, get your employer's approval first.
