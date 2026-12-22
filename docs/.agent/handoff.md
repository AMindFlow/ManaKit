---
summary: 保存 ManaKit M3.5 基线与 M3.5.2 目录治理整改的本地交接及验证入口。
read_when:
  - 新会话冷启动接手 ManaKit 后续维护或与 WorKernel 跨仓联调
  - 核对 M0–M3 完整交付状态与验证命令
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前分支**：`main`（随 M3.5.2 PR 合入生效）
- **当前阶段**：`M0`–`M3.5.2` 全部完成
- **关联立项规格**：[coco_workernel_design_v2.2.2.md](../requirements/sources/coco_workernel_design_v2.2.2.md)
- **Checkpoint 来源**：手工提炼（M3.5.2 本地目录体系收敛与去硬编码整改收口，2026-12-22）

## 即时接手

- **已完成进展（`M0`–`M3.5.2` 全部闭环）**：
  - `M1`–`M3.5`：零依赖 Rust `manakit` CLI、双模 `00~99` Obsidian Vault 引擎、`manakit hook-guard`（Leader 非自锁 + AGY 严格 protojson）、AGY 原生插件包与 Codex `.codex/config.toml` 适配器、四层双速知识同步律全模板植入。
  - `M3.5.2`：统一 `resolve_workspace_paths`（`--workspace-home > COCO_WORKSPACE_HOME > config.json > ~/Documents/CoCo`）按需惰性派生 `Cloud`/`Vault`/`Codesktop`/`Cleanroom`；打通 `vault init` / `attach` / `adapter doctor` 统一主库优先级、双主库重叠与 `LOCAL_ONLY` 仓库落云库拒止、未规范化 `..` 穿越与控制字符防线；彻底清零 `src/` 与 `vault-template/**` 个人路径与旧版 `Codesktop` 硬编码并改用干净的 `{{CODE_PATH}}`（`CURRENT.md` `cd` 命令 POSIX 单引号安全转义）。
- **待按需读取路径**：
  - [dual-mode-vault.md](../specs/official/dual-mode-vault.md)
  - [adapter-installer.md](../specs/official/adapter-installer.md)
  - [two-speed-knowledge-sync.md](../specs/official/two-speed-knowledge-sync.md)
- **验证入口**：
  - `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo run -- check && managit check`

## 未决风险与阻塞

- `native_tamed_admitted` 依实测证据保守保持 `false`，Track-A 保持强制 `workernel_managed`；严禁预建 `~/Documents/CoCo/{Cloud,Vault,Codesktop,Cleanroom}` 或引入任何 Anthropic / Claude 依赖或调用（`MITNC-1.0`）。
