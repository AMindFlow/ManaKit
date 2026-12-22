---
summary: 记录 ManaKit M3.5.2 基线、M4 Track 2 冷启动与 macOS 发布工作流及验证入口。
read_when:
  - 了解 ManaKit 当前已交付的全部能力与安全边界结论
  - 查找当前仓库已确认的文档检查、Rust 构建、Vault 校验与适配器诊断命令入口
  - 后续迭代或跨仓联调前核对项目基线
---

# 当前状态

> 本文件采用缓更新策略，主要在阶段/里程碑切换、验证入口变更或阶段性风险调整时更新，不重复 [项目概述](overview.md) 中的长期信息。日常在途进度请直接从 [跨会话交接文档](../.agent/handoff.md)（或特性分支 `docs/.agent/handoffs/<branch-or-workpack>.md`）切入。

## 基线状态

- **当前阶段**：`M0`–`M3.5.2` 已全部完成（零依赖 Rust `manakit` CLI、版本化规范包、双模 `00~99` Vault 引擎、防 Leader 自锁与严格 protojson 的 `manakit hook-guard`、AGY 原生插件包 / Codex `.codex/config.toml`、四层双速知识同步模板、统一工作空间 `workspace_home` 派生与去硬编码整改全部落地并通过验证）。
- **默认分支**：`main`（遵循 GitHub Flow；特性开发在独立分支 / `git worktree` 中进行并经交叉审查后合入）。
- **开源/源码可用协议**：`MIT + NO CLAUDE License (MITNC-1.0)`（`Cargo.toml` 已声明 `license-file = "LICENSE"` 且无 `license = ...`，零外部 crate 依赖）。

## M4 Track 2 冷启动与发布

- [冷启动入口](../../README.md)对接 WorKernel `COLD_START.md`、独立 CLI 安装与 `CoCo Setup.app` 配置；双宿主技能模板补充 GUI、Cleanroom 和统一工作区指引。
- [macOS 发布工作流](../../.github/workflows/release.yml)构建 Apple Silicon / Intel 单二进制归档与 SHA256 清单，仅标签发布作业可写 Release；契约见 [MK-CLI-005](../specs/official/cli-core-migration.md#mk-cli-005-macos-冷启动与发布m4-track-2)。
- 当前为本地实现，尚未执行 GitHub 标签发布、双架构下载启动或 WorKernel GUI 联调，不表示 M4 全部完成。

## 默认知识库可读性

- [MK-CLI-006](../specs/official/cli-core-migration.md#mk-cli-006-默认知识库可读性)：`context sync` 与 attach 默认同步已实现，支持云/私库隔离、Git worktree 排除、只读镜像及三宿主启动指引；AGY 增加常驻插件规则，doctor 校验活动库可读性。
- 本地 fmt、Clippy、125 项测试及根目录 check 通过（0 errors / 0 warnings）。独立 GPT-6 Astra medium 动态复核通过；指定 AGY 跨模型审查因沙箱禁止日志写入及本地监听未能启动，门禁仍待完成。

## 阶段焦点

- 保持 `ManaKit` 与 `WorKernel` 跨仓双宿主端到端联调契约同步，持续维护零依赖、零漂移与 `MITNC-1.0` 合规红线。

## 未决决策与已知风险

- **保守准入原则**：`manakit adapter doctor` 对当前 `AGY 1.6.1` 与 `Codex CLI 0.174.0` 如实汇报 `native_tamed_admitted: false` 及 `track_a_mode: "workernel_managed"`，直至宿主原生钩子运行期 Fail-Closed 全条件正向证实。
- **真实用户 Vault 与隐私库保护**：真实用户知识库仅只读参考；`local_private_vault_path` 默认 `~/Documents/CoCo/Vault` 且按需惰性创建，平时绝不预建。

## 验证入口

- 文档防漂移检查：`managit check` 与 `cargo run -- check`
- 格式化、静态检查与测试：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`
- Vault 校验基准：`cargo test --test vault_init_and_check_tests`（参考库仅通过仓库祖先目录定位；写入均使用临时夹具）

## 下一步建议阅读

- 即时接手与总结：[跨会话交接文档](../.agent/handoff.md)
- 阶段目标与红测门禁：[项目路线图](roadmap.md)
- 已生效规格：[cli-core-migration.md](../specs/official/cli-core-migration.md)、[versioned-conventions.md](../specs/official/versioned-conventions.md)、[dual-mode-vault.md](../specs/official/dual-mode-vault.md)、[harness-taming-hooks.md](../specs/official/harness-taming-hooks.md)、[adapter-installer.md](../specs/official/adapter-installer.md)
