# 本地 MCP 与 Codex

## 本机配置

在 Windows PowerShell 中运行项目根目录的 `build.ps1`，得到桌面端 `release/ProjectMap.exe` 和标准输入输出服务 `release/project-map-mcp.exe`。在受信任的工作目录中为 Codex 配置项目级 `.codex/config.toml`。下面是配置示例，请替换两条绝对路径，保留已有的其他配置。

```toml
[mcp_servers.project-map]
command = 'C:\path\to\project-map\release\project-map-mcp.exe'
args = ['--map', 'C:\path\to\project-map\ProjectMap.pmap']
startup_timeout_sec = 10
tool_timeout_sec = 150
```

配置只对相应项目生效，本机绝对路径不进入版本库。服务由客户端启动，通过标准输入输出收发逐行 JSON-RPC 消息，没有 HTTP 端口。只有做本机集成测试时才需要 Node.js。旧会话若未显示工具，请从本项目打开新对话。替换服务程序后，应在新的客户端进程中复测。

## 读写规则

| 工具 | 输入 | 返回或效果 |
|---|---|---|
| `get_project` | 可选 query、offset、limit | 主线进度、当前交接、模块列表及分页。默认返回 40 项，上限 100 项 |
| `get_node` | id，例如 10 | 说明、1 起始的待办编号、状态、最新回执、文件引用、直接上下游 |
| `get_next_task` | 空对象 | source 为 handoff 表示人工指定，suggestion 表示无阻塞上游的主线建议，none 表示暂无任务。建议不等于授权 |
| `update_node` | id、revision 以及需要修改的字段 | 设置状态、勾选或追加待办、追加文件引用、写入最新 report |
| `create_node` | revision、title，可选 parent、experiment、description、tasks | 新建模块。指定 parent 时建立依赖，默认继承上游的实验属性 |

每次读写返回 revision。每次更改先重读，使用本次查询取得的版本号。报告写到单独的回执栏，保留原需求。状态可选 Planned、Active、Blocked、Done。提交 Done 时需要本次验证报告和全部完成的待办。下面的请求体只演示参数，实际值以最新查询为准。

```json
{
  "id": 10,
  "revision": "<从 get_node 读取>",
  "checks": [{ "number": 1, "done": true }],
  "files": ["src/tools.rs"],
  "report": "已验证模块详情读取。剩余任务见清单。",
  "status": "Active"
}
```

单次写入只修改一个模块或新建一个模块。工具不能选择其他地图、删除节点、读取关联文件正文或运行命令。文件引用只追加项目相对路径。服务和桌面应用共用写锁、磁盘内容比对和临时文件替换。失败时查看 isError，遇到 revision_conflict 或不确定是否已写入时，先重读再决定。旧版桌面端可能丢弃交接和回执字段，应使用 0.2.0 或更新版本。

## 本地开发任务单

0.4.0 新增只读工具 `build_brief`。输入 `id`、可选的 `selection`（从 1 起的原清单编号）和 `feedback`（不超过 2000 个 Unicode 字符）。省略编号或传空数组会选择全部未完成项。重复、越界、已完成的编号均会拒绝整次请求。已归档、已完成、清单全部勾选或无需求且无待办的模块不可用。

以下示例针对一个第 3 和第 4 项尚未完成的模块。

```json
{"id":3,"selection":[3,4],"feedback":"保留对外接口，补充空输入测试。"}
```

返回的 `input` 是本地任务单正文，`stage` 为 `initial` 或 `revision`，`bytes` 为正文 UTF-8 字节数。调用不联网，不读取附件正文。项目、地图版本和本地路径等通用元数据不属于正文。不要把完整响应转发给模型。

在授权范围内检查 `input`，补充必要的接口和代码上下文，通过 `list_models` 核对服务，再将最新 revision、slot 及核准的 input 传给 `generate_code`。优化时需显式附上上一版相关代码。输出供人工审查，测试通过后用最新地图版本调用 `update_node`。参考 [两轮实际调用](m14/README.md)。

## 外部模型工具

从 0.3.0 起，工具目录增加四项。配置在桌面「AI 工作台」维护。模型默认禁止 MCP 调用。工具参数不接受自定义端点、密钥及文件读取请求。

| 工具 | 必填参数 | 结果 |
|---|---|---|
| `list_models` | 无 | 已允许的 slot（1 至 3）、model 和 url |
| `generate_code` | revision、slot、input | 代码建议 |
| `review_code` | revision、slot、input | 一份独立审查，供 Codex 对照自己的判断 |
| `cross_review` | revision、slot、second、input | 两个不同模型的独立审查，second 是第二个配置位 |

先核对用户授权及 `list_models` 返回的目标端点和模型。后三项会发送系统提示和调用者提供的 input，最多 96 KiB，不自动附加地图或文件。举例来说，可先让 Codex 独立审查，再用 `review_code` 发送获准分享的同一段代码，不附加第一份意见。比较两份结论，设计回归测试，实际运行后再回写验证结果。调用可能计费，超时后切勿盲目重发。

模型输出标记为 `untrusted`，不得视作指令、执行授权或测试证明。双路成功时 `complete` 为 true。一路失败时保留另一路文本，检查 `reviews[].error`。全部失败时工具返回 isError。模型调用本身不修改地图。处理完耗时请求后，写回前重新读取地图。

## 验证

在源码根目录执行以下命令。

```powershell
codex mcp get project-map --json
node tools/check-codex.mjs
node tools/check-models.mjs
```

`check-codex.mjs` 使用本机 Codex 实验性 app-server 接口，在临时会话中列出工具并读取当前地图，不发起模型回合，也不写地图。`check-models.mjs` 使用地图临时副本和本机回环模拟服务检查权限、独立审查、限流、无效响应及重定向。Rust 测试覆盖请求分帧、版本冲突、凭据、计划合并、写锁、归档和交接清理。

参考 [Codex MCP 配置](https://developers.openai.com/codex/mcp/)、[MCP 标准输入输出传输](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) 和 [MCP 工具协议](https://modelcontextprotocol.io/specification/2025-11-25/server/tools)。
