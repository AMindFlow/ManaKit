# M0 双宿主（`Codex` + `AGY`）Hook 能力与准入实测矩阵（`harness-hook-matrix`）

固化 M0 阶段在真实宿主机（`macOS 27.2`）对 `Antigravity (AGY) 1.6.1` 与 `Codex CLI 0.174.0` 的二进制内嵌 Hook 契约实测结论、尚未完成运行期动态实测的保守阻断门禁及 `M1–M3` 准入契约。

## MK-M0-001 双宿主内嵌 Schema 实测与运行期边界

- **要求** 明确区分**已实测二进制内嵌 Schema（`measured_schema`）**与**尚未执行的运行期动态钩子实测（`runtime_hook_execution_verified = false`）**：
  1. **`Antigravity (AGY) 1.6.1`（已实测内嵌契约文档）**：
     - 工作区配置入口：`.agents/hooks.json`、`mcp_config.json`。
     - 支持事件：`SessionStart`、`PreToolUse`、`PostToolUse`、`PreInvocation`、`PostInvocation`、`Stop`（共 6 类；**无 `SubagentStop` 事件**）。
     - 参数/结果改写：`PreToolUse` 契约声明 `decision: "allow"|"deny"|"ask"|"force_ask"` 及顶层 `overwrite`；`PostToolUse` 声明 `overwriteResult`。
     - 失败模式：内嵌文档明确规定用户级与工作区 `PreToolUse` 钩子发生非零退出、超时或畸形输出时**日志报错并 Fail-Open**（仅组织级强制钩子 / MCP / SDK 策略钩子为 Fail-Closed）。
     - `SubagentStop` 回执替换：**不支持**（`subagent_stop_payload_replacement = false`）。
  2. **`Codex CLI 0.174.0`（已实测 CLI 特性与二进制内嵌 JSON Schema）**：
     - 特性状态：`hooks` 为 `stable = true`；支持 `codex mcp` 与 `codex sandbox --allow-unix-socket <path>`。
     - 内嵌事件：`SessionStart`、`SessionEnd`、`PreToolUse`、`PostToolUse`、`PermissionRequest`、`SubagentStart`、`SubagentStop`、`UserPromptSubmit`、`PreCompact`、`PostCompact`、`Stop`。
     - 参数改写：`pre-tool-use.command.output` Schema 包含 `hookSpecificOutput.permissionDecision`（`allow`/`deny`/`ask`）与 `updatedInput`。
     - `SubagentStop` 回执替换：**不支持**（内嵌 `subagent-stop.command.output` JSON Schema 为 `additionalProperties: false`，仅含 `continue`、`decision: "block"`、`reason`、`stopReason`、`suppressOutput`、`systemMessage`，无任何可替换父会话收到的 `last_assistant_message` 文本的字段）。
     - **M0 未决动态项**：`Codex CLI 0.174.0` 工作区钩子崩溃时是否 Fail-Closed，以及两宿主的全工具入口覆盖、宿主侧文件 I/O TOCTOU 封闭与 transcript 隔离的运行期动态测试均标记为 `false` / `null`（留待 `M3` 安装 `manakit hook-guard` 后执行动态验真）。
- **来源** [AMindFlow/ManaKit#4](https://github.com/AMindFlow/ManaKit/issues/4) · M0 实测（同步 `WorKernel/docs/specs/official/platform-admission-matrix.md`）。
- **验收** `workernel doctor --json` 输出的 `probes.host_hooks.hosts.{agy,codex}` 与上述已实测字段及 `runtime_hook_execution_verified: false` 完全一致。

## MK-M0-002 保守准入裁决（Fail-Closed）、Track-A 强制升档与 `native_tamed` 解锁门禁

- **要求** 严格遵循 `v2.2.1` §3.2.5 与正向举证原则（缺少运行期正面证据绝不放行 `native_tamed`）：
  1. **Track-A（`Tests & Oracles`，接触 `tests/holdout/**`）**：因 `AGY 1.6.1` 与 `Codex CLI 0.174.0` 均不支持 `SubagentStop` 替换子代理返回文本，Track-A 在两宿主上**无条件强制自动升档至 `workernel_managed`**（`track_a_auto_upgrade: true`），仅向 Leader 返回结构化无文本回执并物理禁读宿主 transcript 日志。
  2. **Track-B（业务）与 Track-C（CI&CD）当前保守结论（`native_tamed_admitted = false`）**：
     - **`AGY 1.6.1`**：工作区 `PreToolUse` 内嵌契约声明为 **Fail-Open**（运行期未验证）；依据 `v2.2.1` §3.2.5，**禁止对工作区钩子形态的 `AGY 1.6.1` 宣称或准入 `native_tamed` 编码期读写隔离**，必须默认路由至 `workernel_managed`（仅在未来验证组织级 Fail-Closed 策略钩子或完全受控代理 I/O 后方可重新评审）。
     - **`Codex CLI 0.174.0`**：当前仅完成 Schema 探测，尚未动态实测 `workspace_hooks_fail_open == false`、`all_tool_entries_verified == true`、`host_toctou_verified == true` 与 `transcript_isolation_verified == true`，因此 **M0 默认裁定 `native_tamed_admitted = false`，全部三轨保守路由至 `workernel_managed`**；仅当 `M3` 在真实 `Codex` 宿主配合外层 `workernel-host-fence`、Seatbelt 禁建软链、`workernel-box-run` 与活跃房间互斥锁完成上述四项动态正向验真后，方可解锁 Track-B / Track-C 的 `native_tamed`。
  3. **钩子执行实现形态**：`M3` `adapters/{codex,agy}/` 统一调用零依赖 Rust 子命令 `manakit hook-guard --host <agy|codex>`，并保证 `PreToolUse` 任何内部异常输出显式 JSON 拒绝而非非零崩溃退出。
- **来源** [AMindFlow/ManaKit#4](https://github.com/AMindFlow/ManaKit/issues/4) · [AMindFlow/ManaKit#5](https://github.com/AMindFlow/ManaKit/issues/5) · M0/M3。
- **验收** `compute_admission_matrix` 对当前 `AGY 1.6.1` 与 `Codex CLI 0.174.0` 均返回 `native_tamed_admitted == false`、`track_a == track_b == track_c == "workernel_managed"` 与 `track_a_auto_upgrade == true`；绝不以未验证的辅助机制绕过 Fail-Open 禁令。

## 设计决定

- **严格区分内嵌 Schema 证据与运行期动态证据**：在 `M0` 如实保留 `runtime_hook_execution_verified = false` 与四项未验真理由，确保内核默认安全退回 `workernel_managed`，杜绝纸面准入。
