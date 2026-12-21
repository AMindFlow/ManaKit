# 双宿主生命周期钩子与驯化守卫（`harness-taming-hooks`）

定义 `M3` 阶段 `manakit hook-guard --host <agy|codex>` 的零依赖 Rust 守卫契约、宿主 wire-format 协议、Default-Deny 会话绑定、路径隔离、命令改写与 `Track-A` 强制升档机制，配合 `WorKernel` 外层围栏形成可验证的双宿主接入闭环。

## MK-HOOK-001 零依赖 `manakit hook-guard` Wire 协议与 Fail-Closed 输出

- **要求**：
  1. `manakit hook-guard --host <agy|codex> [--state-file <path>]` 为零外部依赖纯 Rust `std` 子命令，从 `stdin` 读取宿主事件 JSON，向 `stdout` 输出宿主原生格式 JSON，并在**任何内部异常、畸形 JSON、未知工具名或缺失必填字段**时显式输出**拒绝 JSON（退出码 `0`）**，避免在 Fail-Open 宿主上因非零崩溃而放行越权调用。
  2. Wire 格式严格对齐 [harness-hook-matrix.md](../official/harness-hook-matrix.md)：
     - **`--host agy`**：
       - `PreToolUse` 拒绝：`{"decision":"deny","reason":"<machine_code>: <summary>"}`
       - `PreToolUse` 放行：`{"decision":"allow"}`
       - `PreToolUse` 改写：`{"decision":"allow","overwrite":{...}}`
     - **`--host codex`**：
       - `PreToolUse` 拒绝：`{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"<machine_code>: <summary>"}}`
       - `PreToolUse` 放行：`{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow"}}`
       - `PreToolUse` 改写：`{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","updatedInput":{...}}}`
       - `SubagentStart` / `SubagentStop` 遵守 Codex `additionalProperties: false` Schema，仅输出合法字段（不伪造无 Schema 的 `SubagentStop` 文本替换字段）。
- **来源**：[AMindFlow/ManaKit#4](https://github.com/AMindFlow/ManaKit/issues/4) · M3。
- **验收**：畸形 stdin、缺失 `session_id`、未知 tool 名在 `agy` 与 `codex` 模式下均返回退出码 `0` 且输出合法显式 `deny` JSON。

## MK-HOOK-002 Default-Deny 会话绑定、禁止 `fork` 与三类高危路径物理拒止

- **要求**：
  1. **Default-Deny 未绑定会话**：凡未在有效绑定状态（`session_id` + `attempt_id` + `track` + `allowed_roots` + `box_dir`）中登记的受控子代理会话，任何读写与命令工具 100% 拒绝（`UNBOUND_SESSION`）。
  2. **严禁上下文继承（`fork`）**：拦截一切显式 `fork: true` 或继承父会话上下文的派发参数，返回 `FORK_NOT_ALLOWED`。
  3. **三类敏感路径绝对拒止**（对字面路径与规范化/父级解析路径均做不区分大小写与符号链接前缀校验）：
     - **控制面目录**：`~/.agents/.coco/**`、`$COCO_HOME/**`（含 `repos/`、`holdout-store/`、`restricted-evidence/`、`sealed/`、`credentials/`、`workernel.db`）。
     - **目标仓 Git 元数据**：`<repo>/.git/**`（防止子代理篡改索引、钩子或历史）。
     - **宿主 Transcript 与凭据目录**：`~/.codex/sessions/**`、`~/.gemini/antigravity-cli/brain/**`、`~/.gemini/antigravity/brain/**`、`transcript*.jsonl`、`~/.ssh/**`、`~/.config/gh/**`；且对 `list_dir` / `list_directory` / `glob` / `grep` 扫描 `.codex` 或 `brain` 一律拒止。
  4. **异轨边界拒止**：子代理文件工具只能访问其绑定 `allowed_roots` 内的相对/绝对路径，越界访问异轨 worktree 或 `tests/holdout/**`（非 Track-A）100% 拒止（`OUT_OF_TRACK_SCOPE`）。
- **来源**：[AMindFlow/ManaKit#4](https://github.com/AMindFlow/ManaKit/issues/4) · M3。
- **验收**：单测构造未绑定会话、`fork=true`、控制面读写、`.git/config` 写入、transcript 检索、跨轨读写，在 `agy` 与 `codex` 模式均 100% 拒止并返回对应错误码。

## MK-HOOK-003 Shell 命令改写、活跃房间互斥与 Track-A 强制升档

- **要求**：
  1. **Shell 改写至 `workernel-box-run`**：当受控子代理发起命令执行工具（如 `run_command`、`bash`、`shell`、`exec_command`）且不在活跃文件 I/O 期间时，将原命令编码为 Base64 UTF-8 JSON argv 数组，改写为调用 `workernel-box-run --box-dir <box_dir> --attempt-id <attempt_id> --cmd-b64 <b64>`（在 `agy` 通过 `overwrite`，在 `codex` 通过 `updatedInput`）。若缺少 `box_dir` 或 `attempt_id` 则直接拒绝。
  2. **活跃房间互斥**：若绑定状态显示当前 `attempt_id` 存在活跃执行房间（`active_room = true`），拒绝原生文件读写工具（`ACTIVE_ROOM_FILE_IO_BLOCKED`）；若存在未结束文件 I/O 锁，拒绝新的命令派发。
  3. **Track-A 无条件强制升档**：对于 `track == "test"`（接触 `tests/holdout/**`），若尝试以 `native_tamed` 或 `native_trusted` 在宿主原生子代理执行，一律拒绝并返回 `TRACK_A_REQUIRES_WORKERNEL_MANAGED`，引导由 `WorKernel` 受管进程执行。
  4. **MITNC-1.0 零 Claude 红线**：守卫源码与拒绝/提示信息严禁引用或路由至任何 Anthropic / Claude 宿主或模型。
- **来源**：[AMindFlow/ManaKit#4](https://github.com/AMindFlow/ManaKit/issues/4) · M3。
- **验收**：单测覆盖 Shell 改写后的 `--cmd-b64` 解码还原、`active_room` 互斥拒止与 `track == "test"` 拒绝升档提示。

## 设计决定

- **纯 Rust 零启动开销守卫**：宿主每次 `PreToolUse` 都会同步调用钩子，使用零外部依赖 `manakit hook-guard` 避免 Python/Node 解释器启动抖动，并在进程层捕获解析错误输出显式拒绝 JSON，最大化封闭 Fail-Open 风险窗口。
