# Vault v2：编码项目双模对称初始化与防腐化校验（`dual-mode-vault`）

定义 `manakit vault init` 与 `manakit vault check` 的 Vault v2 契约，经项目 Owner 批准升级为仅面向编码项目的云库/本机隐私库对称结构。保留 `WorKernel` `_workernel/` 结构边界、`PRIVACY_TIER` 隔离与审批回执验签门禁。规格权威固定为 `specs_authority = "repo"`，规格与路线图只在业务 Git 仓库的 `docs/specs/`、`docs/project/roadmap.md` 维护。

## MK-VAULT-001 双模 `00~99` 初始化、增量无损升级与按需惰性隐私库

- **要求** 提供 `manakit vault init` 子命令：
  1. 支持 `--workspace-home <PATH>`、`--vault <PATH>`（主知识库根）、`--private-vault <PATH>`（本机非云同步隐私库根，默认 `<workspace_home>/Vault`）、`--new-project <slug>`、`--new-private-project <slug>`、`--code-path <PATH>`、`--force`。
  2. 常规初始化（不传 `--new-private-project`）与 `--new-project <slug>`（`cloud-ok`）在 `--vault` 下幂等渲染 `00 - 📪 Inbox`、`10 - 🧠 Global`、`20 - 🚀 Projects`（含 `_template`）、`90 - 📦 Archive`、`99 - 📎 Attachments`、`AGENTS.md` 与 `Dashboard.md`；**默认严禁覆盖已存在文件**（存量 `10 - 🧠 Global` 与既有项目笔记 100% 零覆写），且**绝不在磁盘预建 `--private-vault` 目录**。
  3. 仅当显式传入 `--new-private-project <slug>` 时，才按需惰性初始化 `--private-vault`（强制校验该路径与实际主库、配置主库均无相等或父子重叠（macOS 忽略大小写），且不位于云同步挂载目录，如 `Google Drive` / `CloudStorage` / `Mobile Documents`）。完整渲染对称结构，包含独立的全局知识区、全局提案区、看板、项目模板及实际私有项目（模板与项目均使用 `privacy_tier: LOCAL_ONLY`）。私库根协议明确禁止向云库或云同步目录写入和同步。
  4. 根级 `AGENTS.md` 是唯一 Vault 规则，规定分区边界、三跳阅读、Frontmatter 与双速同步律。`Dashboard.md` 使用 Dataview 展示项目组合（项目名片、代码路径、隐私等级、里程碑、状态）、全局与项目待处理提案、当前交接及两类快速入口。
  5. 全局模板为 `00 - 📪 Inbox/{proposals,quick-captures}/`、`10 - 🧠 Global/README.md` 与 `10 - 🧠 Global/{preferences,standards,stack,playbooks}/`、`90 - 📦 Archive/`、`99 - 📎 Attachments/`。项目模板 `20 - 🚀 Projects/_template/` 及渲染项目包含 `README.md`（项目枢纽与代码路径）、`pitfalls/README.md`（分片索引）、`adr/`、`handoffs/CURRENT.md`、`handoffs/archive/`、`inbox/`，踩坑按主题存放于 `pitfalls/<domain>.md`。
  6. 仓库内 `vault-template/` 嵌入式 Markdown 文件以 `.tmpl` 后缀存放（由 `build.rs` 剥离 `.tmpl`），空目录以 `.gitkeep` 保留，确保仓库自身通过裸 `manakit check`。
