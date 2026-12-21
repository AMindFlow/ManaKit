# 双宿主适配包、项目挂载与诊断（`adapter-installer`）

定义 `M3` 阶段 `adapters/codex/` 与 `adapters/agy/` 嵌入式适配资产，以及 `manakit attach`、`manakit adapter install`、`manakit adapter doctor` 三个面向双宿主联调的一键运维命令。

## MK-ADAPT-001 嵌入式 `adapters/codex/` 与 `adapters/agy/` 资产包

- **要求**：
  1. 在仓库根目录维护 `adapters/codex/` 与 `adapters/agy/`，全部模板采用 `.tmpl` 后缀并通过 `build.rs` 编译期嵌入 `manakit` 二进制，确保裸跑 `manakit check` 与 `managit check` 零排除、零警告通过：
     - **`adapters/codex/`**：
       - `hooks.json.tmpl`：注册 `PreToolUse`、`SubagentStart`、`SubagentStop` 钩子指向 `manakit hook-guard --host codex`。
       - `config.toml.tmpl`：提供 `workernel-mcp` stdio MCP server 配置片段与受控 sandbox socket 约定。
       - `SKILL.md.tmpl`：精简宿主接入规范（Leader 调度三轨、经 `WorKernel` MCP 交互、`MITNC-1.0` 零 Claude 红线、禁止直写 `_workernel/`）。
     - **`adapters/agy/`**：
       - `hooks.json.tmpl`：注册 `PreToolUse`、`PostToolUse`、`SessionStart`、`Stop` 钩子指向 `manakit hook-guard --host agy`。
       - `mcp_config.json.tmpl`：注册 `workernel` stdio MCP server（命令 `workernel-mcp`）。
       - `subagents/{track-a-oracle,track-b-business,track-c-cicd}.md.tmpl`：三轨角色定义，明确 `Track-A` 强制经 `workernel_managed` 运行。
       - `SKILL.md.tmpl`：精简 AGY 宿主接入规范。
  2. 所有模板文件严禁包含任何 Anthropic / Claude 模型标识或路由指令（严格遵守 `MITNC-1.0`）。
- **来源**：[AMindFlow/ManaKit#5](https://github.com/AMindFlow/ManaKit/issues/5) · M3。
- **验收**：嵌入式资产覆盖 `codex` 与 `agy` 全套文件；源码与模板不含任何 Claude 引用；裸跑 `manakit check` 通过。

## MK-ADAPT-002 `manakit attach` 项目挂载与隐私分层配置

- **要求**：
  1. 提供 `manakit attach --repo <path> --project-slug <slug> --vault <path> [--project-id <id>] [--privacy-tier <cloud-ok|LOCAL_ONLY>] [--private-vault <path>] [--specs-authority <repo|vault>]`（CLI 兼容 `--privacy-tier local-only` 别名并规范化持久化为 `LOCAL_ONLY`）。
  2. 在目标仓库写入/更新规范化的 `manakit.toml`（强制包含 `project_slug`、`vault_path`、`privacy_tier` 严格取 `"cloud-ok"` 或 `"LOCAL_ONLY"` 以对齐 `src/check.rs` 与 `src/vault_check.rs`，以及 `specs_authority` 取 `"repo"` 或 `"vault"`，可选 `project_id` 与 `local_private_vault_path`）；在 `cloud-ok` 模式下校验主 Vault 结构合法且绝不触碰或预建 `~/Documents/CoCo/Vault`；仅当 `privacy_tier == "LOCAL_ONLY"` 时校验 `local_private_vault_path` 非云盘且非 `~/Vault-Local-Private` 并按需惰性初始化私有 Vault。
  3. 拒绝在目标路径或祖先存在符号链接劫持的情况下写入配置，并兼容存量 `manakit.toml` 非破坏刷新。
- **来源**：[AMindFlow/ManaKit#5](https://github.com/AMindFlow/ManaKit/issues/5) · M3。
- **验收**：常规 `cloud-ok` 项目执行 `manakit attach` 后 `manakit check` 与 `manakit vault check --repo <repo>` 均通过且不创建 `~/Documents/CoCo/Vault`；`LOCAL_ONLY` 项目拒绝云盘路径并按需初始化独立私有 Vault。

## MK-ADAPT-003 `manakit adapter install` 与 `manakit adapter doctor`

- **要求**：
  1. `manakit adapter install --host <codex|agy|all> --target <repo> [--manakit-bin <path>] [--workernel-mcp-bin <path>] [--force]`：
     - 将对应宿主模板渲染安装至目标仓库：
       - `codex`：`<repo>/.codex/hooks.json`、`<repo>/.codex/coco-workernel.toml`、`<repo>/.codex/skills/coco-workernel/SKILL.md`
       - `agy`：`<repo>/.agents/hooks.json`、`<repo>/.agents/mcp_config.json`、`<repo>/.agents/agents/{track-a-oracle,track-b-business,track-c-cicd}.md`、`<repo>/.agents/skills/coco-workernel/SKILL.md`
     - 默认非破坏安装：若目标文件已存在且内容不同而未传 `--force`，报错拒绝静默覆盖（幂等重复安装相同内容直接成功）；全程拒绝符号链接目标写入。
  2. `manakit adapter doctor --target <repo> [--host <codex|agy|all>] [--json]`：
     - 诊断目标仓库已安装的 `codex` / `agy` 适配文件完整性、JSON/TOML 语法与 `manakit hook-guard` 引用、`manakit.toml` 合法性、以及宿主可执行命令可达性。
     - 如实输出每宿主的 `native_tamed_admitted` 保守结论与 `track_a_mode: "workernel_managed"`，不伪造未验证的准入绿灯；发现缺失或损坏配置时返回非零退出码并在 `--json` 中列出结构化诊断条目。
- **来源**：[AMindFlow/ManaKit#5](https://github.com/AMindFlow/ManaKit/issues/5) · M3。
- **验收**：在临时隔离仓库执行 `manakit adapter install --host all` 后，`manakit adapter doctor --target <repo> --json` 退出码 `0` 且全部条目为 `ok`；故意破坏 `.codex/hooks.json` 后 `doctor` 返回非零并精准报错。

## 设计决定

- **隔离安装不篡改用户全局配置**：`adapter install` 默认仅写入目标仓库内的 `.codex/` 与 `.agents/`，绝不静默改写用户 `$HOME` 下的全局配置，确保多项目隔离与可回滚性。
