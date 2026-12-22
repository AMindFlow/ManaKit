# 维度规格：宿主防误锁与严格 Protojson 钩子守卫（M3.5）

- **来源**：`MK-REQ-004`（`M3.5` 收口）、`docs/requirements/sources/coco_workernel_design_v2.2.2.md`、`agy-customizations/docs/hooks.md`
- **状态**：`official`（`M3.5` 验收生效）

## 1. 目标与核心变更

修复 M3 `manakit hook-guard` 在真实人类试用中的两大阻塞缺陷：
1. **消除 AGY Protojson 反序列化报错**：严格按 AGY 四个事件各自的 protojson 输出契约返回 JSON，杜绝向 `PostToolUse` / `SessionStart` 吐出非法 `"decision"` 键。
2. **消除 Leader 主会话自锁**：区分“未进入子代理沙箱的人类/Leader 主控会话”与“受控子代理 `Attempt` 会话”，保护控制面与敏感边界的同时绝不因缺少子代理状态文件而把 Leader 正常 `read_file`/`write_file`/`edit_file`/`run_command`/MCP 调用全部锁死。

## 2. 验收条目（AC）

1. **`MK-HOOK-001`（AGY 严格 Protojson 线格式契约）**：
   - 进程退出码恒为 `0`（所有拦截均作为结构化 JSON 数据返回）。
   - `--host agy` 输出契约：
     - `PreToolUse`：放行输出 `{"decision":"allow"}`；命令重写输出 `{"decision":"allow","overwrite":{...}}`；拒绝输出 `{"decision":"deny","reason":"<CODE>: ..."}`。
     - `PostToolUse`：放行输出 `{}`；违规时输出 `{"overwriteResult":"[BLOCKED] <CODE>: ..."}`（严禁输出 `decision` 或 `reason` 键）。
     - `SessionStart`：放行输出 `{}`；违规时输出 `{"injectSteps":[{"errorMessage":{"userMessage":"<CODE>: ..."}}]}`（严禁输出 `decision` 或 `reason` 键）。
     - `Stop`：允许停止输出 `{"decision":"allow"}`；需阻断停止时输出 `{"decision":"continue","reason":"<CODE>: ..."}`（严禁输出 `"decision":"deny"`）。
   - `--host codex` 输出契约保持 `PreToolUse` `hookSpecificOutput` 与 `SubagentStart`/`SubagentStop` 闭合对象（`{"continue":true}` 或 `{"decision":"block","reason":"..."}`），不虚构未声明键。

2. **`MK-HOOK-002`（Leader 主会话豁免自锁 + 控制面硬防护）**：
   - 状态文件查找顺序：显式 `--state-file <path>` -> 环境变量 `WORKERNEL_HOOK_STATE_FILE` -> 默认 `$COCO_HOME/workernel/hook-state.json`（或 `$HOME/.agents/.coco/workernel/hook-state.json`）。
   - 显式指定 `--state-file` 或 `WORKERNEL_HOOK_STATE_FILE` 但文件缺失或 JSON 损坏时，必须保持 Fail-Closed 返回 `INVALID_STATE`；默认路径不存在时视为无活跃受控子代理波次。
   - **Leader / 人类主会话判定**：满足以下任一条件且不携带子代理标记（非 `SubagentStart`/`SubagentStop`、事件无非空 `parent_session_id`/`parentConversationId`/`agent_id`/`subagent_id` 且无 `is_subagent:true`/`subagent:true`、环境变量无 `WORKERNEL_SUBAGENT=1` 或 `WORKERNEL_ATTEMPT_ID`）：
     1. 默认路径下无状态文件；
     2. 状态文件中 `sessions[session_id].role == "leader"` 或 `session_id` 位于 `leader_sessions` 数组；
     3. 状态文件声明 `"default_session_role": "leader"` 且 `session_id` 不在 worker `sessions` 映射中。
   - **Leader 主会话策略**：
     - 放行正常仓库内外的 `read_file`/`write_file`/`edit_file`/`list_dir`/`glob`/`grep`、正常 `run_command`/`bash`/`shell`/`exec_command`（不做 `workernel-box-run` 重写）以及 MCP/编排工具（如 `call_mcp_tool`、`update_steps`、`invoke_subagent` 等）。
     - **仍然硬阻断**：
       - 任何 `fork` / `fork_session` / `forkSession` / `inherit_context` / `inheritContext` / `fork_from` / `forkFrom` -> `FORK_NOT_ALLOWED`；
       - 文件/扫描工具访问控制面（`~/.agents/.coco/**`、`$COCO_HOME/**`）、凭据目录（`~/.ssh/**`、`~/.config/gh/**`）或宿主 transcript（`transcript*.jsonl`、`~/.codex/sessions/**`、`~/.gemini/**/brain/**`）-> `SENSITIVE_PATH`；
       - 写文件工具（`write_file`/`edit_file`/`apply_patch`）修改 `_workernel/**` 或 `.git/**` -> `SENSITIVE_PATH`；
       - Shell 命令直接向 `_workernel/`、`$COCO_HOME/workernel/` 或 `$COCO_HOME/credentials/` 写入/删除/重定向（例如包含重定向/篡改敏感路径的命令）-> `SENSITIVE_PATH`（不得误伤正常 `workernel`/`manakit` CLI 调用）。

3. **`MK-HOOK-003`（受控子代理 Fail-Closed 强边界不降级）**：
   - 当 `session_id` 绑定在 `state.sessions` 且 `role != "leader"`，或事件带有任一子代理标记（`SubagentStart`/`SubagentStop`、`parent_session_id`、`parentConversationId`、`is_subagent:true`、`subagent:true`、`WORKERNEL_SUBAGENT=1`、`WORKERNEL_ATTEMPT_ID`），或显式状态文件未开启 `default_session_role: "leader"` 且 `session_id` 未绑定时：
     - 严格维持 M3 全部 Fail-Closed 策略：`UNBOUND_SESSION`、`FORK_NOT_ALLOWED`、`TRACK_A_REQUIRES_WORKERNEL_MANAGED`、`OUT_OF_TRACK_SCOPE`（含 `tests/holdout/**` 隔离与软链逃逸）、`SENSITIVE_PATH`、`ACTIVE_ROOM_FILE_IO_BLOCKED`、`ACTIVE_FILE_IO_SHELL_BLOCKED`、`UNKNOWN_TOOL`、`PROVIDER_NOT_ALLOWED` 以及 `workernel-box-run --box-dir ... --attempt-id ... --cmd-b64 ...` 命令重写。

## 设计决定

- 默认路径 `$COCO_HOME/workernel/hook-state.json` 与 `WorKernelService.wave_dispatch` 实时维护的状态文件完全对齐，使 `hooks.json` 无需硬编码临时文件路径即可在空闲、波次运行与收尾全周期无缝协作。
- 区分“默认无状态文件 -> Leader 防护模式”与“显式传入损坏/不存在 `--state-file` -> `INVALID_STATE`”，兼顾真实人类开箱不自锁与安全边界抗配置篡改。
