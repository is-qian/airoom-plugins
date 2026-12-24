# airoom-plugins

这里维护 airoom 的独立插件、Rust SDK、React 面板和发布流水线。仓库可以单独克隆，也可以放在 airoom 的 `plugins/` 目录。构建只读取本仓库，使用自己的 Cargo 和 npm 锁文件。主程序可以在没有本仓库的情况下编译。

| 插件 | 后端 | 界面 | 额外条件 |
| --- | --- | --- | --- |
| 串口工具 | [serial](serial/src/main.rs) | [SerialPanel](ui/src/components/SerialPanel.tsx) | 主机有设备访问权限 |
| 终端 | [terminal](terminal/src/main.rs) | [ProjectTerminal](ui/src/components/ProjectTerminal.tsx) | 项目所在主机有可用 Shell |
| 硬件设计 | [hardware](hardware/src/main.rs) | [HardwarePanel](ui/src/components/HardwarePanel.tsx) | KiCad 和 CAD 运行时另装 |
| Hello 示例 | [examples/hello](examples/hello/src/main.rs) | [Hello](ui/src/Hello.tsx) | 开发示例，默认不发布 |

## 用户安装

支持新版 airoom 扩展中心和 Linux x86_64 服务端。打开右侧 **扩展**，选择安装。也可以保留下载包原名，点击 **从插件包安装或升级**。只有经过受信任发布密钥签名的包才能安装。插件以当前账户权限运行，界面与宿主共享 React 环境。只安装信任的插件。

主机按账户共享安装。升级或禁用前先保存终端和硬件草稿。升级保留原启用状态。卸载保留工程、员工和外部运行时。硬件运行时可单独执行 `bash scripts/install-hardware-linux.sh` 安装，详见[硬件配置](docs/hardware-audit_zh.md)、[原生编辑](docs/kicad-native_zh.md)和[器件库、工程导入与 BOM 编辑](docs/component-library_zh.md)。

## 独立构建

使用 Linux x86_64、当前 stable Rust、Node.js 22、npm、Python 3.11 以上、OpenSSL 3。Debian 和 Ubuntu 构建依赖包括 `build-essential pkg-config libudev-dev`。无需 airoom 源码、桌面组件或 KiCad。

```sh
npm --prefix ui ci
npm --prefix ui test
cargo test --locked --workspace
bash scripts/build-plugins-linux.sh
python3 scripts/check-packages.py
```

- `target/dist/` 生成一个目录索引和每个插件各自的压缩包。未签名构建仅用于开发检查。
- `target/plugin-catalog/<id>/` 保存解包后的文件。检查脚本核对文件摘要并以 JSON-RPC 对每个程序发送 hello。
- 开发单个后端时可运行 `cargo build --locked -p airoom-plugin-serial`。界面构建使用 `npm --prefix ui run build`。
- 硬件联调另需专用运行时和测试数据。参见[测试环境](docs/hardware-audit_zh.md)。

## 添加一个插件

在干净的工作区中执行以下命令。脚手架会创建后端、React 面板、Cargo 成员和目录条目，并更新锁文件。

```sh
python3 scripts/new-plugin.py meter 'Meter' 'Read a measurement'
cargo run --quiet -p airoom-plugin-meter <<'JSON'
{"jsonrpc":"2.0","id":1,"method":"hello","params":null}
{"jsonrpc":"2.0","id":2,"method":"query","params":{"name":"Meter"}}
JSON
bash scripts/build-plugins-linux.sh
python3 scripts/check-packages.py
```

第一条响应包含 `{"api":1,"id":"meter"}`，第二条包含 `{"message":"Hello, Meter"}`。修改 `meter/src/main.rs`、`ui/src/meter.tsx`、`meter/Cargo.toml` 和 [catalog.json](catalog.json)，给真实业务补上参数校验和测试。不要修改宿主的插件列表。通用插件通过导出 Panel 和实现 query 接入。

提交 PR 时附使用场景、所需系统权限、外部依赖、测试说明和截图。未审核插件无法获得正式签名。涉及员工工具、串口权限、设备操作、后台事件或修改工程时，须单独设计宿主授权接口。通用 query 只提供面板与对应进程之间的通信。

[接口和包格式](docs/api.md) · [发布、签名和升级](docs/release.md) · [GitHub Actions](.github/workflows/plugins.yml) · [Rust SDK](sdk/src/lib.rs)

## 来源

硬件插件内的编辑器与制造检查使用了 Backplane 代码。分发时保留 [KiCad 编辑器许可](crates/airoom-kedit/src/Backplane-LICENSE)和 [Gerber 许可](crates/airoom-gerber/src/upstream/LICENSE)。这两个副本的许可文本相同，硬件包附带 Backplane-LICENSE。外部运行时按各自许可单独分发。
