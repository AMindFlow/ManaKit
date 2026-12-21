---
summary: 保存 ManaKit 当前 M0 启动基线、已确认架构与协议红线、即时开工步骤与宿主适配待测项。
read_when:
  - 新会话（如 agy Orchestrator Carbon）冷启动接手 ManaKit 研发任务
  - 准备 git push 或切换工作包前更新跨会话交接 checkpoint
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前分支**：`main`
- **当前阶段**：`M0`（宿主 Hook 边界实测与迁移契约冻结）
- **关联立项规格**：[coco_workernel_design_v2.2.md](../requirements/sources/coco_workernel_design_v2.2.md)（总控目录同源副本：`../kickoff/coco_workernel_design.md` 及交互沙盘 `../kickoff/coco-workernel-demo.html`）
- **Checkpoint 来源**：立项初始化与远端建库基线（2026-12-21）

## 即时接手

- **已完成进展**：
  - 完成 `ManaKit` 仓库 `managit` 治理骨架初始化、`MITNC-1.0`（`MIT + NO CLAUDE`）协议落盘、`M0 -> M3` 路线图与 `MK-REQ-001`～`005` 需求登记，以及 `v2.2` 立项规格快照归档。
- **已确认硬约束（不可违背）**：
  - **许可证与零 Claude 红线**：仓库采用 [`LICENSE`](../../LICENSE)（`MITNC-1.0`）；后续建立 `Cargo.toml` 时必须使用 `license-file = "LICENSE"`（不得同时写 `license = ...`）；严禁调用任何 Claude / Anthropic 模型处理本仓代码、文档、Diff 或提示词。
  - **多模型编排与审查**：由 `agy`（`Orchestrator (Carbon)`）自主调度 `codex`（`gpt-6.2-sol` high / `gpt-6-astra` medium，独立 `git worktree` + `sandbox: "workspace-write"`，禁用 `fullAuto`）与 `agy` 子代理并行工作；`agy` 产出的实质变更必须经本地 `codex` MCP（`model: "gpt-6-astra"`, `reasoningEffort: "medium"`, `sandbox: "read-only"`）审阅，`codex` 产出的实质变更必须经独立只读 `gemini-4-neon-high` 异家审阅。
  - **只读提取与真实 Vault 保护**：`/Users/masterbee/Codesktop/skills/managit` 仅作只读提取源；`/Users/masterbee/Services/Google Drive/Mirrors/hive` 仅作只读结构参考，严禁向真实 Vault 写入测试数据。
- **下一步直接动作（`M0` 开工第一步）**：
  1. 阅读 [项目路线图](../project/roadmap.md) 与 [v2.2 立项规格](../requirements/sources/coco_workernel_design_v2.2.md) 第 2.3、3.2、4.2、5 部分。
  2. 配合 `WorKernel` `M0` 探针，实测本机 `Codex` 与 `AGY` 的 Hook 拦截与 `SubagentStop` 回执净化边界，形成宿主准入矩阵。
  3. 在独立特性分支 / `git worktree` 中起草 `M1` `managit -> manakit` Rust CLI 迁移规格与 `M2` 双模 `00~99` `manakit vault init/check` 规格。
- **待按需读取路径**：
  - [AGENTS.md](../../AGENTS.md)
  - [项目概述](../project/overview.md)
  - [项目路线图](../project/roadmap.md)
  - [需求总览](../requirements/overview.md)
- **验证入口**：
  - 文档防漂移检查：`managit check`

## 未决风险与阻塞

- `Codex` 与 `AGY` 当前宿主版本的 `SubagentStop` 回执替换实测结果待 `M0` 探针输出后锁定。
