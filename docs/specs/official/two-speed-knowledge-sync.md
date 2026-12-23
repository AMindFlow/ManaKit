# 维度规格：四层双速知识同步规范模板（M3.5）

- **来源**：`MK-REQ-002` / `MK-REQ-003` / `MK-REQ-005`（`M3.5` 扩展）、`docs/requirements/sources/coco_workernel_design_v2.2.2.md` §2.5 第 5 条
- **状态**：`official`（`M3.5` 验收生效，项目 Owner 本轮批准 Vault v2 调整）

## 1. 目标与四层协同落点

将“双速知识同步律（即时同步 vs 延后同步）”与《四类即时知识同步回执》系统化植入 `ManaKit` 全部模板与规范资产，避免高价值人类偏好、踩坑经验、规格变更与规范更改拖延到会话末尾被上下文压缩吞噬，同时消除单会话编码时高频刷新 `handoff.md` 的摩擦。

## 2. 验收条目（AC）

1. **`MK-SYNC-001`（第 1 层常驻视野层）**：
   - `project-template/common/AGENTS.md.tmpl` 必须内置简洁清晰的 `Two-Speed Knowledge Sync` 章节，明确列举：
     - 4 类**即时同步项**（出现当轮立即落盘）：Human preferences/corrections（`00 - 📪 Inbox/proposals/`）、Verified pitfalls & architectural trade-offs（`20 - 🚀 Projects/<slug>/inbox/`，目标 `pitfalls/<domain>.md` 或 `adr/`）、Spec changes（业务 Git 仓库 `docs/specs/`，编码项目固定 `specs_authority = "repo"`）、Convention/workflow changes（`AGENTS.md` / `docs/workflow/`，跨项目个人通用规范同步提报活动库全局 `proposals/`）；
     - **延后同步项**（仅在转手交接、跨设备切换、会话收尾或里程碑切换时更新）：`docs/.agent/handoff.md`、`handoffs/CURRENT.md`、`docs/project/{current-state,overview}.md`；
     - 交付报告强制附带 **Four-Category Immediate Sync Receipt（《四类即时知识同步回执》）**，无新增须显式标注 `none`。
   - `adapters/codex/SKILL.md.tmpl` 与 `adapters/agy/SKILL.md.tmpl` 必须植入双速同步规则、《四类即时知识同步回执》要求及 `vault.propose` 受控提案通道指引。

2. **`MK-SYNC-002`（第 2 层按需细则层与 Vault 模板对齐）**：
   - `project-template/{zh,en}/docs/.agent/conventions/docs.md.tmpl` 必须明确拆分即时同步与延后同步边界，并在完成证据补充中要求《四类即时知识同步回执》 / `Four-Category Immediate Sync Receipt`。
   - `project-template/{zh,en}/docs/.agent/conventions/handoff.md.tmpl` 必须明确 `handoff.md` / `CURRENT.md` 属于延后同步项（仅在转手交接、推送收口、离场打卡或里程碑切换时更新），日常单会话编码无需每轮刷写。
   - `conventions/sdd.md` 与 `vault-template/AGENTS.md.tmpl` 必须同步体现双速同步律、`LOCAL_ONLY` 私库独立的 `10 - 🧠 Global/` 与 `00 - 📪 Inbox/proposals/`，硬阻断写入云库及云同步目录，并使用 `vault.propose` 受控写入原语。根协议与全局 `10 - 🧠 Global/README.md`、项目 `README.md` 共同路由知识；项目路线图在 Git 仓库 `docs/project/roadmap.md` 维护。

3. **`MK-SYNC-003`（零破坏与模板体检门禁）**：
   - 更新后 `manakit init` 生成的中英文项目文档仍以 0 errors / 0 warnings 通过 `manakit check`（遵守 `<=150` / `<=300` 行软预算与 `<=20` 行 Frontmatter 门禁）。
   - 更新后 `manakit vault init` 生成的云库与私库分别通过 `manakit vault check --strict`、`manakit vault check --allow-local-only --strict`，均为 0 errors / 0 warnings。

## 设计决定

- 四层协同架构中，第 1–3 层由 `ManaKit` 嵌入模板与版本化规范包静态承载，第 4 层（`vault.propose`）由 `WorKernel` CLI 与 `workernel-mcp` 提供强校验与 `RENAME_EXCL` 原子写入实现，两仓契约对齐。
