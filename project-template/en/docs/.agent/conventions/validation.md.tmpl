---
summary: Defines change risk tiers, risk-scaled verification, independent test contracts, subagent context isolation, and review evidence.
read_when:
  - Classifying change risk or planning and implementing substantive or high-risk changes
  - Changing behavior, builds, dependencies, tests, delivery workflows, or verification gates
  - Assigning testing, code review, or final verification roles and constructing context packs
---

# Validation & Risk-Tiering Convention

## Change Risk Tiers

Classify every change before planning or implementation; apply the **highest** matching tier:

| Tier | Trigger Criteria (any match applies) | Typical Examples | Minimum Gate |
| --- | --- | --- | --- |
| **Mechanical** | No change to externally observable behavior, public interfaces, data contracts, security assumptions, or delivery gates; local and fully reversible. | Typos, formatting, comments, pure renames, non-semantic doc tweaks, localized test additions. | Static/content check or local self-check; no extra agent or human pre-approval. |
| **Substantive** | Adds or alters observable behavior, public interfaces, cross-module state/persistence, build/dependency/CI, workflows/doc governance, or multi-file architecture. | New features, bug fixes, contract updates, dependency/CI changes, workflow revisions. | Define specs and acceptance criteria per [SDD Workflow](../../workflow/sdd.md); independent testing and final verification for product behavior, independent static review for workflow/doc systems; record any degradation and residual risk. |
| **High-Risk** | Touches auth/permissions/secrets, privacy/data exposure, destructive/irreversible migrations or bulk rewrites, deletion of user-owned/persistent/production/out-of-scope files, new external calls, or production/financial/audit/auto-merge gates. | Permission changes, destructive migrations, key/deployment changes, new third-party integrations or telemetry. | Explicit human approval before execution; mandatory independent dynamic verification and human risk sign-off; no silent fallback without explicit human waiver. |

Supplementary rules:
- **Dynamic escalation**: escalate immediately if actual impact exceeds initial scope; never split high-impact changes into small commits to bypass gates.
- **In-scope cleanup exemption**: removing obsolete code, temp artifacts, or promoted `spike/` files within authorized scope does not by itself trigger High-Risk.
- **High-risk pre-approval**: present impact and rollback plan for explicit approval before execution unless the user already approved the concrete plan and waived re-confirmation. See [data.md](data.md) and [security.md](security.md) for domain triggers.

## Verification Contract

Before substantive implementation, record requirements, acceptance criteria, and design decisions in `docs/specs/spike/<dimension>.md` per [SDD Workflow](../../workflow/sdd.md). Prepare the verification contract independently (AC mapping, minimal sufficient checks, fixtures, pass/fail oracles, actual commands, contract version, independent roles, and fallback paths). Never invent test commands or report missing checks as passing.

## Independent Test-First & Lead Review

For substantive product workpacks, have an independent test subagent write oracles and tests from confirmed specs, public contracts, and baseline first — without reading implementer plans or conclusions. Independence is defined by session isolation, independent expectation sources, workspace isolation, and write-path limits. The lead agent reviews AC coverage, failure paths, assertion strength, fixture boundaries, and expected pre-implementation failures before launching an isolated implementer.

## Minimal Sufficient Verification

| Change Type | Minimal Sufficient Checks |
| --- | --- |
| Text or mechanical doc edits | Content, link, metadata, and scope checks; no runtime tests |
| Workflow or doc governance | Rule conflicts, routing, budgets, approval boundaries, independent static review |
| Localized behavior | Targeted behavioral tests and relevant regressions |
| Cross-module, events, persistence | Contract, integration, fault-injection, and regression checks |
| Build, dependencies, CI | Type checks, build, and applicable CI checks |
| Permissions, migrations, recovery, auto-merge | Privilege/failure tests, human risk sign-off, independent dynamic verification |

Planning and static review are not test execution; verbal "PASS" claims are not evidence.

## Role & Context-Pack Isolation Boundaries

When delegating to subagents or external agents, pass only role-trimmed minimal context packs — never raw full session history or implementer self-conclusions:

| Role | Allowed Context | Forbidden Context |
| --- | --- | --- |
| Tester | Confirmed spec entries & ACs, public contracts, baseline code, synthetic samples, test/validation rules | Implementer design notes, unmerged drafts, implementer self-test claims, or presupposed pass conclusions |
| Implementer | Spec entries & design decisions, approved verification contract/test entrypoints, assigned package code & conventions | Unrelated workpack context or unisolated uncommitted user edits (follow [workspace.md](workspace.md)) |
| Reviewer / Verifier | Specs & ACs, pinned integrated SHA diff & raw artifacts, applicable rules, actual command logs | Implementer summaries in place of raw artifacts; never reuse implementer session context |

Record disclosed file/SHA scopes and isolation boundaries in final evidence.

## Independent Verification & Fallback

- Substantive workflow/doc changes require independent static review; substantive product behavior defaults to independent testing and final verification (record limitations, substitutes, and residual risk if unavailable).
- High-risk changes require independent verification unless explicitly waived by a human reviewing residual risk.
- Never silently swap a human-specified model/provider; reviewers must use a fresh session and follow [GitHub Flow](../../workflow/git.md) PR review fallback rules.

## Final Evidence

Report risk tier, actual commands and exit statuses/observed outputs, AC coverage, pinned SHA/contract version, unrun scope, independent session/context disclosure details, fallback reasons, and pending human sign-off items.
