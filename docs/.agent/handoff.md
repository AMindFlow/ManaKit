---
summary: 保存 ManaKit M3.5.2 基线与 M4 Track 2 冷启动、macOS 发布工作流的本地交接。
read_when:
  - 新会话冷启动接手 ManaKit 后续维护或与 WorKernel 跨仓联调
  - 核对 M0–M3 完整交付状态与验证命令
---

# 跨会话交接文档

> 维护规范见 [交接与续作规范](conventions/handoff.md)，特性分支与并行 worktree 请在 `docs/.agent/handoffs/<branch-or-workpack>.md` 隔离维护并在 PR 合入前清理。

## 基线信息

- **当前工作包**：M4 Track 2 独立 worktree；按本轮明确要求更新此交接文件，不执行 commit / push。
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

## M4 Track 2 接手

- 契约：[MK-CLI-005](../specs/official/cli-core-migration.md#mk-cli-005-macos-冷启动与发布m4-track-2)；用户入口：[README](../../README.md)；发布定义：[release.yml](../../.github/workflows/release.yml)。
- 技能源文件实际为 `adapters/{codex,agy}/SKILL.md.tmpl`，安装时生成 `SKILL.md`；保留既有断言并补充冷启动覆盖。
- 验证命令：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`cargo run -- check`。
- 本地验证：fmt、Clippy、115 项测试全部通过；`cargo run -- check` 为 `Checked 41 Markdown files (23 managed): 0 error(s), 0 warning(s).`。
- 独立审查：指定 AGY 模型启动因沙箱日志写入与本地监听权限被拒而失败，跨模型门禁仍未满足；独立 GPT-6 Astra medium 只读静态复核未发现待修复缺陷（基线 `722d6ce` 与本工作包 diff），不替代跨模型审查。
- 发布与上游验证尚待执行：GitHub 双架构构建、Release 上传、下载启动与 WorKernel GUI 联调；上游冷启动 URL 本次无法通过网页工具读取。
- 本次新增内容未包含禁用名称或个人路径；全仓零出现约束尚未满足，许可证、原始需求快照与规则仍有既存引用，未擅改许可证或不可变来源。

## 默认知识库可读性接手

- 已实现 [MK-CLI-006](../specs/official/cli-core-migration.md#mk-cli-006-默认知识库可读性)：镜像同步、attach opt-out、双 Git 布局排除、隐私隔离、只读权限、AGY 常驻规则与 doctor/Leader 检查。保留原有及并行冷启动改动，未 commit / push。
- 独立测试会话只接收公开契约与既有测试，在 `/tmp` 编写后整合；独立 GPT-6 Astra medium 只读审查实际 diff 并运行 10 项新集成测试，修复并回放 macOS 禁区大小写绕过，全部通过。
- 本地执行 `cargo fmt --all && cargo clippy --all-targets -- -D warnings && cargo test`：125 项通过；`target/debug/manakit check --root .`：41 文件、23 受管，0 errors / 0 warnings。动态验证使用临时合成库，未安装到真实宿主或读取真实知识库。
- 指定 `agy --model gemini-4-neon-high --output-format json -p ...` 启动失败（沙箱日志写入和 localhost bind 被拒）；跨模型门禁未满足，不以同模型复核替代。高风险隐私边界仍待人工验收。

## 未决风险与阻塞

- `native_tamed_admitted` 依实测证据保守保持 `false`，Track-A 保持强制 `workernel_managed`；严禁预建 `~/Documents/CoCo/{Cloud,Vault,Codesktop,Cleanroom}` 或引入任何 Anthropic / Claude 依赖或调用（`MITNC-1.0`）。
