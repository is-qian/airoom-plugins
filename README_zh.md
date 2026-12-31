# airoom-plugins

[English](README.md) · **简体中文**

这里维护 [airoom](https://github.com/is-qian/airoom) 的七个官方插件、Rust SDK、React 面板和发布流水线。仓库可以单独克隆，也可以放在 airoom 的 `plugins/` 目录。构建只读取本仓库，使用自己的 Cargo 和 npm 锁文件。主程序可以在没有本仓库的情况下编译。

| 插件 | 后端 | 界面 | 额外条件 |
| --- | --- | --- | --- |
| 串口工具 | [serial](extensions/serial/backend/src/main.rs) | [SerialPanel](extensions/serial/frontend/src/index.tsx) | 主机有设备访问权限 |
| 终端 | [terminal](extensions/terminal/backend/src/main.rs) | [ProjectTerminal](extensions/terminal/frontend/src/index.tsx) | 项目所在主机有可用 Shell |
| 硬件设计 | [hardware](extensions/hardware/backend/src/main.rs) | [HardwarePanel](extensions/hardware/frontend/src/index.tsx) | KiCad 和 CAD 运行时另装 |
| [笔记本](extensions/notebook/README_zh.md) | [notebook](extensions/notebook/backend/src/main.rs) | [Notebook](extensions/notebook/frontend/src/index.tsx) | 打开项目后可摘录聊天和搜索笔记 |
| [像素办公室](extensions/pixel-office/README_zh.md) | [pixel-office](extensions/pixel-office/backend/src/main.rs) | [Pixel Office](extensions/pixel-office/frontend/src/index.tsx) | 需要支持项目员工和分组的宿主 |
| [独立桌宠](extensions/desktop-pet/README_zh.md) | [desktop-pet](extensions/desktop-pet/backend/src/main.rs) | [Desktop Pet](extensions/desktop-pet/frontend/src/index.tsx) | Linux x86_64 和 GTK 3 运行库，悬浮窗需本机图形桌面 |
| [CLI 切换器](extensions/cli-switch/README_zh.md) | [cli-switch](extensions/cli-switch/backend/src/main.rs) | [CLI Switch](extensions/cli-switch/frontend/src/index.tsx) | 项目所在主机安装 Claude Code、Codex CLI 或 agy |
| Hello 示例 | [templates/basic](templates/basic/backend/src/main.rs) | [Hello](templates/basic/frontend/src/index.tsx) | 开发示例，默认不发布 |

## 像素办公室与独立桌宠

| [像素办公室](extensions/pixel-office/README_zh.md) · 当前项目 | [独立桌宠](extensions/desktop-pet/README_zh.md) · 跨项目提醒 |
| --- | --- |
| <img src="https://raw.githubusercontent.com/is-qian/airoom/main/docs/screenshots/pixel-office-zh.png" width="462" alt="两场群聊会议中，红信封标出未读私聊"> | <img src="https://raw.githubusercontent.com/is-qian/airoom/main/docs/screenshots/desktop-pet-zh.png" width="462" alt="小猫举起审批牌，下方可以试播提醒或放到桌面"> |

图中使用示例团队和模拟消息。选中带红信封的员工，点击 **去私聊** 即可回复。想跟进其他已加载项目的审批和消息时，开启桌宠的 **消息提醒**。两个插件可分别安装，无需调用模型。

## 用户安装

先更新并重启 airoom。使用 SSH 或浏览器时也要更新工作区服务端。当前插件使用面板 API 2，若显示 **版本不兼容**，请先保存工作，卸载旧版后重新安装。

打开右侧 **扩展**，选择 **安装**。也可以从[发布页](https://github.com/is-qian/airoom-plugins/releases/latest)下载已签名的安装包，保留下载包原名，点击 **从本地插件包安装或升级**。

在扩展中心输入 GitHub 仓库链接，可以安装和更新签名社区插件，或确认安装自己开发的未签名通用插件包。串口、终端和硬件设计仍需官方签名。插件以当前账户权限运行，界面与宿主共享 React 环境。只安装信任的插件。

主机按账户共享安装。升级或禁用前先保存终端和硬件草稿。升级保留原启用状态。卸载保留工程、员工和外部运行时。Linux 运行 `bash extensions/hardware/scripts/install-hardware-linux.sh`，Apple Silicon 运行 `bash extensions/hardware/scripts/install-hardware-macos.sh`。Backplane KiCad 要求 macOS 26 或更新版本，详见[硬件配置](extensions/hardware/docs/hardware-audit_zh.md#安装与验证)、[原生编辑](extensions/hardware/docs/kicad-native_zh.md)和[器件库、工程导入与 BOM 编辑](extensions/hardware/docs/component-library_zh.md)。

安装包由实际运行工作区的主机决定。本地 Apple Silicon 用 `macos-aarch64`。从 Mac 连接 Linux x86_64 主机时用 `linux-x86_64`。除独立桌宠仅提供 Linux x86_64 包外，其他六个插件均支持这两种平台。浏览器和 SSH 客户端仅显示桌宠面板。Mac 上优先选择 `cu.*` 串口，在 airoom 指定物理波特率，外部客户端连接面板显示的虚拟串口。

## 文档

| 指南 | 内容 |
| --- | --- |
| [KiCad 工程](extensions/hardware/docs/kicad-integration_zh.md) | 新建设计、查看已有电路板、预览外壳 |
| [原生 KiCad 编辑](extensions/hardware/docs/kicad-native_zh.md) | 分页规划、布局布线方案比较、生产包导出 |
| [器件库与数据手册](extensions/hardware/docs/component-library_zh.md) | 嘉立创 EDA 导入、引脚核对、BOM 编辑、图纸批注 |
| [硬件设计审查](extensions/hardware/docs/hardware-audit_zh.md) | 运行时安装、电路复核、功耗与压降估算、固件引脚核对 |
| [硬件工程与机械设计](extensions/hardware/docs/hardware-engineering_zh.md) | 仿真、建模、运动、线缆、质量与间隙检查 |
| [插件接口](docs/api_zh.md) | 进程、面板、请求和包格式 |
| [发布和升级](docs/release_zh.md) | 配置签名、发布目录、验证升级 |

## 独立构建

使用 Linux x86_64 或 Apple Silicon、当前 stable Rust、Node.js 22、npm、Python 3.11 以上、OpenSSL 3。Mac 需安装 Xcode 命令行工具，使用 arm64 原生终端，签名前将 OpenSSL 3 放在 PATH 前面。Debian 和 Ubuntu 构建依赖包括 `build-essential pkg-config libudev-dev libgtk-3-dev`。无需 airoom 源码、桌面组件或 KiCad。

每个插件都在 `extensions/<id>/` 下。下面的单插件示例使用独立桌宠，Apple Silicon 请将命令中的 `desktop-pet` 换成 `pixel-office`。先进入插件仓库根目录，选择单插件或全量依赖。切换范围时重新安装依赖。

```sh
./plugin deps desktop-pet
./plugin test desktop-pet
./plugin build desktop-pet
./plugin pack desktop-pet
```

单插件打包会编译、验证文件摘要和进程握手，输出到 `target/extensions/desktop-pet/dist/`。在扩展中心选择原名安装包并确认信任。正式发布使用全量目录。

```sh
./plugin deps --all
python3 tooling/test-catalog.py
./plugin test --all
./plugin pack --all
./plugin check --all
```

- 全量构建按主机平台筛选，产物为 `target/dist/` 和 `target/plugin-catalog/<id>/`。可设置 `CARGO_TARGET_DIR` 切换输出根目录。
- `sdk/rust/` 和 `sdk/react/` 提供接口。`shared/terminal-screen/` 服务串口与终端，`shared/roomies-ui/` 服务办公室与桌宠。公共库由各面板在自己的 package.json 中声明。
- 修改插件时只编辑其目录。新增依赖时需要同步根目录的锁文件。[硬件专项测试](extensions/hardware/docs/hardware-audit_zh.md#安装与验证)另需运行时与样例工程。

## 添加插件

第一条命令在当前仓库添加插件。第二条在新目录生成可独立开发的仓库，附带 SDK、模板、构建工具和发布工作流。二选一。

```sh
./plugin new meter 'Meter' 'Read a measurement'
./plugin new meter 'Meter' 'Read a measurement' --standalone ../airoom-meter
```

在生成项目的根目录执行 `./plugin deps meter` 和 `./plugin pack meter`。修改 `extensions/meter/` 中的 `plugin.toml`、`backend/src/main.rs` 与 `frontend/src/index.tsx`。通用插件实现 query、导出 Panel，并补充校验和测试。独立发布前按[签名说明](docs/release_zh.md)配置自己的公钥。

提交 PR 时附使用场景、所需系统权限、外部依赖、测试说明和截图。未审核插件无法获得正式签名。涉及员工工具、串口权限、设备操作、后台事件或修改工程时，须单独设计宿主授权接口。通用 query 只提供面板与对应进程之间的通信。

[接口和包格式](docs/api_zh.md) · [发布、签名和升级](docs/release_zh.md) · [GitHub Actions](.github/workflows/plugins.yml) · [Rust SDK](sdk/rust/src/lib.rs)

## 来源

硬件插件内的编辑器与制造检查使用了 Backplane 代码。分发时保留 [KiCad 编辑器许可](extensions/hardware/tools/airoom-kedit/src/Backplane-LICENSE)和 [Gerber 许可](extensions/hardware/tools/airoom-gerber/src/upstream/LICENSE)。这两个副本的许可文本相同，硬件包附带 Backplane-LICENSE。外部运行时按各自许可单独分发。
