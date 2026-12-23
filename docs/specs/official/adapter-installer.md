# 维度规格：宿主适配器安装与诊断（M3.5 真宿主插件包与发现修正）

- **来源**：`MK-REQ-005`（`M3.5` 收口）、`docs/requirements/sources/coco_workernel_design_v2.2.2.md`、`agy-customizations/docs/{hooks,mcp_servers,plugins}.md`、`codex-cli 0.174.0` 实测配置加载路径
- **状态**：`official`（`M3.5` 验收生效，项目 Owner 本轮批准 Vault v2 调整）

## 1. 目标与核心变更

消除 M3 宿主挂载文件与真实宿主（`Antigravity (AGY) 1.6.1+`、`Codex CLI 0.174.0+`）配置发现机制的差异，确保目标项目运行 `manakit adapter install` 后无需手工拼装配置即可被真实宿主自动发现并加载 `workernel` MCP 服务、`hook-guard` 钩子与接入技能。

## 2. 验收条目（AC）

1. **`MK-ADAPT-001`（AGY 原生插件包布局与命名 Hook 规范）**：
   - `manakit adapter install --host agy --target <repo>` 仅写入目标仓库内以下受控文件（严禁污染 `~/.gemini` 或 `$HOME` 全局配置）：
     - `.agents/plugins/coco-workernel/plugin.json`：包含合法 JSON 对象与 `"name": "coco-workernel"`（不得含 `"disabled": true`）。
     - `.agents/plugins/coco-workernel/mcp_config.json`：包含 `{"mcpServers":{"workernel":{"command":"{{WORKERNEL_MCP_BIN}}","args":[]}}}`，确保 AGY 通过原生插件发现机制自动加载 `workernel` stdio MCP server。
     - `.agents/plugins/coco-workernel/hooks.json`：严格符合 AGY `hooks.json` 规范——顶层采用具名 Hook 键 `{"coco-workernel": {...}}`（严禁裸顶层 `"hooks"` 键）：
       - `PreToolUse` 与 `PostToolUse` 使用分组数组 `[{"matcher":"*","hooks":[{"type":"command","command":"{{MANAKIT_BIN}} hook-guard --host agy"}]}]`；
       - `SessionStart` 与 `Stop` 使用扁平 handler 数组 `[{"type":"command","command":"{{MANAKIT_BIN}} hook-guard --host agy"}]`（严禁包裹 `matcher`/`hooks`）。
     - `.agents/plugins/coco-workernel/skills/coco-workernel/SKILL.md`：包含 `MITNC-1.0`、三轨隔离策略、双速知识同步律、`《四类即时知识同步回执》` 及 AGY 启用步骤。
     - `.agents/agents/{track-a-oracle,track-b-business,track-c-cicd}.md`：工作区三轨子代理定义。
   - 不再在 `.agents/hooks.json` 重复写入同一套 Hook，避免与插件内 `hooks.json` 叠加触发重复执行。

2. **`MK-ADAPT-002`（Codex 项目级可发现配置布局）**：
   - `manakit adapter install --host codex --target <repo>` 写入目标仓库内受控文件：
     - `.codex/hooks.json`：`{"hooks":{"PreToolUse":[...],"SubagentStart":[...],"SubagentStop":[...]}}`，每项通过 `matcher: "*"` 与 `hooks` 数组指向 `{{MANAKIT_BIN}} hook-guard --host codex`。
     - `.codex/config.toml`：写入项目级 `[mcp_servers.workernel]`（`command = "{{WORKERNEL_MCP_BIN}}"`, `args = []`），使受信任项目直接被 Codex CLI 自动加载，无需手工拷贝临时文件名。
     - `.codex/skills/coco-workernel/SKILL.md`：包含 `MITNC-1.0`、三轨隔离策略、双速知识同步律、`《四类即时知识同步回执》` 及一键启用说明（信任仓库自动加载 `.codex/config.toml` 或可选 `codex mcp add workernel -- workernel-mcp`）。
   - 若目标文件已存在且内容与模板不一致，未传 `--force` 时返回非零并保留原文件；传入 `--force` 时原子替换。拒绝任何符号链接路径。

