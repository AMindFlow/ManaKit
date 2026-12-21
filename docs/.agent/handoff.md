---
summary: 保存 ManaKit M0–M3 全量结项基线、双宿主适配包交付清单与验证入口。
read_when:
  - 新会话冷启动接手 ManaKit 后续维护或与 WorKernel 跨仓联调
  - 核对 M0–M3 完整交付状态与验证命令
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前分支**：`main`（随 M3 PR 合入生效）
- **当前阶段**：`M0`–`M3` 全部完成
- **关联立项规格**：[coco_workernel_design_v2.2.1.md](../requirements/sources/coco_workernel_design_v2.2.1.md)
- **Checkpoint 来源**：手工提炼（M3 结项收口，2026-12-22）

## 即时接手

- **已完成进展（`M0`–`M3` 全部闭环）**：
  - `M1`：零依赖 Rust `manakit` CLI（`init/finalize/check/remote/conventions` + `managit` 别名）。
  - `M2`：双模 `00~99` Obsidian Vault 引擎（`manakit vault init/check`，1:1 对齐 `check_vault.py --strict`、`_workernel/` 边界、惰性 `LOCAL_ONLY` 隔离与 ECDSA P-256 JCS `AP-*.json` 验签）。
  - `M3`：纯 Rust `manakit hook-guard --host <agy|codex>`、嵌入式 `adapters/{codex,agy}/` 模板包与 `manakit attach` / `manakit adapter install` / `manakit adapter doctor`；晋升 [harness-taming-hooks.md](../specs/official/harness-taming-hooks.md) 与 [adapter-installer.md](../specs/official/adapter-installer.md) 至 `official/`（`docs/specs/spike/` 已清空）。
- **待按需读取路径**：
  - [harness-taming-hooks.md](../specs/official/harness-taming-hooks.md)
  - [adapter-installer.md](../specs/official/adapter-installer.md)
  - [dual-mode-vault.md](../specs/official/dual-mode-vault.md)
- **验证入口**：
  - `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo run -- check && managit check`

## 未决风险与阻塞

- `native_tamed_admitted` 依实测证据保守保持 `false`，Track-A 保持强制 `workernel_managed`；严禁引入任何 Anthropic / Claude 依赖或引用（`MITNC-1.0`）。
