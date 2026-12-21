---
summary: Defines dual-path cross-session handoff files, compact checkpoint generation, standalone doc commits, and pre-merge branch handoff cleanup.
read_when:
  - Updating main-line or feature-branch cross-session handoff files before git push
  - Resuming an unfinished task in a new session or handing off across agents
  - Cleaning up a feature branch temporary handoff file before final pre-merge push
  - Changing handoff paths, structure, compact extraction, or commit timing
---

# Handoff & Continuation Convention

## Paths & Scope

Separate handoff paths by workflow mode so parallel worktrees do not collide on a single file:

- **Main-line / single-track work**: write to [docs/.agent/handoff.md](../handoff.md).
- **Feature branches / parallel worktrees**: isolate per branch or workpack at `docs/.agent/handoffs/<branch-or-workpack>.md` (replace `/` with `-`, e.g., `feat-auth.md`); keep `docs/.agent/handoffs/.gitkeep`.
- Handoffs hold immediate resume state only and never replace durable authority in `docs/specs/`, [overview.md](../../project/overview.md), [roadmap.md](../../project/roadmap.md), or [current-state.md](../../project/current-state.md).

## Trigger & Commit Timing

- **Before every `git push` (primary trigger)**: after creating the batch of work commits and noting the latest work commit's short SHA, append a **standalone doc commit** (`docs: update handoff for <short-sha>`) updating only the active handoff file; do not mix handoff updates into code/test/spec commits, and do not update handoff for every local intermediate commit.
- **Local idle / sign-off trigger (no remote or no push)**: rely on native auto-compact during continuous chat; when the user is stepping away or a milestone batch finishes with a gap before resuming, update the local handoff file and note at the end of the reply to start the next round in a fresh session from handoff to avoid stale-cache prefill waste.
- Pure read-only analysis or discussion with no continuation need does not require a handoff update unless requested.
- **Final pre-merge push cleanup (feature branch / parallel worktree)**: before the final push prior to merging into `main` (whether via Merge Queue or standard PR merge, Merge commit or Squash), promote durable findings to `docs/specs/` or [current-state.md](../../project/current-state.md), remove `docs/.agent/handoffs/<branch-or-workpack>.md` (keep `.gitkeep`), and do not recreate it so temporary handoffs never enter `main`.
- **Main-line phase completion**: overwrite and clear stale items in [docs/.agent/handoff.md](../handoff.md) when a phase closes or the next task starts.

## Compact-Based Generation Flow

1. Before `git push`, confirm the batch's last work commit short SHA and invoke native `compact` when supported to generate a compressed checkpoint prompt.
2. Sanitize and denoise the checkpoint, then write it under `## Immediate Resume`.
3. Sync `## Baseline` and `## Open Risks & Blockers`.
4. Stage only the handoff file, commit with `docs: update handoff for <short-sha>`, and then push per [git.md](git.md).
5. **Fallback**: when native `compact` is unavailable, distill a concise checkpoint manually using the same sections and record `Manual summary (no native compact)` under `## Baseline`.

## Required Structure

Both [docs/.agent/handoff.md](../handoff.md) and `docs/.agent/handoffs/<branch-or-workpack>.md` are managed docs requiring valid frontmatter ([metadata.md](metadata.md)) and three sections (see [Handoff Template](../../templates/handoff.md)):

- `## Baseline`: current branch, related work commit SHA, related Issue/PR/spec IDs, checkpoint source, timestamp.
- `## Immediate Resume`: completed progress, confirmed decisions, immediate next actions, minimal on-demand read paths, verification entrypoints.
- `## Open Risks & Blockers`: pending human decisions, unrun checks, known blockers, or special workspace state.

## Sanitization & Resume Discipline

- Strip secrets, tokens, credentials, raw terminal dumps, and irrelevant local absolute paths before writing.
- On cold start, read the active handoff first (feature branch path on feature branches/worktrees; [docs/.agent/handoff.md](../handoff.md) on main-line), verify branch and commit SHA match the workspace, then load candidate docs on demand per [metadata.md](metadata.md).

## Delivery Evidence Supplement

When this convention applies, include in the final report:

- Updated or removed handoff path (main-line or branch path)
- Related work commit SHA and handoff doc commit SHA (or pre-merge cleanup commit)
- Checkpoint source (native `compact` or manual fallback)
- Sanitization and baseline check status (for pre-merge cleanup, note where durable findings were promoted and confirm temporary handoff removal)
