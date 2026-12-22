---
summary: 保存 ManaKit M0–M3 全量结项基线、双宿主适配包交付清单与验证入口。
read_when:
  - 新会话冷启动接手 ManaKit 后续维护或与 WorKernel 跨仓联调
  - 核对 M0–M3 完整交付状态与验证命令
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前分支**：`main`（随 M3.5 PR 合入生效）
- **当前阶段**：`M0`–`M3.5` 全部完成
- **关联立项规格**：[coco_workernel_design_v2.2.2.md](../requirements/sources/coco_workernel_design_v2.2.2.md)
- **Checkpoint 来源**：手工提炼（M3.5 人类首次试用收口，2026-12-22）

## 即时接手

- **已完成进展（`M0`–`M3.5` 全部闭环）**：
  - `M1`–`M3`：零依赖 Rust `manakit` CLI、双模 `00~99` Obsidian Vault 引擎、`manakit hook-guard`、`manakit attach / adapter install / adapter doctor`。
  - `M3.5`：AGY 原生插件包（`.agents/plugins/coco-workernel/{plugin.json,mcp_config.json,hooks.json,skills/coco-workernel/SKILL.md}`，命名 Hook + 扁平 `SessionStart`/`Stop`）、Codex `.codex/config.toml`、`hook-guard` AGY 严格 protojson 输出与 Leader 主会话非自锁防护、四层双速知识同步律与《四类即时知识同步回执》全模板植入；晋升 [adapter-installer.md](../specs/official/adapter-installer.md)、[harness-taming-hooks.md](../specs/official/harness-taming-hooks.md) 与 [two-speed-knowledge-sync.md](../specs/official/two-speed-knowledge-sync.md) 至 `official/`（`docs/specs/spike/` 已清空）。
- **待按需读取路径**：
  - [adapter-installer.md](../specs/official/adapter-installer.md)
  - [harness-taming-hooks.md](../specs/official/harness-taming-hooks.md)
  - [two-speed-knowledge-sync.md](../specs/official/two-speed-knowledge-sync.md)
- **验证入口**：
  - `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo run -- check && managit check`

## 未决风险与阻塞

- `native_tamed_admitted` 依实测证据保守保持 `false`，Track-A 保持强制 `workernel_managed`；严禁引入任何 Anthropic / Claude 依赖或引用（`MITNC-1.0`）。
