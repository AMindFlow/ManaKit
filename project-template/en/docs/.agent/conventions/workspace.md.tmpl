---
summary: Protects pre-existing uncommitted user changes and governs multi-file edits, code generation, destructive actions, and parallel write isolation.
read_when:
  - Working tree has pre-existing uncommitted edits or mixed file ownership
  - Creating, moving, renaming, or deleting files across multi-file changes
  - Running broad formatting, code generation, or repo-wide batch rewrites
  - Using separate worktrees or coordinating multiple writable agents in parallel
---

# Workspace Discipline Convention

## Boundary With Git Convention

This convention protects shared working trees and does not define branching, PR merges, commit formats, tags, rebases, or remote protection.

- Applying this convention does not imply loading [git.md](git.md).
- Load [git.md](git.md) only when making branch decisions, staging, committing, tagging, rebasing, pushing, or resolving conflicts.
- Pair both conventions when Git actions could affect uncommitted local user edits.

## Rules

- Inspect VCS status before modifying files.
- Treat all pre-existing uncommitted changes not created by the current task as user-owned.
- Never overwrite, revert, reformat, move, or delete user-owned local edits without explicit authorization.
- Avoid touching files with unrelated uncommitted edits unless strictly required; if overlap is unavoidable, apply minimal safe edits and report the overlap.
- Prefer separate worktrees or explicit isolation for parallel tasks; never assume another agent's in-flight edits are safe to modify.
- Avoid repo-wide formatting or code generation unless explicitly required; report it honestly if performed.

## Parallel Agent Isolation

- Never let multiple writable agents mutate the same working tree concurrently.
- Assign each writable agent an isolated worktree (or equivalent) branched from the same agreed commit and spec, with one integration owner resolving patches/conflicts and verifying the integrated result.
- Restrict independent test developers' write permissions to agreed test/fixture/artifact paths; run final verification against the pinned integrated state without source-editing tools.
- Never expose unrelated uncommitted user edits to external agents; fall back to sequential execution when reliable isolation is unavailable.

## Delivery Evidence Supplement

When this convention applies, include in the final report:

- Whether pre-existing uncommitted edits existed before changes
- Whether touched files overlapped unrelated user edits
- Whether broad formatting or code generation was run
- Remaining workspace risks
