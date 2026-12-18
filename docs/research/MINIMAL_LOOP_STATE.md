# #725 2A/2B 最小循环状态机（客户端状态层）

`pm_service::research_loop` 提供可持久化、按作用域隔离的客户端状态机，作为 2A/2B
最小循环的状态层；它**不是**调度器、证明树或租约权威，也不会自行调用模型或创建
任务。首版默认手动单次；显式选择有限循环时最多 2 单，每个实例只持有一个主要工作。

## 隔离与游标

- `LoopScope { instance_id, service, project_id, scope_key }`：
  `isolation_key()` 把实例、服务通道（`exploration` / `proof`）、项目和授权范围拼成
  唯一键；`load_for` 拒绝跨实例、跨项目或跨通道复用状态文件。
- 三种游标分别保存且只允许单调前进：
  - `after_work_id`：研究工单分页（`list_exploration` 的工单游标）；
  - `since_id`：研究事件与裁决增量（`list_exploration` 的事件游标）；
  - `after_note_id`：任务笔记增量（任务笔记接口的游标）。
- `seen_event_ids` 提供固定窗口的重复投递消重；持久化游标仍是重启后的权威起点。
- `save_atomic` 先写临时文件并 `sync_all`，再替换目标；写入确认后调用方才把状态视为
  已落盘。

## 预算与退出

- `LoopBudget` 记录 `max_items`（1—2）、`max_tool_calls`、`max_minutes` 与
  `measured`。`validate_for_auto_start` 要求三个硬上限都存在且可计量；不能计量时
  禁止自动启动，只能手动运行或明确选择。
- 每次工具调用和耗时由驱动记录；预算耗尽后状态转为 `exhausted`，无单或跨项目时不
  空转，保留交接余量。旧 `token_budget` 字段不参与本地预算计算。

## 断线与不确定结果

- 写请求发出后如果没收到回执，先记录 `PendingWrite` 并把状态置为
  `needs_manual_review`；重启后先用原工单/事件对账，只有匹配的回执才清除 pending，
  否则保持人工复核，禁止盲重放写请求。
- `LeaseHandle::authorize_write` 在每次写入前复核 `agent_id`、`work_id`、`epoch`、
  过期时间和暂停/撤权状态；旧代次、过期、暂停、撤权或通道不匹配都会被拒绝。
- `complete` 只表示报告完成，不释放租约；只有明确的 `handoff` 回执才把状态标为
  `handed_off`（`complete` 后仍为 `running`）。

## 未完成/阻塞的真实验收

当前 Engine dev 分支的探索/证明认领与交接由兼容上游承载，本仓库没有可独立启动的
完整探索服务；且本轮没有生产写入授权，也不能用暂停中的 `peak_mid_remote` 测试派发。
因此本模块只完成状态层的单元测试，不声称已经完成真实两单委派、甲→乙→Planner→恢复者
的线上/隔离协议演练。完整验收需在获准的兼容 Host/预发环境按以下顺序执行并记录脱敏
事件：Planner 委派两条不同方向工单 → 甲 `claim_next_exploration` 并 `read_exploration_context`
→ 甲 `publish_exploration`（observation）→ 乙引用 `source_event` → 甲以 `blocked` +
独立 `obstacle` 求助 → Planner `resolve_exploration(decision_id)` → 甲 `handoff`
（不是 `complete`）→ 第三个实例重启先 `list_exploration` 对账再继续。
