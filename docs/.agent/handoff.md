---
summary: 保存 ManaKit M0 完成与 M1 开工交接基线、双宿主实测结论与下一步动作。
read_when:
  - 新会话冷启动接手 ManaKit M1 研发任务
  - 核对 M0 宿主矩阵交付与进入 M1 的即时入口
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前分支**：`main`（随 M0 PR 合入生效）
- **当前阶段**：`M1`（`manakit` 核心 CLI 迁移与通用规范包；`M0` 宿主 Hook 实测与契约冻结已完成）
- **关联立项规格**：[coco_workernel_design_v2.2.1.md](../requirements/sources/coco_workernel_design_v2.2.1.md)
- **Checkpoint 来源**：手工提炼（M0 结项收口，2026-12-22）

## 即时接手

- **已完成进展（`M0`）**：
  - 同步刷新权威 `v2.2.1` 快照，登记 GitHub Issues `#1`–`#5`。
  - 结合 `WorKernel` M0 实测，冻结并晋升 [harness-hook-matrix.md](../specs/official/harness-hook-matrix.md)（锁定 `AGY 1.6.1` 与 `Codex CLI 0.174.0` 的 Track-A 自动升档边界与 `manakit hook-guard` 协议）。
  - 在 `docs/specs/spike/` 冻结 `M1/M2` 三份规格（`cli-core-migration.md`、`versioned-conventions.md`、`dual-mode-vault.md`）。
- **下一步直接动作（`M1` 开工）**：
  1. 在独立特性分支 / `git worktree` 中按 `M1` 两份 `spike/` 规格先编写独立 Rust 集成测试。
  2. 只读参考 `/Users/masterbee/Codesktop/skills/managit`，实现 `Cargo.toml`（`license-file = "LICENSE"`，零外部依赖）、`build.rs`（`.tmpl` 剥离）、`src/` 与 `conventions/`。
- **待按需读取路径**：
  - [harness-hook-matrix.md](../specs/official/harness-hook-matrix.md)
  - [cli-core-migration.md](../specs/spike/cli-core-migration.md)
  - [versioned-conventions.md](../specs/spike/versioned-conventions.md)
  - [dual-mode-vault.md](../specs/spike/dual-mode-vault.md)
- **验证入口**：
  - 文档防漂移检查：`managit check`

## 未决风险与阻塞

- `M0` 已完成二进制内嵌 Schema 探测与保守准入冻结（`runtime_hook_execution_verified = false`）；`AGY 1.6.1` 工作区钩子 Fail-Open，且两宿主的四项运行期动态门禁（全工具覆盖、宿主 TOCTOU、transcript 隔离与 `Codex` 钩子崩溃语义）留待 `M3` 安装 `manakit hook-guard` 后动态实测解锁，在此之前默认保守路由 `workernel_managed`。
- `M1` 须确保 `Cargo.toml` 不含 `license = ...` 字段、嵌入式模板使用 `.tmpl` 后缀保证裸 `managit check` 零错误，且绝不预建 `local_private_vault_path`。
