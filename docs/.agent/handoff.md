---
summary: 保存 ManaKit M2 完成与 M3 开工交接基线、双模 Vault 引擎交付清单与验证入口。
read_when:
  - 新会话冷启动接手 ManaKit M3 研发任务
  - 核对 M2 交付状态与进入 M3 的即时入口
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前分支**：`main`（随 M2 PR 合入生效）
- **当前阶段**：`M3`（双宿主 `Codex` + `AGY` 适配包与联调；`M0`、`M1`、`M2` 已完成）
- **关联立项规格**：[coco_workernel_design_v2.2.1.md](../requirements/sources/coco_workernel_design_v2.2.1.md)
- **Checkpoint 来源**：手工提炼（M2 结项收口，2026-12-22）

## 即时接手

- **已完成进展（`M2`）**：
  - 交付纯 Rust `std` 零外部依赖双模 `00~99` Obsidian Vault 引擎（`manakit vault init` / `manakit vault check`）与 1:1 嵌入式 `vault-template/*.tmpl`，支持非破坏升级、自定义 `--vault`、按需惰性 `--private-vault`、云盘拒止、三跳拓扑、零孤儿、`<=20` 行 Frontmatter、`_workernel/` 边界隔离、`LOCAL_ONLY_CLOUD_LEAK` / `PRIVACY_TIER_CONFLICT` 检出与纯 Rust P-256 ECDSA + RFC 8785 JCS `AP-*.json` 验签。
  - 晋升 [dual-mode-vault.md](../specs/official/dual-mode-vault.md) 至 `official/`，并冻结 M3 规格 [harness-taming-hooks.md](../specs/spike/harness-taming-hooks.md) 与 [adapter-installer.md](../specs/spike/adapter-installer.md)。
- **下一步直接动作（`M3` 开工）**：
  1. 在独立特性分支 / `git worktree` 按 M3 冻结规格先行编写独立 Rust 钩子与适配器测试。
  2. 实现 `manakit hook-guard --host <agy|codex>`、嵌入式 `adapters/{codex,agy}/` 与 `manakit attach / adapter install / adapter doctor`。
- **待按需读取路径**：
  - [harness-taming-hooks.md](../specs/spike/harness-taming-hooks.md)
  - [adapter-installer.md](../specs/spike/adapter-installer.md)
  - [harness-hook-matrix.md](../specs/official/harness-hook-matrix.md)
- **验证入口**：
  - `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo run -- check && managit check`

## 未决风险与阻塞

- `M3` 全部宿主适配安装与钩子测试严禁篡改用户 `$HOME` 全局配置或真实 `/Users/masterbee/Services/Google Drive/Mirrors/hive`。
- 严格执行 `MITNC-1.0` 零 Claude 红线，不在适配模板或源码中引用任何 Claude 宿主或模型。
