# API 1

[English](api.md) · **简体中文** · [文档](../README_zh.md#文档)

## 登记和版本

[catalog.json](../catalog.json) 是构建输入。每个 ID 对应一个同名目录，包名为 `airoom-plugin-<id>`，独立版本来自该目录 Cargo.toml 的 package.version。使用三段稳定版本号，代码、面板或依赖发生可交付变化时提高对应插件版本。扩展中心只升级到更高版本。

```json
{
  "id": "meter",
  "title": "Meter",
  "description": "Read a measurement",
  "entry": "./meter",
  "exports": "Panel"
}
```

ID 匹配 `[a-z][a-z0-9-]{0,47}`，禁止重复。保留 project、changes、extensions、constructor、prototype 和示例 hello。serial、terminal、hardware 使用已有专用接口。入口相对于 ui/src，外部贡献使用 Panel 导出。

## 进程接口

程序在安装目录中启动，以标准输入输出传输 UTF-8 JSON-RPC 2.0，每行一个完整对象，发送后刷新。标准输出只允许协议消息。宿主不保证保留标准错误。安装和启用时会启动临时实例完成握手，避免启动时自动操作设备、写入工程或产生常驻子进程。收到 EOF 应及时释放资源并退出。

| 方法 | 参数 | 成功结果 | 使用范围 |
| --- | --- | --- | --- |
| hello | null | 包含 api 和 id 的对象，必须完全匹配 | 全部插件，由 SDK 自动处理 |
| query | 面板传入的 JSON 对象 | 可序列化的 JSON 值 | 普通自定义插件 |
| query、agent | root、request，用户请求还带 room | 查询或提案结果 | hardware 专用，宿主判定工作树及授权 |
| status、start、write、resize、close | workspace、cwd、cols、rows、data 的相应子集 | 状态或空结果 | terminal 专用 |
| list、open、close、monitor、stop、status、cancel、write、logs、lines | 见[方法分派](../serial/src/main.rs) | 设备列表、会话状态、日志或空结果 | serial 专用 |

请求、成功及失败响应示例

```jsonl
{"jsonrpc":"2.0","id":1,"method":"hello","params":null}
{"jsonrpc":"2.0","id":1,"result":{"api":1,"id":"meter"}}
{"jsonrpc":"2.0","id":2,"method":"query","params":{"name":"Meter"}}
{"jsonrpc":"2.0","id":2,"result":{"message":"Hello, Meter"}}
{"jsonrpc":"2.0","id":3,"error":{"code":-32000,"message":"Invalid input"}}
```

每个宿主按插件串行调用。握手等待 5 秒，普通调用等待 20 秒，硬件等待 600 秒。进程响应单行上限 128 MiB，通用面板请求体上限 64 KiB。超时、进程退出或响应 ID 错误会结束实例，下一次请求可重新启动。宿主不会自动重放请求。涉及写操作时应自行实现幂等校验和异常恢复。

event 通知只适用于串口和终端。允许的事件名和字段见 [SDK 类型](../sdk/src/models.rs)，其他事件会导致连接关闭。通用插件不接收工作树、房间、工具授权或密钥参数。进程隔离不提供操作系统沙箱。

## React 面板

```ts
type PanelProps = {
  lang: string
  query: (params: object) => Promise<unknown>
}
```

面板以 ESM 加载，使用宿主共享的 React 和 JSX 运行时。导出具名函数 Panel，参考 [Hello.tsx](../ui/src/Hello.tsx)。query 始终发送给当前插件的 query 方法。捕获 Promise 异常并显示错误，卸载时清理计时器、资源和订阅。使用局部样式和完整 Tailwind 类名，构建器会从引用的源文件生成 panelStyles。避免修改全局样式、读取其他插件或依赖宿主内部对象。三个已有插件的专用适配代码仅用于兼容。

## 文件和签名

每个归档按 `airoom-<id>-<version>-linux-x86_64.tar.gz` 命名，内部只有 `<id>/plugin.json`、`<id>/panel.js`、`<id>/airoom-plugin-<id>`。hardware 额外允许三个辅助程序、Backplane-LICENSE、skills.json、tool.json。禁止链接、重复文件、其他路径或额外文件。压缩包最多 24 MiB，解压流最多 128 MiB，单文件小于 64 MiB，清单最多 64 KiB。

清单签名覆盖 payload 字符串的原始 UTF-8 字节。Ed25519 签名编码为十六进制，外层 JSON 字段为 payload 和 signature。payload 解码后有 id、api、version、platform、title、description 和 sha256，其中 sha256 将各文件名映射到小写十六进制摘要。浏览器和桌面 UI 在加载面板前会再次核对签名与脚本摘要。

## 验收

1. 测试合法参数、缺字段、错误类型、超限和业务失败，失败响应保留原请求 ID。
2. 独立测试握手、关闭和重新启动。不应在握手阶段产生持久副作用。
3. 使用受信任的开发构建检查面板安装、禁用、重启、升级和卸载。确认工作区文件不受影响。
4. 对调两个包、改动一个文件或破坏签名，宿主应该拒绝安装。升级失败时原版本仍可打开。
