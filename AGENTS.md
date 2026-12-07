# steel (Solana program framework)

Read before changing anything here. The launcher follows the ORE engineering playbook; this file is the repo-local copy of the rules that matter here.

## What this repo is, and is not
Framework used by every ORE program: account, instruction, error and event macros, parsers, CPI helpers, optional SPL feature, `Numeric` type. Workspace v4.0.9: `lib/` (published `steel`) and `cli/` (`steel-cli`: `new`, `build`, `test`, `clean`, `keys`).
- It is a library, NOT an on-chain program and not an ORE business-logic repo.
- Consumers pin different versions: `ore`, `ore-stake`, `ore-lst`, `ore-liq` 4.0.9, `ore-mint` 4.0.4, `ore-api` and `x100-app` 4.0.3.

## Neighbors: what to change where
| Need | Repo |
|---|---|
| Program business rules | the program repo (`ore`, `ore-stake`, ...) |
| New on-chain repo scaffold | here (`steel new`), after the maintainer approves the repo |
| How it behaves in a deployed program | the consuming program repo |

## Local build and test
- `cargo test --locked` in this repo (needs `pkg-config` and `libssl-dev`: `steel-cli` builds `openssl-sys`).
- A new `steel` version is published by the maintainer only. Every consumer listed above pins to it afterwards.
- Each pin bump lives in the consumer's own repo and tier, and reaches mainnet only with a program upgrade.

## Risk tier
**High** for all of steel: every program inherits it, so the full reviewer panel runs and behavior changes go to the maintainer as a spec before any code. A pin bump inside a program belongs to that program's tier.
The README says the framework is under active development and unaudited: keep changes small and tested.
- Check every consumer listed above before reporting a behavior change.

## Process for every change
1. Confirm this is the right repo (rule below). Read this file, then the task brief.
2. State the intent and the smallest change that meets it. Prefer deleting to adding. No guard for a state you have not shown is reachable.
3. Interfaces shared with another repo: spec them first (`/architect`). Public API or macro behavior changes are interfaces for every program: spec first.
4. Implement, reusing existing helpers. Run the local commands above and report exactly what you ran.
5. Self-pass on your diff with `/deslop` and `/no-comments`, then open the PR ready for review using `.github/pull_request_template.md`. Title: `type(scope): subject`.
6. Report the PR to whoever launched you, then apply the independent reviewer's findings. Two rounds maximum. PRs opened by the maintainer's coding agents go through an agent review loop run by the launching bot; PRs from human engineers are not part of it.
7. Never merge, deploy, upgrade a program or publish a crate. The maintainer does that.
8. If the change needs a new crate version published, stop and tell the launcher which crate and version. The maintainer publishes, then you update the pin.

## Wrong-repo rule
If the task needs a change that belongs in another repo (see the neighbors above), stop. Change nothing, and report to the launcher: the repo you think is right and why. Do not "just fix it here".

## Report back
When you open the PR, tell the launcher: PR link, tier, two-sentence summary, net lines changed, the commands you ran and their result, and anything unproven. Keep it short: link first, evidence second, no pasted code.

Never write the maintainer's real name in PR titles, descriptions, commits, branch names, code, comments or docs. Write "the maintainer" or "@HardhatChad".