3. **`MK-ADAPT-003`（`manakit attach` 与 `manakit adapter doctor` 真宿主结构校验）**：
   - `manakit attach --repo <path> --project-slug <slug>` 支持可选 `--vault`、`--private-vault`、`--workspace-home` 和 `--specs-authority <repo>`。CoCo 仅面向编码项目，`specs_authority` 只接受 `repo`，规格和路线图的唯一权威位置分别为 Git 仓库 `docs/specs/`、`docs/project/roadmap.md`。主库优先级为 CLI `--vault` > 既有 `manakit.toml` 的 `vault_path` > 配置解析结果（详见[统一工作区契约](dual-mode-vault.md#mk-vault-004-统一工作区与零硬编码m352)）。既有相对绑定按项目根解析。
   - `LOCAL_ONLY` 隐私库优先级为 CLI `--private-vault` > 既有 `local_private_vault_path` > 配置解析结果；仅此模式惰性创建完整对称隐私库，拥有独立的 `10 - 🧠 Global/`、`00 - 📪 Inbox/proposals/`，拒绝向云库或云同步目录写入及同步。`cloud-ok` 校验选定主库必需的 `AGENTS.md`、`Dashboard.md`、`10 - 🧠 Global/README.md`、`20 - 🚀 Projects/`，并执行严格 Vault 校验，不创建任何其他工作区目录；缺省主库未初始化时返回 `Invalid vault: missing AGENTS.md`。
   - 适配器首次读取库根协议、`10 - 🧠 Global/README.md`、项目 `README.md`、`pitfalls/README.md`、`handoffs/CURRENT.md`；阅读路径可进入全局知识区、项目踩坑和 `adr/`。使用 `vault.read` 或仓库只读镜像 `.coco-context/INDEX.md` 实现三跳披露。
   - attach 和 doctor 都拒绝隐私库与实际主库或配置主库重叠；doctor 可用 `--workspace-home` 指定同一工作区边界，保持只读。
   - `manakit adapter doctor --target <repo> [--host <codex|agy|all>] [--workspace-home <path>] [--json]` 必须只读校验（不执行配置中的外部命令）：
     - 校验 `manakit.toml` 及对应 Vault 目录合法性，拒绝非 `repo` 的 `specs_authority`；
     - 对 `agy`：校验 `.agents/plugins/coco-workernel/plugin.json`（合法 JSON、非空 `name`、未 `disabled: true`）、`mcp_config.json`（`mcpServers.workernel.command` 可执行）、`hooks.json`（严格校验顶层具名 Hook 对象而非裸 `"hooks"`、`PreToolUse`/`PostToolUse` 分组结构、`SessionStart`/`Stop` 扁平 handler 数组且指向 `hook-guard --host agy`）、`SKILL.md` 与 `.agents/agents/track-*.md`；
     - 对 `codex`：校验 `.codex/hooks.json`、`.codex/config.toml`（`[mcp_servers.workernel]` 可执行）与 `.codex/skills/coco-workernel/SKILL.md`；
     - 任一结构退化（例如 AGY `hooks.json` 退化为裸 `"hooks"` 或 `SessionStart`/`Stop` 错误嵌套 `matcher`）时返回非零退出码并在 `checks` 精准报错；`native_tamed_admitted` 保持 `false`，`track_a_mode` 保持 `"workernel_managed"`。

## 设计决定

- AGY 插件目录固定为 `.agents/plugins/coco-workernel/`，依据本机 `agy-customizations/docs/plugins.md` 与 `docs/mcp_servers.md`，这是工作区级同时被 AGY 自动发现 `mcp_config.json`、`hooks.json` 与 `skills/` 的唯一官方入口，且无需污染 `~/.gemini/config/mcp_config.json`。
- Codex 项目级配置升级为 `.codex/config.toml`，与 `codex-cli 0.174.0` 自动读取受信任仓库 `.codex/config.toml` 的原生行为一致；仍受冲突保护，不静默覆盖用户既有配置。
