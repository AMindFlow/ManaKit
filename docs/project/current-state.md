---
summary: 记录 ManaKit M0–M4 与 Vault v2 双模对称架构结项基线、安全边界结论及验证入口。
read_when:
  - 了解 ManaKit 当前已交付的全部能力、Vault v2 契约与安全边界结论
  - 查找当前仓库已确认的文档检查、Rust 构建、Vault 校验与适配器诊断命令入口
  - 规划 M5 或跨仓联调前核对项目基线
---

# 当前状态

> 本文件采用缓更新策略，主要在阶段/里程碑切换、验证入口变更或阶段性风险调整时更新，不重复 [项目概述](overview.md) 中的长期信息。日常在途进度请直接从 [跨会话交接文档](../.agent/handoff.md)（或特性分支 `docs/.agent/handoffs/<branch-or-workpack>.md`）切入。

## 基线状态

- **当前阶段**：`M0`–`M4` 及 Vault v2 双模对称架构升级全部完成，进入 `M5` 演进规划阶段（`docs/specs/spike/` 已清空）。
- **默认分支**：`main`（遵循 GitHub Flow；特性开发在独立分支 / `git worktree` 中进行并经跨家交叉审查、CI 与 Merge Queue 合入）。
- **开源/源码可用协议**：`MITNC-1.0`（`Cargo.toml` 已声明 `license-file = "LICENSE"` 且无 `license = ...`，零外部 crate 依赖）。

## 已交付核心基线

- **Vault v2 纯编码双模对称基线**：[dual-mode-vault.md](../specs/official/dual-mode-vault.md) 锁定编码项目 `specs_authority = "repo"`（规格与路线图由 Git 仓库维护）；Vault 采用单根 `AGENTS.md`、`Dashboard.md`、`00 - 📪 Inbox/proposals/`、`10 - 🧠 Global/{README.md, preferences/, standards/, stack/, playbooks/}` 与项目 `README.md` / `pitfalls/<domain>.md` / `adr/` / `handoffs/CURRENT.md` / `inbox/`；Cloud 与本地私有库 `Vault/` 结构完全对称且物理隔离，静态校验器硬拒止遗留 v1 路径并强制零孤儿入链。
- **M4 冷启动发布与默认知识库可读基线**：`.github/workflows/release.yml` 负责 macOS 双架构归档与 SHA256 发布；`manakit context sync` 与 `attach` 自动生成并校验 Git 排除的只读 `.coco-context/` 镜像，配合 AGY 插件常驻 `rules/AGENTS.md` 与 `adapter doctor` 知识库诊断保障三宿主默认可读。
- **M1–M3.5.2 核心 CLI、Hook 与目录治理基线**：零依赖 Rust `manakit` CLI（兼容 `managit` 别名）、防 Leader 自锁与严格 protojson 的 `manakit hook-guard`、四层双速知识同步模板与 `workspace_home` 惰性派生零硬编码体系全量落地。

## 未决决策与已知风险

- **保守准入原则**：`manakit adapter doctor` 对当前 `AGY 1.6.1` 与 `Codex CLI 0.174.0` 如实汇报 `native_tamed_admitted: false` 及 `track_a_mode: "workernel_managed"`，直至宿主原生钩子运行期 Fail-Closed 全条件正向证实。
- **惰性目录与隐私保护**：`workspace_home` 下的 `Cloud`/`Vault`/`Codesktop`/`Cleanroom` 严格按需惰性创建；自动化测试一律在 `/tmp` 隔离运行，绝不向真实 Vault 写入测试夹具。

## 验证入口

- 文档防漂移检查：`cargo run -- check --root .`
- 格式化、静态检查与全量测试：`cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test`
- Vault 严格体检：`manakit vault check --root <vault> --strict`（本地私库加 `--allow-local-only`）

## 下一步建议阅读

- 即时接手与总结：[跨会话交接文档](../.agent/handoff.md)
- 阶段目标与 `M5` 规划：[项目路线图](roadmap.md)
- 已生效规格：[cli-core-migration.md](../specs/official/cli-core-migration.md)、[versioned-conventions.md](../specs/official/versioned-conventions.md)、[dual-mode-vault.md](../specs/official/dual-mode-vault.md)、[harness-taming-hooks.md](../specs/official/harness-taming-hooks.md)、[adapter-installer.md](../specs/official/adapter-installer.md)、[two-speed-knowledge-sync.md](../specs/official/two-speed-knowledge-sync.md)
