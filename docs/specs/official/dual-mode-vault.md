# 双模 `00~99` Obsidian Vault 初始化与防腐化校验（`dual-mode-vault`）

定义 `M2` 阶段 `manakit vault init` 与 `manakit vault check` 引擎契约，1:1 对齐 `./kickoff/vault-reference/` 黄金模板与 `check_vault.py --strict`，并叠加 `WorKernel` `_workernel/` 结构边界、`PRIVACY_TIER` 隔离与审批回执验签门禁。

## MK-VAULT-001 双模 `00~99` 初始化、增量无损升级与按需惰性隐私库

- **要求** 提供 `manakit vault init` 子命令：
  1. 支持 `--vault <PATH>`（主知识库根）、`--private-vault <PATH>`（本机非云同步隐私库根，默认 `~/Documents/CoCo/Vault`，严禁使用 `~/Vault-Local-Private`）、`--new-project <slug>`、`--new-private-project <slug>`、`--code-path <PATH>`、`--force`。
  2. 常规初始化（不传 `--new-private-project`）与 `--new-project <slug>`（`cloud-ok`）在 `--vault` 下幂等渲染 `00 - 📪 Inbox`、`10 - 🧠 Global`、`20 - 🚀 Projects`（含 `_template`）、`90 - 📦 Archive`、`99 - 📎 Attachments`、`AGENTS.md` 与 `Dashboard.md`；**默认严禁覆盖已存在文件**（存量 `10 - 🧠 Global` 与既有项目笔记 100% 零覆写），且**绝不在磁盘预建 `--private-vault` 目录**。
  3. 仅当显式传入 `--new-private-project <slug>` 时，才按需惰性初始化 `--private-vault`（强制校验该路径与 `--vault` 不相等且不位于云同步挂载目录，如 `Google Drive` / `CloudStorage` / `Mobile Documents`），并在其下生成同构 `20 - 🚀 Projects/<slug>/`（`privacy_tier: LOCAL_ONLY`）。
  4. 仓库内 `vault-template/` 嵌入式 Markdown 文件以 `.tmpl` 后缀存放（由 `build.rs` 剥离 `.tmpl`），确保仓库自身通过裸 `managit check` / `manakit check`。
- **来源** [AMindFlow/ManaKit#3](https://github.com/AMindFlow/ManaKit/issues/3) · M0 冻结 / M2 实施 · [v2.2.1 立项规格](../../requirements/sources/coco_workernel_design_v2.2.1.md) 第 2.5 部分。
- **验收** 在临时 `/tmp` 目录执行 `manakit vault init` 后，渲染结果同时通过 `manakit vault check --strict` 与 `python3 kickoff/vault-reference/check_vault.py --strict`（0 errors / 0 warnings）；存量笔记字节级无改动；常规初始化后 `--private-vault` 不存在；`--new-private-project` 按需建库且拒绝云盘路径。

## MK-VAULT-002 分层 Frontmatter、双链/相对链、三跳披露与零孤儿静态校验

- **要求** `manakit vault check --root <DIR> [--exclude <REL>] [--strict] [--check-orphans] [--repo <REPO_DIR>] [--verify-approvals --pubkey <PEM>]` 以纯 Rust 零外部依赖 1:1 复刻并扩展 `check_vault.py` 规则：
  1. Unicode NFC 路径规范化；跳过 `.obsidian/`、`.trash/`、`90 - 📦 Archive/`、`99 - 📎 Attachments/`、`00 - 📪 Inbox/quick-captures/`、`handoffs/archive/`、符号链接与隐藏目录；**若库根存在 `.git` 目录直接报错阻断**。
  2. 按目录位置严格分类文档（`exempt`、`scoped_agents`、`moc`、`knowledge`、`spec`、`adr`、`global_decision`、`proposal`、`handoff`、`unclassified`），强制 YAML Frontmatter `<=20` 行、无 Tab、无重复键、无块标量（`|`/`>`）、必填/可选字段白名单、`summary <= 160`、`read_when` `1–5` 条且每条 `<=120`、枚举合法性与 `status: superseded` 必填 `superseded_by`。
  3. 跳过围栏代码块与行内代码，校验全部相对 Markdown 链接与 Obsidian `[[wikilink]]` / `![[embed]]`（拒绝逃逸 Vault 根、检出断链、标出多目标歧义警告，附件仅按显式单文件路径 `exists()` 探测不扫描 `99 - 📎 Attachments/`）。
  4. 开启 `--check-orphans` 或 `--strict` 治理模式下，检出未被索引/MOC 或有效笔记链接可达的孤儿受管笔记（豁免根 `AGENTS.md`、`Dashboard.md`、目录级 `AGENTS.md`、`proposals/`、`inbox/` 与 `CURRENT.md`）。
- **来源** [AMindFlow/ManaKit#3](https://github.com/AMindFlow/ManaKit/issues/3) · M2。
- **验收** 对 `kickoff/vault-reference` 只读执行 `manakit vault check --strict` 返回 `0`（0 errors / 0 warnings）；针对超长 Frontmatter、断链、逃逸链接、孤儿笔记与 Vault 根 `.git` 的红队负向用例 100% 返回非零退出码。

## MK-VAULT-003 `_workernel/` 边界门禁、`PRIVACY_TIER` 泄露拦截与审批验签

- **要求** `manakit vault check` 跳过 `_workernel/` 的 Markdown Frontmatter 扫描，但必须执行结构完整性校验：
  1. `_workernel/` 下仅允许白名单机器对象：`project.json`、`checkpoints/CP-*.json`、`evidence/EV-pub-*.json`、`approvals/AP-*.json`、`restricted/*.enc`；混入任意手写 `.md`、可变指针 `LATEST.json` 或 `.db`/SQLite 文件立即报错。
  2. 云同步主 Vault（非 `--allow-local-only` 模式）中若出现声明 `privacy_tier: LOCAL_ONLY` 的项目 `AGENTS.md` 或 `handoffs/CURRENT.md`，立即报 `LOCAL_ONLY_CLOUD_LEAK` 错误；传入 `--repo <DIR>` 时交叉比对 `manakit.toml` 与项目 `AGENTS.md`，不一致报 `PRIVACY_TIER_CONFLICT`。
  3. 传入 `--verify-approvals --pubkey <PEM>` 时，对 `_workernel/approvals/AP-*.json` 执行离线 ECDSA P-256 验签与对应 `EV-pub-*.json` 哈希核对，任意篡改返回非零退出码。
- **来源** [AMindFlow/ManaKit#3](https://github.com/AMindFlow/ManaKit/issues/3) · M2。
- **验收** 注入 `_workernel/manual.md`、`_workernel/LATEST.json`、云库 `LOCAL_ONLY` 交接单、篡改 `AP-*.json` 四类红队用例均 100% 被 `manakit vault check` 精准检出。

## 设计决定

- **零外部依赖下的离线 ECDSA P-256 验签**：在 macOS 优先复用系统 `/usr/bin/openssl` 或内建精简 P-256 校验路径，保持 `Cargo.toml` 零外部 crate 依赖传统且在 CI 与离线沙盒均可稳定验签。
