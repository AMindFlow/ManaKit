# 版本化通用工程规范包（`versioned-conventions`）

定义 `ManaKit` 将与个人无关的通用工程方法论与固定诊断模板版本化沉淀至 `~/.agents/.coco/manakit/` 的目录布局、完整性校验与安装命令契约。

## MK-CONV-001 通用规范包内容边界与去个人化隔离

- **要求** `conventions/` 目录承载可跨项目复用的通用工程规范切片（`sdd.md`、`git-flow.md`、`testing-and-oracles.md`、`security-fence.md`、`feedback-templates.json`），严格剥离具体用户身份、本机绝对路径、个人品味（归属 Obsidian Vault `10 - 🧠 Global/`）及任何 Anthropic/Claude 模型引用（`MITNC-1.0` 合规）；固定诊断反馈模板库 `feedback-templates.json` 仅定义有界枚举 `template_id` 与结构化占位说明，不含自由文本透传字段。
- **来源** [AMindFlow/ManaKit#2](https://github.com/AMindFlow/ManaKit/issues/2) · M1 · [v2.2.1 立项规格](../../requirements/sources/coco_workernel_design_v2.2.1.md) 第 2.2、2.5、3.4 部分。
- **验收** 单元测试校验内置规范包不含本机硬编码路径与任何 `claude` 模型路由项；`feedback-templates.json` 通过结构与有界 ID 校验。

## MK-CONV-002 `~/.agents/.coco/manakit/conventions/<ver>/` 版本化安装与清单验签

- **要求** 提供 `manakit conventions install [--coco-home <DIR>] [--version <VER>]`、`manakit conventions list [--coco-home <DIR>]` 与 `manakit conventions verify [--coco-home <DIR>]`（默认读取环境变量 `COCO_HOME` 或 `~/.agents/.coco`）；安装时创建 `0700` 控制面根目录及 `manakit/conventions/<version>/`，写入包含每个文件相对路径与 SHA-256 哈希的 `manifest.json`；`verify` 发现任意文件被篡改、缺失或额外混入未登记文件时必须返回非零退出码并报告具体偏差；禁止对符号链接目标执行写入（防软链劫持）。
- **来源** [AMindFlow/ManaKit#2](https://github.com/AMindFlow/ManaKit/issues/2) · M1。
- **验收** 在独立临时 `COCO_HOME` 目录中执行 `install` -> `list` -> `verify` 返回 `0`；篡改已安装规范文件 1 字节或植入未登记文件后 `verify` 返回非零；向符号链接 `COCO_HOME` 执行 `install` 被拒绝；且执行全程不创建 `local_private_vault_path`。

## 设计决定

- **纯 Rust 内置 SHA-256 与清单校验**：复用纯 `std` SHA-256 模块生成 `manifest.json`，便于 `WorKernel` 启动时与 `manakit conventions verify` 共用同一份不可变哈希清单校验规范与模板未被运行期篡改。
