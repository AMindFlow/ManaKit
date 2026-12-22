# CLI 核心迁移与治理校验（`cli-core-migration`）

定义 `manakit` 零依赖 Rust CLI 从 `managit` 的平滑迁移契约、许可证声明、`manakit.toml` 项目契约及静态防漂移校验规则。

## MK-CLI-001 零外部依赖 Rust 底座与 `MITNC-1.0` 许可声明

- **要求** `Cargo.toml` 必须声明 `license-file = "LICENSE"` 且**不得**同时声明 `license = ...`；运行时二进制保持纯 Rust `std` 零外部 crate 依赖（`[dependencies]` 为空）；构建产出 `manakit` 主二进制并兼容以 `managit` 别名调用（按 `argv[0]` 平滑识别），内置 `init`、`finalize`、`check`、`remote probe/setup`、`conventions` 子命令（预留 `vault` 与 `adapter` 入口）。
- **来源** [AMindFlow/ManaKit#1](https://github.com/AMindFlow/ManaKit/issues/1) · M0/M1 · [v2.2.1 立项规格](../../requirements/sources/coco_workernel_design_v2.2.1.md) 第 2.1、4 部分。
- **验收** `cargo test` 全量通过；解析 `Cargo.toml` 验证无 `[dependencies]` 外部 crate 且含 `license-file = "LICENSE"`、不含 `license =`；`manakit --version` 与 `manakit --help` 返回 `0`。

## MK-CLI-002 嵌入式模板（`.tmpl` 无漂移）与 `managit` 兼容校验

- **要求** 仓库内 `project-template/{common,zh,en}/` 嵌入式 Markdown 模板以 `.tmpl` 后缀存放（由 `build.rs` 与外部模板加载器自动剥离 `.tmpl` 还原 `.md`），确保裸执行 `managit check`、`manakit check` 与 GitHub Actions `AMindFlow/managit@v0` 均以 `0 errors / 0 warnings` 通过；`manakit check` 保持对 `docs/requirements/sources/**` 不可变快照与 `docs/specs/{spike,official,superseded}/<dim>.md` 的 0 误报豁免。
- **来源** [AMindFlow/ManaKit#1](https://github.com/AMindFlow/ManaKit/issues/1) · M1。
- **验收** 集成测试分别以 `zh`、`en` 及自定义非内置语言渲染 `manakit init` / `manakit finalize`，并在渲染产物与 `ManaKit` 自身仓库上执行 `manakit check` 与 `managit check` 均返回 `0`（0 错误）。

## MK-CLI-003 `manakit.toml` 契约、`PRIVACY_TIER_CONFLICT` 门禁与惰性隐私库红线

- **要求** 支持解析并校验目标项目 `manakit.toml`（字段：`project_id`、`project_slug`、`manakit_version`、`privacy_tier` 取值 `cloud-ok` 或 `LOCAL_ONLY`、`specs_authority` 取值 `repo` 或 `vault`）；若 `manakit.toml` 与项目 `AGENTS.md` 声明的 `privacy_tier` 冲突，`manakit check` 必须报 `PRIVACY_TIER_CONFLICT` 并返回非零退出码；所有常规命令（`init`、`finalize`、`check`、`conventions`）严禁在磁盘预建 `local_private_vault_path`（默认 `<workspace_home>/Vault`，工作区默认 `~/Documents/CoCo`，严禁使用 `~/Vault-Local-Private`）。
- **来源** [AMindFlow/ManaKit#1](https://github.com/AMindFlow/ManaKit/issues/1) · [AMindFlow/ManaKit#3](https://github.com/AMindFlow/ManaKit/issues/3) · M1。
- **验收** 负向测试构造 `manakit.toml` 与 `AGENTS.md` 冲突的 `privacy_tier`，确认 `manakit check` 输出 `PRIVACY_TIER_CONFLICT` 且退出码非 `0`；验证在临时 `HOME`/`COCO_HOME` 下执行 `init` / `check` / `conventions install` 后 `Documents/CoCo/Vault` 与 `Vault-Local-Private` 均不存在。

## MK-CLI-004 工作区解析与目录惰性创建（M3.5.2）

- **来源** 项目 Owner 的 M3.5.2 目录治理整改要求。
- **要求** `vault init` 支持 `--workspace-home`，省略 `--vault` 时按[统一工作区契约](dual-mode-vault.md#mk-vault-004-统一工作区与零硬编码m352)解析主库；`vault check` 的 `--root` 继续默认为当前目录。`init`、`check`、`conventions` 不预建工作区的 Cloud/Vault/Codesktop/Cleanroom。
- **验收** 隔离临时目录测试验证各命令实际输出、副作用和默认路径；`cargo test`、`cargo clippy --all-targets -- -D warnings`、`manakit check` 通过，文档检查 0 errors / 0 warnings。

## 设计决定

- **选择 `.tmpl` 模板后缀**：在 `build.rs` 嵌入时剥离 `.tmpl`，使 `ManaKit` 自身仓库在不传 `--exclude` 参数时也能直接通过 `managit check` 与 `docs-check` CI，同时保留 `project-template/AGENTS.md` 作为合法受管目录规则文件。
- **零外部 crate**：延续 `managit` 的纯 `std` 设计，内置轻量 TOML/JSON/SHA-256（纯 Rust `std` 实现）解析，确保离线编译与跨平台单二进制分发无供应链风险。