- **来源** [AMindFlow/ManaKit#3](https://github.com/AMindFlow/ManaKit/issues/3) · M0 冻结 / M2 实施 · [v2.2.1 立项规格](../../requirements/sources/coco_workernel_design_v2.2.1.md) 第 2.5 部分。
- **验收** 在临时目录执行 `manakit vault init` 后，云库与隐私库分别通过 `manakit vault check --strict` 与 `manakit vault check --allow-local-only --strict`（0 errors / 0 warnings）。存量笔记默认保持字节级无改动；常规初始化后 `--private-vault` 不存在；`--new-private-project` 按需创建完整私库并拒绝云盘路径。Vault v1 黄金模板仅作历史参考。

## MK-VAULT-004 统一工作区与零硬编码（M3.5.2）

- **来源** 项目 Owner 的 M3.5.2 Local Directory Governance & Zero Hardcoding 整改要求。
- **要求** 只读解析 `<COCO_HOME>/config.json`；非空 `COCO_HOME` 优先，否则取 `$HOME/.agents/.coco`。可选键 `workspace_home`、`vault_path`、`local_private_vault_path`、`codesktop_dir`、`cleanroom_dir` 出现时必须为去空白后非空的字符串，路径展开 `~`。
  1. 工作区优先级：`--workspace-home` > 非空 `COCO_WORKSPACE_HOME` > 配置 `workspace_home` > `$HOME/Documents/CoCo`。
  2. 主库、隐私库、代码目录、隔离目录分别派生为 `Cloud`、`Vault`、`Codesktop`、`Cleanroom`。当有效工作区与存储工作区不同，配置字段等于旧工作区默认子目录时重新派生；其他显式自定义路径保留。
  3. `vault init` 主库优先级：`--vault` > 所在仓 `manakit.toml` 绑定（相对路径按项目根解析）> `config.json` `vault_path` > `<workspace_home>/Cloud`；显式 `--private-vault` 优先于解析值；项目创建省略 `--code-path` 时取 `<codesktop_dir>/<slug>`。模板使用 `{{CODE_PATH}}` 渲染项目代码路径（`README.md` 的 `code_path` 按 YAML 双引号规则转义反斜杠及双引号，`handoffs/CURRENT.md` 的 `cd` 命令按 POSIX 单引号安全转义，正文路径原样插入），无个人主目录硬编码。
  4. 解析配置绝不建目录，并拒绝未规范化 `..` 穿越创建缺失或禁用路径以及含控制字符的路径；常规初始化只创建选定主库，并拒绝与配置或显式私库路径重叠；`LOCAL_ONLY` 才创建隐私库。不预建 `Codesktop`、`Cleanroom`，指定其他主库时不额外建默认 `Cloud`。拒绝云同步路径/标记和非本地挂载；`attach`/`doctor` 同步校验 `LOCAL_ONLY` 仓库不得落于活动主库或配置主库之内。
- **验收** `tests/directory_governance_tests.rs` 在临时 HOME/COCO_HOME 中覆盖优先级、动态重算、自定义路径保留、无效配置、模板渲染、严格校验、双向隐私重叠拒绝及惰性创建；静态扫描 `src/`、`vault-template/`、`project-template/`、`adapters/`、`conventions/`、`tests/` 禁止个人绝对路径。

## MK-VAULT-002 分层 Frontmatter、双链/相对链、三跳披露与零孤儿静态校验

- **要求** `manakit vault check --root <DIR> [--exclude <REL>] [--strict] [--check-orphans] [--repo <REPO_DIR>] [--allow-local-only] [--verify-approvals --pubkey <PEM>]` 使用纯 Rust 零外部依赖校验当前 Vault v2 结构：
  1. Unicode NFC 路径规范化；跳过 `.obsidian/`、`.trash/`、`90 - 📦 Archive/`、`99 - 📎 Attachments/`、`00 - 📪 Inbox/quick-captures/`、`handoffs/archive/`、符号链接与隐藏目录；库根存在 `.git` 即报错阻断。
  2. 按路径分类文档，强制 YAML Frontmatter `<=20` 行、无 Tab、无重复键、无块标量（`|`/`>`）、必填/可选字段白名单、`summary <=160`、`read_when` 1–5 条且每条 `<=120`。类别与篇幅软预算如下（除根豁免项外均按表校验）：

| 类别 | 位置 | 必填字段 | 可选字段 | 预算（行） |
| --- | --- | --- | --- | --- |
| `exempt` | 根 `AGENTS.md`、`Dashboard.md` | — | — | — |
| `proposal` | 全局 `00 - 📪 Inbox/proposals/*.md`、项目 `inbox/*.md` | `action source_harness source_device project suggested_target created summary read_when` | `updated tags aliases` | 100 |
| `moc` | `10 - 🧠 Global/README.md`、项目 `pitfalls/README.md` | `summary` | `read_when updated tags aliases` | 150 |
| `project_hub` | 项目 `README.md` | `summary privacy_tier code_path status` | `milestone read_when updated tags aliases` | 150 |
| `knowledge` | 全局 `preferences/`、`standards/`、`stack/`、`playbooks/` 下的所有 Markdown；项目 `pitfalls/*.md` 分片 | `summary read_when` | `updated status tags aliases` | 150（playbooks 250） |
| `adr` | 项目 `adr/*.md` | `summary read_when status` | `superseded_by updated tags aliases` | 150 |
| `handoff` | 项目 `handoffs/CURRENT.md` | `project privacy_tier last_device last_harness updated git_branch git_commit status` | `mode checkpoint_id tags aliases` | 200 |

  3. 项目枢纽的隐私等级只能取 `cloud-ok`、`LOCAL_ONLY`，状态只能取 `active`、`paused`、`archived`；ADR 状态只能取 `accepted`、`superseded`、`deprecated`，替代状态要求 `superseded_by`。
  4. 旧项目路径 `wiki/**`、`specs/**`、`roadmap.md`、`pitfalls.md`、非根级 `AGENTS.md` 以及全局 `00-Index.md` 明确报错，提示正确的 v2 权属和路径。
  5. 跳过围栏代码块与行内代码，校验全部相对 Markdown 链接与 Obsidian `[[wikilink]]` / `![[embed]]`（拒绝逃逸 Vault 根、检出断链、标出多目标歧义警告，附件仅按显式单文件路径探测，不扫描 `99 - 📎 Attachments/`）。
  6. 开启 `--check-orphans` 或 `--strict` 时，所有受管知识分片、ADR 及全局知识笔记必须有有效入链。豁免根协议、看板、`project_hub`、`moc`、`proposal`、`handoff` 和 `_template` 下的笔记。
- **来源** [AMindFlow/ManaKit#3](https://github.com/AMindFlow/ManaKit/issues/3) · M2；项目 Owner 本轮批准的 Vault v2 契约。
- **验收** 新生成的两类库严格校验零错误零警告；超长 Frontmatter、枚举错误、断链、逃逸链接、孤儿笔记、Vault 根 `.git` 与旧版禁入路径的负向用例返回非零。

## MK-VAULT-003 `_workernel/` 边界门禁、`PRIVACY_TIER` 泄露拦截与审批验签

- **要求** `manakit vault check` 跳过 `_workernel/` 的 Markdown Frontmatter 扫描，但必须执行结构完整性校验：
  1. `_workernel/` 下仅允许白名单机器对象：`project.json`、`checkpoints/CP-*.json`、`evidence/EV-pub-*.json`、`approvals/AP-*.json`、`restricted/*.enc`；混入任意手写 `.md`、可变指针 `LATEST.json` 或 `.db`/SQLite 文件立即报错。
  2. 云同步主 Vault（非 `--allow-local-only` 模式）中若出现声明 `privacy_tier: LOCAL_ONLY` 的项目 `README.md` 或 `handoffs/CURRENT.md`，立即报 `LOCAL_ONLY_CLOUD_LEAK` 错误；传入 `--repo <DIR>` 时交叉比对 `manakit.toml` 与项目 `README.md`、`handoffs/CURRENT.md`，不一致报 `PRIVACY_TIER_CONFLICT`。
  3. 传入 `--verify-approvals --pubkey <PEM>` 时，对 `_workernel/approvals/AP-*.json` 执行离线 ECDSA P-256 验签与对应 `EV-pub-*.json` 哈希核对，任意篡改返回非零退出码。
- **来源** [AMindFlow/ManaKit#3](https://github.com/AMindFlow/ManaKit/issues/3) · M2。
- **验收** 注入 `_workernel/manual.md`、`_workernel/LATEST.json`、云库 `LOCAL_ONLY` 交接单、篡改 `AP-*.json` 四类红队用例均 100% 被 `manakit vault check` 精准检出。

## 设计决定

- **零外部依赖下的离线 ECDSA P-256 验签**：在 macOS 优先复用系统 `/usr/bin/openssl` 或内建精简 P-256 校验路径，保持 `Cargo.toml` 零外部 crate 依赖传统且在 CI 与离线沙盒均可稳定验签。
