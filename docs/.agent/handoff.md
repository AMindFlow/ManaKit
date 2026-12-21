---
summary: 保存 ManaKit M1 完成与 M2 开工交接基线、零依赖 CLI 交付清单与验证入口。
read_when:
  - 新会话冷启动接手 ManaKit M2 研发任务
  - 核对 M1 交付状态与进入 M2 的即时入口
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前分支**：`main`（随 M1 PR 合入生效）
- **当前阶段**：`M2`（双模 `00~99` Obsidian Vault 引擎；`M0` 与 `M1` 已完成）
- **关联立项规格**：[coco_workernel_design_v2.2.1.md](../requirements/sources/coco_workernel_design_v2.2.1.md)
- **Checkpoint 来源**：手工提炼（M1 结项收口，2026-12-22）

## 即时接手

- **已完成进展（`M1`）**：
  - 交付纯 Rust `std` 零外部依赖 `manakit` CLI（`Cargo.toml` 声明 `license-file = "LICENSE"` 无 `license = ...`），支持 `init`、`finalize`、`check`（含 `manakit.toml` 与 `PRIVACY_TIER_CONFLICT` 检出）、`remote probe/setup`、`conventions install/list/verify`（`0700` 防软链 + 纯 Rust SHA-256 `manifest.json`）及 `argv[0]` `managit` 别名兼容。
  - 采用 `.tmpl` 嵌入式模板后缀，确保 `ManaKit` 自身在不传 `--exclude` 时通过 `managit check` 与 `cargo run -- check`；`docs-check.yml` 增加 `rust-ci` 门禁。
  - 晋升 [cli-core-migration.md](../specs/official/cli-core-migration.md) 与 [versioned-conventions.md](../specs/official/versioned-conventions.md) 至 `official/`。
- **下一步直接动作（`M2` 开工）**：
  1. 在独立特性分支 / `git worktree` 按 [dual-mode-vault.md](../specs/spike/dual-mode-vault.md) 先行编写独立 Vault 测试（严格在 `/tmp`）。
  2. 对照 `./kickoff/vault-reference/` 落地 `src/vault.rs` 与 `vault-template/*.tmpl`，实现 `manakit vault init/check`。
- **待按需读取路径**：
  - [dual-mode-vault.md](../specs/spike/dual-mode-vault.md)
  - [harness-hook-matrix.md](../specs/official/harness-hook-matrix.md)
- **验证入口**：
  - `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo run -- check && managit check`

## 未决风险与阻塞

- `M2` 全部 Vault 写入与冲突测试严禁触碰真实 `/Users/masterbee/Services/Google Drive/Mirrors/hive`，常规 `vault init` 严禁预建 `~/Documents/CoCo/Vault`。
- 双宿主运行期动态 Hook 实测留待 `M3` 安装 `manakit hook-guard` 后闭环。
