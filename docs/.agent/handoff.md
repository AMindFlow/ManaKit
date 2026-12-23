---
summary: 保存 ManaKit M0–M4 与 Vault v2 双模对称架构升级后的主线基线、验证入口及 M5 交接清单。
read_when:
  - 新会话冷启动接手 ManaKit 后续维护、M5 演进或与 WorKernel 跨仓联调
  - 核对 M0–M4、Vault v2 交付状态、协作偏好与验证命令入口
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前分支**：`main`（随 Vault v2 与 M5 路线图 PR 合入生效）
- **当前阶段**：`M0`–`M4` 与 Vault v2 双模对称架构升级全部完成，进入 `M5` 演进规划阶段
- **关联立项规格**：[coco_workernel_design_v2.2.2.md](../requirements/sources/coco_workernel_design_v2.2.2.md)
- **Checkpoint 来源**：手工提炼（Vault v2 升级、hive 知识库迁移与 M5 交接准备，2026-12-23）

## 即时接手

- **已完成进展（`M0`–`M4` + Vault v2 全部闭环）**：
  - `M1`–`M3.5.2`：零依赖 Rust `manakit` CLI、版本化规范包、`manakit hook-guard`（Leader 非自锁 + AGY 严格 protojson）、AGY 原生插件包与 Codex `.codex/config.toml` 适配器、四层双速知识同步律全模板植入、统一 `workspace_home` 惰性派生目录治理与零个人路径硬编码整改。
  - `M4`：交付 `.github/workflows/release.yml` 双架构 macOS 发布工作流、`manakit context sync`（`attach` 自动同步三跳只读 `.coco-context/` 并以 `commondir/info/exclude` + `git ls-files`/`check-ignore` Fail-Closed 保障 Git 洁净）、AGY 常驻 `rules/AGENTS.md` 插件规则及 `adapter doctor` 知识库可读性诊断。
  - **Vault v2（纯编码项目 + 双模对称）**：`attach`/`check` 锁定 `specs_authority = "repo"`；全新 [vault-template](../../vault-template) 移除 `wiki/`、`wiki/specs/`、`wiki/roadmap.md`、单文件 `pitfalls.md`、`00-Index.md` 及 12 份子目录 `AGENTS.md`，整库仅留唯一根 `AGENTS.md`；项目采用 `README.md`（`project_hub`）+ 分领域 `pitfalls/<domain>.md` + `adr/` + `handoffs/CURRENT.md` + `inbox/`；`--new-private-project` 初始化完整对称的本地私有库（含独立 `10 - 🧠 Global/` 与 `00 - 📪 Inbox/proposals/`）；`vault check --strict` 硬拒止遗留 v1 路径并校验分片主题入链。
- **下一阶段建议任务（`M5`）**：
  1. 在 `docs/specs/spike/` 冻结并落地 **低风险小改快通道（Lightweight Fast-Path）**：在治理模板与 `manakit` 工作流中明确区分“日常小改本地快速直交”与“正式合入 `main` 完整 PR/CI/Merge Queue 门禁”（协作偏好已晋升至 `hive` `10 - 🧠 Global/preferences/collaboration-workflow.md`）。
  2. 在全新 Mac 验证 GitHub Release 产物冷启动下载与 `WorKernel` `CoCo Setup.app` 全流程联调。
- **待按需读取路径**：
  - [roadmap.md](../project/roadmap.md)
  - [dual-mode-vault.md](../specs/official/dual-mode-vault.md)
  - [adapter-installer.md](../specs/official/adapter-installer.md)
  - [two-speed-knowledge-sync.md](../specs/official/two-speed-knowledge-sync.md)
- **验证入口**：
  - `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo run -- check --root .`

## 未决风险与阻塞

- `native_tamed_admitted` 依实测证据保守保持 `false`，Track-A 保持强制 `workernel_managed`；严禁预建 `~/Documents/CoCo/{Cloud,Vault,Codesktop,Cleanroom}` 并严格遵守 `MITNC-1.0`（仅使用 Gemini / Codex 路由）。
- 协作偏好（待 `M5` 正式工具化）：当前 `main` 分支合入仍严格遵循 [git.md](../workflow/git.md) 的 PR / CI / Merge Queue 门禁；用户明确要求日常小修小改先在本地快速完成交付，待其指示“正式合入 `main`”时再走完整合入门禁。
