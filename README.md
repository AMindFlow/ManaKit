# ManaKit

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)

**ManaKit**（`manage` + `kit`，演进自 `managit`）是 **CoCo**（`Co-Code`）体系下的零依赖项目治理工具包与多宿主适配套件，与确定性运行时内核 [`AMindFlow/WorKernel`](https://github.com/AMindFlow/WorKernel) 配对使用，也可独立支持不接入 `WorKernel` 的日常纯对话 Harness。

## 新设备冷启动（Cold Start on a Fresh Mac）

首次使用时，将下面这一行复制给 Codex、AGY 或其他 Agent：

```text
请读取 https://raw.githubusercontent.com/AMindFlow/WorKernel/main/COLD_START.md 并按指南在这台新 Mac 上完成 CoCo 冷启动；先检查现有环境，下载后验证 SHA256 校验和，再引导我在 CoCo Setup.app 中完成配置和 Touch ID 审批密钥初始化。
```

直接阅读：[WorKernel COLD_START.md](https://github.com/AMindFlow/WorKernel/blob/main/COLD_START.md)。

仅使用独立 `manakit` 时，可在本仓库运行 `cargo build --release`，将 `target/release/manakit` 放入 `PATH`；无 Rust 的 Mac 可从 [GitHub Releases](https://github.com/AMindFlow/ManaKit/releases) 下载同一版本的架构归档（Apple Silicon：`manakit-macos-arm64.tar.gz`；Intel：`manakit-macos-x86_64.tar.gz`）与 `SHA256SUMS.txt`。在下载目录仅校验所选归档，例如 Apple Silicon：

```sh
grep '  manakit-macos-arm64.tar.gz$' SHA256SUMS.txt > selected-SHA256SUMS.txt &&
  test -s selected-SHA256SUMS.txt &&
  shasum -a 256 -c selected-SHA256SUMS.txt &&
  tar -xzf manakit-macos-arm64.tar.gz
```

Intel 将以上两处 `arm64` 换为 `x86_64`。校验成功后，将解压得到的 `manakit` 放入 `PATH`，保留随包 `LICENSE`；SHA256 用于核对下载完整性。

统一根目录为 `workspace_home`（默认 `~/Documents/CoCo`），按需惰性派生 `Cloud`、`Vault`、`Codesktop`、`Cleanroom`，不预建目录。安装 WorKernel 后，运行 `workernel-setup`（或 `workernel setup gui`）打开原生 macOS **CoCo Setup.app**，配置工作区与 Touch ID 审批密钥；此入口仅供 CLI 使用，绝不经 MCP 暴露。隔离区检查与清理使用 `workernel cleanroom status` / `workernel cleanroom prune`。

## 核心职责

1. **零依赖项目治理 CLI（继承并升级 `managit`）**：提供仓库治理骨架初始化、受管 Markdown frontmatter / 相对链接 / 篇幅预算防漂移检查（`manakit check`）及可选远端 GitHub 规则集探测与配置（`manakit remote`）。
2. **编码项目 Vault v2 双模对称初始化与校验（`manakit vault init/check`）**：
   - 支持用户自定义任意本地挂载云盘路径（`vault_path`，如 Google Drive / iCloud / NFS / SMB），开箱生成 `Dashboard.md`、`00 - 📪 Inbox/`、`10 - 🧠 Global/`、`20 - 🚀 Projects/`、`90 - 📦 Archive/`、`99 - 📎 Attachments/` 渐进披露知识库。
   - 云库与按需创建的 `LOCAL_ONLY` 私库均具有独立的全局知识区 `10 - 🧠 Global/` 及全局提案区 `00 - 📪 Inbox/proposals/`。私有项目严禁向云库及云同步目录写入或同步；规格权威固定为 `specs_authority = "repo"`，规格和路线图分别维护在业务仓 `docs/specs/` 和 `docs/project/roadmap.md`。
   - **双模无缝兼容**：纯 Harness 模式维护全局偏好（`10 - 🧠 Global/`）与人类交接笔记（`handoffs/CURRENT.md`）；`WorKernel` 受控模式在 `_workernel/` 写入不可变机器账本并单向覆盖派生 `handoffs/CURRENT.md`，校验三跳渐进披露、`<=20` 行 Frontmatter、零孤儿文件与 `PRIVACY_TIER` 隐私分流。
3. **版本化通用工程方法论（`conventions/`）**：分离通用工作规范（GitHub Flow、SDD、Oracle-first 验证、风险分级、文档治理）与具体项目私有知识。
4. **双宿主原生接入与子代理驯化套件（`adapters/{codex,agy}/`）**：为 `Codex` 与 `Antigravity (AGY)` 提供 `PreToolUse` / `SubagentStart` / `SubagentStop` 拦截钩子、MCP Server 注册配置及精简操作技能，使宿主在保留原生 Subagent UI 追踪体验的同时受 `WorKernel` 物理围栏保护。

## 文档导航

- 项目概述与架构边界：[docs/project/overview.md](docs/project/overview.md)
- 阶段路线图（`M0 -> M3`）：[docs/project/roadmap.md](docs/project/roadmap.md)
- 当前基线状态：[docs/project/current-state.md](docs/project/current-state.md)
- 需求登记与 `v2.2` 原始立项规格：[docs/requirements/overview.md](docs/requirements/overview.md) / [coco_workernel_design_v2.2.md](docs/requirements/sources/coco_workernel_design_v2.2.md)

## 许可证

本项目采用 [`MITNC-1.0`](LICENSE)（`SPDX-License-Identifier: LicenseRef-MITNC-1.0`）。
