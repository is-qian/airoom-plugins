# 进程 API 1 与面板 API 2

[English](api.md) · **简体中文** · [文档](../README_zh.md#文档)

## 登记和版本

构建工具扫描 `extensions/<id>/plugin.toml`。进程包名是 `airoom-plugin-<id>`，版本只从 `backend/Cargo.toml` 的 `package.version` 读取。升级时递增三段稳定版本号。发布目录 `catalog.json` 由打包工具生成。

```toml
id = "meter"
title = "Meter"
description = "Read a measurement"
api = 1
```

ID 必须唯一且匹配 `[a-z][a-z0-9-]{0,47}`。保留 project、changes、extensions、constructor、prototype、sdk 和 hello。面板入口为 `frontend/src/index.tsx`，所有面板导出 `Panel`。打包器在清单与目录写入 `panelApi: 2` 和 `api: 1`。清单缺少面板版本或版本不受支持时，宿主拒绝加载。可选 `platforms` 数组默认为 Linux x86_64 和 Apple Silicon。额外工具、二进制、静态资源、技能及工具描述由插件自身声明，见[硬件清单](../extensions/hardware/plugin.toml)。声明不授予额外宿主权限。

## 声明宿主能力

在 `plugin.toml` 中添加可选的 `[host]`。打包工具将它写入签名清单。先更新工作区服务和客户端，再使用自定义方法。下面的仪表插件按项目独占设备。

```toml
[host]
scope = "workspace"
events = ["reading"]
release = "cancel"

[host.methods]
open = ["device"]
status = []
close = []

[host.exclusive]
acquire = "open"
key = "device"
release = "close"
```

- 面板调用 `session.request('open', 'meter-a')`。宿主按字段顺序组装参数并注入工作区，进程收到 `open` 和 `{"device":"meter-a","workspace":"…"}`。未声明的方法和参数数量错误会被拒绝。插件负责校验参数内容。
- 当 `AIROOM_WORKSPACE_EVENTS=1` 时，进程用 `airoom_plugin_sdk::workspace_event(workspace, "reading", data)` 发送已声明的项目事件。面板用 `session.subscribe('reading', handler)` 订阅。宿主只转发已绑定工作区的事件，面板按插件、安装代次和项目匹配，单行最多 8 MiB。
- 可选的 `host.exclusive` 在同一插件进程内限制每个项目持有一个资源，每个资源只归一个项目。成功打开后才登记，成功关闭后才释放。移除项目时，宿主向已绑定的运行进程发送 `cancel` 和 `{workspace}`。进程退出时清除登记，跨进程独占由插件或设备实现。
- 全局插件可设置 `query = true`，使用 `session.request('query', params)`。需要本机桌面操作时加 `localOnly = true`。普通包的 `timeoutSeconds` 范围为 1 至 20 秒，官方签名包最多 600 秒。

### 受保护能力

官方签名包可以申请 `scope = "worktree"`，由宿主向具名方法注入 `cwd` 和 `room`。设置 `project = true` 后，面板的 `project` 请求转换为进程的 `query`，参数为 `{root, room, request}`。`fileTypes` 声明本机 `pick` 允许的扩展名。`agentQuery` 要求提供 `<id>_query` 工具描述，`mcp` 指向包内已签名的辅助程序。

工作树插件可在 `[[host.tools]]` 中声明 `name`、`description` 和对象类型的 `parameters`。名称使用 `plugin_<id>_<操作>`，保留后缀 `_query`。普通 OpenAI 兼容聊天中，宿主检查员工文件权限并请求审批，通过后调用 `agent-tool`，参数为 `{workspace, owner, cwd, name, arguments}`。这些通用工具不加入 BMAD。串口插件保留旧工具名和串口权限。

在 `bmad.json` 声明 `project-review` 还需启用 `project`、`agentQuery` 并提供对应工具。通用审查的受限员工操作为 `inspect` 和 `review`。KiCad 预演与发布由硬件适配器单独校验。

## 进程接口

程序在安装目录中启动，以标准输入输出传输 UTF-8 JSON-RPC 2.0，每行一个完整对象，发送后刷新。标准输出只允许协议消息。宿主不保证保留标准错误。安装和启用时会启动临时实例完成握手，避免启动时自动操作设备、写入工程或产生常驻子进程。收到 EOF 应及时释放资源并退出。

| 方法 | 参数 | 成功结果 | 使用范围 |
| --- | --- | --- | --- |
| hello | null | 包含 api 和 id 的对象，必须完全匹配 | 全部插件，由 SDK 自动处理 |
| query | 面板传入的 JSON 对象 | 可序列化的 JSON 值 | 普通自定义插件 |
| query、agent | root、request，用户请求还带 room | 查询或提案结果 | 工程服务，宿主判定工作树及授权 |
| status、start、write、resize、close | workspace、cwd、cols、rows、data 的相应子集 | 状态或空结果 | terminal 专用 |
| list、open、close、monitor、stop、status、cancel、write、logs、lines | 见[方法分派](../extensions/serial/backend/src/main.rs) | 设备列表、会话状态、日志或空结果 | serial 专用 |

请求、成功及失败响应示例

```jsonl
{"jsonrpc":"2.0","id":1,"method":"hello","params":null}
{"jsonrpc":"2.0","id":1,"result":{"api":1,"id":"meter"}}
{"jsonrpc":"2.0","id":2,"method":"query","params":{"name":"Meter"}}
{"jsonrpc":"2.0","id":2,"result":{"message":"Hello, Meter"}}
{"jsonrpc":"2.0","id":3,"error":{"code":-32000,"message":"Invalid input"}}
```

每个宿主按插件串行调用。握手等待 5 秒，普通调用默认等待 20 秒，硬件配置为 600 秒。进程响应单行上限 128 MiB，全局 query 参数上限 64 KiB。超时、进程退出或响应 ID 错误会结束实例，下一次请求可重新启动。宿主不会自动重放请求。涉及写操作时应自行实现幂等校验和异常恢复。

旧式 `event` 通知仅用于兼容串口和终端，格式见 [SDK 类型](../sdk/rust/src/models.rs)。新插件使用 `workspace_event` 或 `panel_event`。进程隔离不提供操作系统沙箱。

## React 面板

```ts
type PanelProps = {
  lang: string
  query: (params: object) => Promise<unknown>
}
```

面板以 ESM 加载，使用宿主共享的 React 和 JSX 运行时。导出具名函数 Panel，参考 [index.tsx](../templates/basic/frontend/src/index.tsx)。query 始终发送给当前插件的 query 方法。捕获 Promise 异常并显示错误，卸载时清理计时器、资源和订阅。使用局部样式和完整 Tailwind 类名，构建器会从引用的源文件生成 panelStyles。避免修改全局样式、读取其他插件或依赖宿主内部对象。

### 面板会话

- 新面板使用 [PanelProps](../sdk/react/workspace.ts)。在 plugin.toml 填写 `icon` 和 `locales.zh` 的 title、description，禁用时也能显示本地化信息。启用后的图标通过 `Icon` 提供。
- `sidebar: false` 将入口放在扩展中心卡片内，省去独立标签。旧宿主忽略该字段，保留原标签。
- `resident` 会保留组件实例，隐藏时收到 `active=false`。插件应停止渲染可见内容并清理高频操作。`fullHeight` 隐藏权限摘要，`scroll` 启用外层滚动。`activity` 提供员工、房间、审批摘要与活动事件，`workIntervalMs` 设置全局工作状态刷新间隔，范围 5000 至 3600000 毫秒。多个订阅者共用最短间隔。
- `session.request('query', params)` 与 query 属性调用同一个插件进程。串口、终端和项目审查另有宿主授权的请求。关闭设备或 Shell 需要显式请求，离开标签只停止前台交互。`session.setIndicator(true)` 点亮标签状态。
- Rust 调用 `airoom_plugin_sdk::panel_event("updated", data)`，面板以 `session.subscribe('plugin:updated', handler)` 订阅并在清理时调用返回的函数。名字遵循宿主插件 ID 字符限制。整条 JSON 行含换行最多 64 KiB。消息由宿主绑定插件和安装代次，面向已连接客户端，避免放入项目私密内容。重连后通过查询恢复状态。
- `roomScoped` 提供当前房间的消息摘要，切换房间时重建面板。`messageDecorations` 返回按钮文字、详情与跳转目标。`promptContribution` 返回建议文字和按钮标题，员工提示词仅在用户确认后更新。

### 项目扩展

支持项目扩展的宿主会调用面板导出的 `workspaceExtension(lang)`，读取本地化标题、说明、图标、布局和消息菜单。类型见 [workspace.ts](../sdk/react/workspace.ts)，用 `import type` 从 `@airoom/sdk/workspace` 导入。面板检查可选属性 `host`，缺少项目时应提示用户。普通面板仍然可以只使用 `query`。

- 消息操作只接收用户选中的消息，按对话顺序提供 ID、发送者、正文和可选的选中文字。声明 `multiLabel` 后可多选。操作 ID 在同一插件内唯一。
- `host.openDialog` 挂载插件组件，`openMessage` 定位当前项目内的原消息，`copyText` 复制文本。`refreshPanel(true)` 会展开面板，省略参数时只更新 `refresh`。
- `host.records` 按项目和插件 ID 分区。每条记录最多 16 个字符串字段，键长 1 到 128 字节，字段序列化后最多 16 MiB。创建时可关联一条消息，来源删除时清空关联。列表按更新时间倒序，搜索所有字段值，每页 50 条，字段仅返回前 256 个字符。用 `offset` 翻页，`read` 取全文，更新和删除携带 `revision`。遇到 `conflict` 时保留草稿并提示刷新。
- 仅官方来源和确认过的本地开发包可使用项目接口。禁用、卸载或升级会使旧实例的后续请求失效。卸载保留记录。面板与宿主共用运行环境，分区用于防止误操作，加载前仍须信任插件。

## 文件和签名

发布目录、签名清单和文件名使用相同的 `linux-x86_64` 或 `macos-aarch64`。源码目录可通过可选的 `platforms` 数组限制某一插件的适用平台，默认包含两种。插件主程序及所有硬件辅助程序都要与平台匹配。

每个归档按 `airoom-<id>-<version>-<platform>.tar.gz` 命名，内部包含 `<id>/plugin.json`、`<id>/panel.js`、`<id>/airoom-plugin-<id>`。额外资源由 `packageAssets` 声明，无额外资源时填写空数组，最多 32 个扁平文件，单个名称最长 128 字节。每个文件都要列入 sha256。保留 source.json、generation、disabled。工具描述由 toolContributions 引用，项目审查默认项与输入映射由 bmad.workflow 声明。禁止链接、重复文件、其他路径或额外文件。压缩包最多 24 MiB，解压流最多 128 MiB，单文件小于 64 MiB，清单最多 64 KiB。

清单签名覆盖 payload 字符串的原始 UTF-8 字节。Ed25519 签名编码为十六进制，外层 JSON 字段为 `payload`、`signature`，社区签名目录与清单还应包含 `publicKey`（32 字节 Ed25519 公钥的小写十六进制）。payload 解码后有 id、api、panelApi、packageAssets、version、platform、title、description 和 sha256，其中 sha256 将各文件名映射到小写十六进制摘要。浏览器和桌面 UI 在加载面板前会再次核对签名与脚本摘要。

## 可选技能和 BMAD 检查

[hardware/bmad.json](../extensions/hardware/bmad.json) 是硬件插件示例。打包脚本将其内容写入签名清单的可选字段 `bmad`。插件 API 仍为 1。宿主未启用对应能力时保留普通流程。重新签名暂存包时，源码声明必须与构建时的清单一致。

- 使用 `schema: 1`。技能 `id` 唯一并与 Markdown 文件头一致。打包时读取受签名保护的 `skills.json`，或将插件 `skills` 目录中对应的文档嵌入清单。员工偏好以 `plugin:skill` 表示手动绑定，`!plugin:skill` 表示禁用，两者都移除后恢复自动匹配。
- `bind` 声明自动关联的基础技能，`chat` 控制对话加载，`stages` 限定任务阶段。技能上的 `checks` 非空时须命中已选项目。所需 `tool` 必须实际可用。以上声明均不能授权。
- 顶层 `stages` 用本地 ID 注册最多 24 个可选标准分工。每项填写 `title`、`titleZh`、`description` 和适用的 `flows`，可用 `skills` 列出优先匹配的技能。宿主将启用的阶段以 `插件ID:阶段ID` 发布到 `BMAD_TEAM_CATALOG.stages.plugins`。任务卡的 `team[].stage` 和技能的 `stages` 使用完整 ID。每项在同一任务中最多一次，按行序执行，权限只读。`review: true` 允许排在开发之后的审查阶段用 `[BMAD_FIX]` 请求返工。阶段被停用或定义变化时，宿主保留原进度并阻止继续执行。
- `team` 按阶段列出基础技能的优先顺序。`tracks` 提供专业方向 ID、中英文名称和对应阶段的推荐覆盖项。只在已有群成员中推荐。
- 顶层 `checks` 声明可选检查项目。宿主适配器负责工程范围、权限和证据校验。仅新增清单声明无法注册可执行的任务操作。
- `sharedInputs` 列出可共享输入的其他检查项。例如 `I2C` 和 `MOSFET` 可以从 `power` 获取电源轨电压。宿主仍校验输入摘要，只有勾选的项目参与验收。
- 插件声明 `regeneratePlacement: true` 时，兼容宿主可在用户发起的 `native` 预览请求顶层设置同名标志。插件从修改后的 PCB 重新导出 `placement.csv`，排除不装件并核对位号、坐标、角度和面别。预览返回 `placement.sha256` 和 `copyRevision`。批准后才保存副本，不生成生产批次。员工调用不能设置该标志。

硬件适配器锁定工程和版本，通过 `review.plan` 发送已确认的参数。报告需包含完整的 `checks`、`rows`、工程路径、版本、`contextId`、`checkedAt`、各项输入摘要和实际检查结果。核对已保存批次时需返回 `batchRevision`。缺少必检项或数量不符会阻止验收。可选 `assembly` 和 `simulation` 用于装配、仿真联查。其他电气输入参见[审查指南](../extensions/hardware/docs/hardware-audit_zh.md)。

硬件包仅在助手支持 `--bmad` 时声明 `scopedMcp: 1`。该模式通过当前轮次专用的 Unix 套接字转发请求，由宿主逐次校验并记录结果。只有用户通过宿主界面才能批准预览并另存新副本。

## 验收

1. 测试合法参数、缺字段、错误类型、超限和业务失败，失败响应保留原请求 ID。
2. 独立测试握手、关闭和重新启动。不应在握手阶段产生持久副作用。
3. 使用受信任的开发构建检查面板安装、禁用、重启、升级和卸载。确认工作区文件不受影响。
4. 对调两个包、改动一个文件或破坏签名，宿主应该拒绝安装。升级失败时原版本仍可打开。

## Roomies 面板

像素办公室根据 `activity` 的项目员工、分组、未读私聊与活动事件自行安排会议座位，使用 `activity.openChat(id)` 打开私聊。[独立桌宠](../extensions/desktop-pet/README_zh.md)根据已加载项目的工作状态和未读计数计算心情和提醒。收起侧栏后保留组件以同步悬浮窗。

可选的 `activity.bmadActions` 列出当前项目需要人工处理的群聊任务。用 `roomId` 匹配会议室，`roomName` 和 `label` 用于展示。`open()` 打开对应任务，不会自动确认。旧宿主可能仅提供跨项目总数 `tasks`。

### 桌宠 query 接口

仅本机桌面端发送控制请求。浏览器和 SSH 客户端可在扩展中心打开预览。桌宠支持以下操作。

| `action` | 行为 |
| --- | --- |
| `status` | 查询当前状态 |
| `show`、`hide` | 显示或收回并记住选择。`show` 省略 `mood` 时沿用已有设置 |
| `restore` | 按保存的显示状态恢复窗口，主动收回后保持隐藏 |
| `sync` | 同步活动、计数和语言，保留右键菜单设置 |
| `pick`、`chase` | 分别传入整数 `coat` 或布尔值 `chase`，单独切换猫咪或移动跟随 |
| `update` | 应用整组设置，未传的可选字段使用默认值 |
| `heart`、`fish`、`toy`、`sleep` 等 | 在可见的悬浮窗播放互动，六个通知键也可用于试播 |

`restore`、`sync` 和 `update` 要求 `mood` 为 `idle`、`busy` 或 `waiting`。`show` 传入 `mood` 时也接受同一组参数。可选字段包括画风 `style` 和猫咪 `coat`（整数 0 至 2）、边长 `size`（整数 90 至 280，默认 180）、分类计数 `notices` 和布尔值 `follow`（目光跟随）、`chase`（移动跟随）、`quiet`（减少动态）、`alerts`（消息提醒）、`english`。桌面背景 `background` 支持 `transparent`、`auto`、`day`、`night`。显示、恢复和同步优先沿用已保存的桌面外观与开关，缺失字段从客户端迁移。

响应包含 `visible`、`unsaved` 以及当前猫咪、画风、大小、背景和四项开关。窗口初始化后还会返回 `movable`。桌宠 v1.1.3 起，开启移动跟随但 GNOME 扩展读取失败时会返回 `waylandFallback: true`，提示目前只能跟随 X11 窗口。当 `unsaved` 为真时，应提示本次设置未能保存。启动恢复失败可重试 `restore`，收到 `visible: false` 后停止轮询，直到用户主动显示。

在本地 Linux 图形桌面运行 `cargo run --locked -p airoom-plugin-desktop-pet -- --preview` 可单独预览桌宠，右键选择「退出」。虚拟 X11 测试使用 `GDK_BACKEND=x11 xvfb-run -a cargo test --locked -p airoom-plugin-desktop-pet --test lifecycle -- --include-ignored`。无显示环境运行普通测试即可。
