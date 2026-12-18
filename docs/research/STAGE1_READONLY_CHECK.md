# #725 1A/1D 只读研究数据检查

`pm-service` 的 `research_readonly_check` example 给 Agent 和运维一条可重复执行的
只读检查路径：输入真实 `task_id`、查询词和可选路线范围，调用现有 MCP 工具并输出
简短人读摘要（stderr）与机器可读 JSON（stdout / `--out`）。它不领取、不提交、不委派、
不发布，也不维护第二份目录；所有业务字段原样沿用 MCP 返回。

## 调用

```sh
export PROOFMESH_MCP_URL=http://127.0.0.1:8788/mcp
export PROOFMESH_TOKEN_FILE=/path/to/member.token   # 不要写进仓库或报告

cargo run --locked -p pm-service --example research_readonly_check -- \
  --task-id L-goldbach-blue-linnik-short-two-power-variance \
  --query Vaughan \
  --route-description "reflected Mobius Liouville parity at large even shifts" \
  --parity-class breaks_reflected_hN \
  --shift-regime reflected_all_even_N \
  --out /tmp/proofmesh-725-readonly-check.json
```

`--url` 覆盖 `PROOFMESH_MCP_URL`；凭据用 `--token-file`、`PROOFMESH_TOKEN_FILE` 或
`PROOFMESH_TOKEN`。默认不打印凭据；报告不包含 Authorization 头、token 或本地路径。

## 查询内容

1. `search_success_cases(query, limit=1)`：同时检查 `using_builtin_fixture`、
   `index_source`、`load_warning`、`index_sha256`、`corpus.files_scanned` 和命中数。
2. `search_toolkit_catalog`：全局、带真实 `task_id`、以及额外 `only_importable=true`
   三组；保留 `revision`、`available`、`total_matches`、`next_offset`，以及条目的
   `importable_in_task`、`signature_index_ready`、`verifier_ready_observed`、
   `verifier_ready`、`reuse_mode`、`preconditions`、`assumes_grh`。
3. `check_route_barriers`：用路线描述及可选作用域查询，保留扫描数、账本固定提交、
   快照散列、作用域过滤数、`red_flag` 和命中。
4. `get_task_summary` 与 `list_exploration`：只读检查当前身份可见性；`list_exploration`
   返回空单不等于没有认领权限。报告明确区分 `role_denied`、`empty_or_not_visible` 与
   `error`。
5. `tools/list`：记录 `list_exploration`、`claim_next_exploration`、`claim_exploration`
   和 `delegate_exploration` 是否对当前凭据可见；本工具不调用任何认领/委派写接口。

## 判定字段

- `success_cases.status`：
  - `builtin_fixture_only`：仅内置样例；不能当作真实语料检索结果。
  - `env_index_load_failed`：配置了索引但加载失败，Host 已回退样例（带
    `load_warning`）。
  - `real_index_zero_hits`：真实索引加载成功、本题查询零命中。
  - `real_index_hits`：真实索引加载成功且有命中。
  - `unavailable` / `error`：服务或传输失败；与零命中分开。
- `toolkit_catalog.global.status` / `task.status` / `task_importable.status`：
  `unavailable`（未配置或上游不可用）、`available_zero_hits`、`available_hits`、
  `available_unknown`、`error`。本地目录已配置且存在兼容上游时，带 `task_id` 的查询
  会转发给上游；本地目录未配置时任务查询也返回本地 unavailable。全局查询仍由本地
  快照提供，二者必须分开看。
- `barriers.status`：`no_barrier_matches_in_scope` 只表示本次作用域未命中，不是数学
  上不存在障碍；`barrier_matches` 必须结合 `filtered_out_by_scope` 与作用域参数解释。
- `coverage.missing_math_tool_conclusion_allowed`：只有成功案例真实索引、目录（全局与
  任务）、障碍账本和任务摘要都可用时才为 `true`。否则报告保留局部结果并给出
  `reason`，禁止据此自动创建「缺少数学工具」结论。

`direct_import_candidates` 只计数 `reuse_mode=direct_import` 的条目；目录命中本身不等于
已复用成功，仍需目标环境实际调用并核对验证器/导入白名单。研究/文献条目与证明导入
保持隔离。

## 故障处理

- **HTTP 429 + `compression required`**：生产 `/mcp` 要求压缩响应；本工具固定发送
  `Accept-Encoding: gzip` 并解码。若旧客户端收到该 429，应升级客户端，不要把 429
  当成限流或服务不可用。
- **只有样例**：先检查 Host 进程的 `PM_SUCCESS_CORPUS_INDEX` 是否指向已校验索引；
  未能确认部署配置时，记录 `builtin_fixture_only` 并补部署，不要改写数学结论。
- **目录不可用**：检查 Host 的 `PROOFMESH_TOOLKIT_CATALOG` 是否指向健康快照；
  本地不可用但兼容上游存在时，任务级查询应转发上游，全局查询仍会返回本地不可用。
- **权限错误**：`get_task_summary` 对非 Planner 可能返回 `planner role required`；
  这是角色边界，不是任务不存在。`list_exploration` 空单也不代表当前凭据可认领。
- **传输/协议错误**：工具以非零退出停止；检查 URL、凭据有效期和与 Host 版本的
  JSON-RPC 握手。凭据只从环境或文件读取，不要写进命令行历史或报告。
