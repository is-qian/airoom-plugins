# airoom 与 KiCad

[English](kicad-integration.md) · **简体中文** · [文档](../../../README_zh.md#文档)

[原生编辑和迁移](kicad-native_zh.md) · [硬件设计与验证](hardware-audit_zh.md) · [工程验收](hardware-engineering_zh.md)

## 从空项目开始

1. 打开「硬件 → 原生 KiCad 编辑 → 新建工程」，或选择「新建四层示例」。编辑框填写 [plan 对象](../backend/src/hardware/native-example.json)。可用「请员工设计」把当前计划插入聊天草稿。
2. 员工使用 [hardware-design 技能](../skills/hardware-design.md)，按 `hardware-edit` 提交完整请求。点击聊天里的「在硬件面板打开」后，核对工程和操作，再执行预览。
3. 审核图纸、网表、BOM、ERC、DRC 和同步结果。批准只会将副本另存为新目录。机械设计在保存后从「结构」进入。生产文件使用「检查并预览生产包」单独审核。

## 员工交付与已有工程改版

- 在员工设置的「补充岗位技能」选择岗位，核对将添加的技能，点击补充并保存。只做增量绑定，已有自定义项和权限保留。旧版架构、原理图、PCB 员工若仍含模板的只读条款，可单独点击更新提示词，检查后保存。外部 CLI 和通用文件写入继续遵守原有授权。
- 已有原生文件可直接打开，聊天里用行内代码或 Markdown 链接给出工作树相对路径，例如 `Board/Board.kicad_pro`。不扫描压缩包。硬件面板收到当前房间员工完成事件后刷新，打开修改页时保留未保存输入。聊天按钮可直达文件、设计稿或单项和批量修改提案。多个同名工程需要明确目录。
- 「PCBA 3D」直接读取 PCB 的板厚、板框、封装、安装面、旋转、焊盘及直线走线。优先使用制造层轮廓，缺少时从焊盘估算。高度为示意。异形边界可能退化成矩形，最多绘制 6000 个细节和 128 个钻孔，不加载外部三维模型。CLI 不可用时也能查看。
- 「修改与版本」可原样复制，或选择最多 32 个不同位号，先预览改值，再批准另存。旧聊天的 `hardware-revision` 仍可载入。旧值不符、共享图页位号有歧义或回读结果不符时停止。变更仅设置对应器件值，须复核料号、额定值和网络。源工程中的旧稿仅供查阅。
- 每次保存创建 `hw-v-<时间>-<标识>`，保留工程主文件名，复制所引用的图页、同名规则、同目录的库表、符号库与 .pretty 封装库，不复制外部依赖、旧检查报告和生产输出。受支持的同级本地库计入版本摘要。版本记录 `airoom-version.json` 包含父工程、父摘要、新摘要、时间和本次参数变化。历史页可打开旧版本，再另存分支。历史依赖实际目录，外部删除或覆盖文件后无法凭记录还原。直接写入的原生工程可以作为起点，自动建立父子关系仅适用于面板另存。
- 回归运行 `cargo test -p airoom-plugin-hardware --lib native_versions` 和 `./plugin test-ui hardware`。在隔离项目交付带本地库的工程，验证自动刷新、聊天跳转、正反面封装、参数另存、重新打开上版和源文件不变。审批前修改原图应拒绝旧版请求。

## 已有工程查看

在 airoom 打开包含 KiCad 文件的项目，进入右侧「硬件」。工程列表来自当前房间的工作树。相同目录下同名的 `.kicad_pro`、`.kicad_sch` 和 `.kicad_pcb` 会合并为一项。独立的子图也可单独出现。检查整个工程时请选择根图或工程文件。修改文件后点击刷新。面板显示的是已保存的版本。

- 简图可切换原理图文件与 PCB，搜索器件和焊盘。单独打开本机 PCB 文件也可查看 PCBA 3D。
- KiCad CLI 可用时，点击原理图、PCB 正面或背面生成 SVG。原理图支持切换导出页，PCB 每面显示对应铜层、丝印及板框。支持缩放、拖动与放大查看。
- 点击 BOM、网表、ERC 或 DRC 生成对应报告。筛选后点击一行可将内容插入聊天草稿。简图沿用文件中的原始位号，重复子图的实际位号以整套图纸和网表为准。
- 普通聊天中，具备文件权限且使用内置工具的模型可以调用 `hardware_query`。先用 `discover` 发现工程，再用 `inspect` 获取版本与图页。用相同的 `path` 和 `revision` 调用 `netlist`、`bom`、`erc` 或 `drc`。可用 `query` 筛选，`offset` 翻页，每次最多 40 行。BMAD 保持原有工具范围。

运行时优先从 PATH 的绝对目录查找 `kicad-cli`。Linux x86_64 还会查找用户数据目录中的 `dev.airoom.desktop/kicad/usr/bin/kicad-cli`。Apple Silicon 还会依次检查个人和系统「应用程序」目录里的 `KiCad/KiCad.app`、`KiCad.app`，最后尝试[已安装的 Backplane CLI](hardware-audit_zh.md#安装与验证)。Linux 原有验证版本为 9.0.8。没有 CLI 时可浏览简图。只对可信工程执行 CLI，临时副本不提供操作系统级隔离。

扫描跳过隐藏项、常见构建目录和符号链接，最多检查 30000 项并列出 500 个设计。单文件及单项输出上限 8 MiB，工程输入上限 32 MiB，最多 128 页、24 层。仅支持普通相对图页路径，拒绝父目录引用、变量及符号链接。缺页或循环时禁用 CLI。CLI 最多并发两项，每项限时 30 秒。输入摘要覆盖同名工程、设计规则、PCB、根图和子图。另纳入同目录本地库、工艺档案及贴装表。仅允许受支持的本地库表条目进入临时工程。具有配对原理图时 DRC 同时检查一致性，结果中查看 schematic_parity_checked。错误数为零不能作为投板结论。

使用文末的 Backplane 样例可以通过以下命令复测集成路径。变量指向存放五个设计文件的目录。

```sh
AIROOM_KICAD_FIXTURE="$PWD/sample" cargo test -p airoom-plugin-hardware --lib hardware::tests::real_kicad_exports -- --ignored
```

## 后续原位编辑方案（尚未开放）

以下为未来原位编辑的设计讨论，当前版本仅在隔离副本中执行原生操作。现有接口见[原生编辑](kicad-native_zh.md)。

以“找出 R1 接到哪里，把它从 1.5 kΩ 改为 2.2 kΩ”为首个端到端用例。

1. 用户在当前群聊右侧选择工程。面板显示工作树、原理图页、PCB 图层和最近一次检查所用的文件版本。
2. AI 查询网表，按原理图页实例、器件标识和引脚列出连接，说明变更范围。位号只用于显示，重复实例需要明确选择。
3. AI 在隔离副本中修改阻值。面板展示原值、新值、变更前后原理图、物料差异、网络差异和检查结果。该例预期网络连接保持不变。若 PCB 同步也会改动，单独列出对应文件和变化。
4. 用户批准指定版本的改动后才应用。测试成员从落盘版本重跑检查，BMAD 记录证据和未检查项。用户拒绝时丢弃副本。

第一阶段交付前两步以及只读检查。第二阶段交付后两步。先验证一次真实的器件修改，再扩展到放置器件、连线、PCB 布局和布线。

## 接入边界

保留 airoom 的群聊、模型、任务、授权和 Git 管理。硬件服务在项目所在机器运行，桌面、网页和 SSH 共用同一套工程选择规则。远端缺少工具时报告远端缺失，禁止改用本机同名文件。

| 位置 | 拟承担的职责 |
| --- | --- |
| `crates/airoom-core/src/runtime.rs` | 复用当前房间工作目录解析。拒绝失效房间、已移除的工作树和越界路径。 |
| 新增 `extensions/hardware/backend/src/hardware/` | 工程与依赖解析、工具探测、KiCad CLI、结构化报告、预览缓存。编辑阶段增加 IPC 适配、锁和恢复记录。 |
| `crates/airoom-core/src/tools/mod.rs`、`skills.rs` | 向使用内置工具的模型注册查询、检查、提案工具。技能说明解释器件、网络与检查证据。 |
| `src-tauri/src/main.rs`、核心库的 `web` 模块、`ui/src/api.ts` | 桌面命令和远程接口调用同一服务。身份、房间和可用权限来自服务端上下文。 |
| `ui/src/components/RightPanel.tsx`、`ui/src/App.tsx` | 增加硬件页，支持选工程、切图页与图层、查看问题、把选中对象带入聊天。 |
| 核心库的 `cli_protocols`、`orchestrator`、`bmad` 模块 | 按提供商能力接入受限工具，传递任务阶段和检查证据。保留现有固件工作树和串口流程。 |

### 后端选择

- [标准 KiCad CLI](https://docs.kicad.org/9.0/en/cli/cli.html) 负责 SVG、BOM、网表、ERC 和 DRC。首版显示已保存版本。启动时探测版本和子命令，逐项标注可用性。文件变更时重新生成预览。
- [Backplane KiCad IPC](https://github.com/BackplaneWorks/Backplane/blob/1f4ddfb/docs/kicad-ipc.md) 负责结构化编辑。独立适配运行时、描述符及传输层，按工程复用会话。先探测版本、协议和所需命令。缺少能力时保留可用的只读功能，禁止退回文本替换。实时共同编辑另行验证 [coedit 协议](https://github.com/BackplaneWorks/Backplane/blob/1f4ddfb/docs/kicad-coedit.md)，首版只在隔离副本编辑。
- 不直接复用 [Hub 内置 MCP 地址](https://github.com/BackplaneWorks/Backplane/blob/1f4ddfb/docs/FIRST-TURN.md)，它与 Backplane 的线程和进程代次绑定。另起完整 Hub 会引入第二套会话、写入权限和 Git 管理。若后续上游提供独立且稳定的硬件服务接口，可替换适配层。
- airoom 内置工具和外部 CLI 分别接入。先用内置工具验证原型，并用同一服务为支持 MCP 的 CLI 提供逐会话授权的适配器。每个提供商单独验收。通用文件写入、Shell 和外部 CLI 有各自的权限。要求强制审批时，执行进程只能写隔离副本，原工程只允许受信服务写入。无法隔离时明确提示该限制。

## 最小接口

| 调用 | 输入和结果 |
| --- | --- |
| `hardware_discover` | 在当前房间列出相对路径、工程标识、缺失依赖和运行时能力。多工程时要求选择。 |
| `hardware_inspect` | 输入工程、版本、页实例及位号或网络名。返回属性、引脚、网络端点和证据来源，限制条数并支持分页。 |
| `hardware_preview` | 输入工程、版本、页实例或图层。返回与调用方绑定的预览标识，按需读取图像。 |
| `hardware_check` | 输入工程和检查集合。返回输入版本、工具版本、每项执行状态、错误、警告、排除项和未执行原因。 |
| `hardware_propose` | 输入工程、基线版本、目标对象和限定操作。输出变更标识、文件清单、语义差异、检查结果与预览。 |
| `hardware_apply` | 用户界面提交已批准的变更标识。服务端复核授权、基线和候选内容。模型无权自行批准。 |

每次调用由服务端绑定工作区、房间和成员。显式选择工作树后，读取、预览、修改和复查都针对同一份工程。禁止隐式切回主目录。缓存键包含工作树、工程、依赖内容摘要、工具版本和参数。切换房间时丢弃过期响应。

### 运行与恢复

1. 解析根图及其递归引用，分别记录文件依赖和图页实例。拒绝越界链接、循环引用和未解析的外部依赖。工程不完整时可展示已有部分并注明缺失，禁止判定完整通过。
2. 对受控副本调用固定参数的 CLI，输出到独立临时目录。限制并发、执行时间、文件数和输出大小。运行时可取消。SVG 以隔离图片方式显示，禁止把原始标记插入页面。日志和导出网表先去除本地路径再提供给模型。
3. 分开显示执行状态和设计问题。解析 ERC 各页及 DRC 的违规、未连接和一致性结果。必检项缺失、超时、报告损坏或输入改变时标为未完成或已过期。警告和排除项可追溯。AI 判断与工具报告分别展示。
4. 编辑时按真实工程路径串行应用。检测到外部编辑器持有未保存内容或无法判断写入安全时暂停应用。审批期间源文件或提案变化均使批准失效。保留修改前快照和逐文件恢复记录，部分写入失败时只回退本次写入且未再次改变的文件，遇到外部改动则保留两份内容供核对。
5. 先启用只读服务，再单独启用编辑。关闭编辑后仍可预览和检查。停用整个模块后普通工程不依赖 KiCad。后续按需扩展生产文件审查、3D 和机械设计。

## 可复现验证

使用 [Backplane 测试样例](https://github.com/BackplaneWorks/Backplane/tree/1f4ddfb/test/files/fixtures/plot) 的副本，在空白试验目录中把样例放到 `sample`。以下命令适用于本次实测的 Linux 和 KiCad CLI 9.0.8。

```sh
mkdir -p report incomplete
sha256sum sample/*.kicad_sch sample/*.kicad_pcb > report/before
kicad-cli sch export svg -o report/schematic sample/ecc83-pp.kicad_sch
kicad-cli pcb export svg --layers F.Cu,F.Silkscreen,Edge.Cuts --mode-single -o report/board.svg sample/ecc83-pp.kicad_pcb
kicad-cli sch export bom -o report/bom.csv sample/ecc83-pp.kicad_sch
kicad-cli sch export netlist --format kicadxml -o report/netlist.xml sample/ecc83-pp.kicad_sch
kicad-cli sch erc --format json -o report/erc.json sample/ecc83-pp.kicad_sch
kicad-cli pcb drc --format json -o report/drc.json sample/ecc83-pp.kicad_pcb
kicad-cli sch export svg -o report/full sample/complex_hierarchy.kicad_sch
cp sample/complex_hierarchy.kicad_sch incomplete/
kicad-cli sch export svg -o report/missing incomplete/complex_hierarchy.kicad_sch
sha256sum -c report/before
```

本次得到原理图和 PCB 的 SVG、11 行 BOM 数据、15 个网表元件和 13 个网络。R1 的 1 脚与 U1 的 1、7 脚同网，2 脚与 C2 的 2 脚、U1 的 8 脚同网。源图和 PCB 摘要保持一致。

两项检查进程都返回 0。临时环境未配齐库，ERC 有 43 条库相关警告，DRC 有 15 条库相关警告和 2 条丝印间距警告。数量受库配置影响。另一次 DRC 加上 `--exit-code-violations` 后返回 5，报告仍可解析。

层次图两次引用同一子图 `ampli_ht.kicad_sch`。省略该文件后，导出仍返回 0 且仍有三页，两个子页的 SVG 分别从约 1.4 MiB 缩至约 64 KiB。因此要用依赖解析验证输入完整性，页数、文件大小和退出码均不足以证明完整。

## 集成验收清单

以下是完整接入的验收目标，包括尚未实现的编辑、恢复和跨端验证。

| 层级 | 操作 | 预期结果 |
| --- | --- | --- |
| 单元 | 输入重复子图实例、缺页、循环引用、指向工程外的链接 | 保留不同实例，明确缺失项，终止循环，拒绝越界 |
| 单元 | 输入带警告、未连接、缺失字段、未知版本或损坏的报告 | 正确归类。无法解析的必检项不能显示通过 |
| 集成 | 两个工作树同名工程设不同阻值，分别查看和提问，中途切换房间 | 图、答案、报告与所在工作树一致，旧响应不会覆盖新房间 |
| 集成 | 缺少 CLI、子进程超时、取消后重试、检查中修改子图 | 原因可见，资源可回收，旧结果失效，原工程无额外变更 |
| 联调 | 在隔离副本改 R1，拒绝一次、批准一次，再由独立测试成员复查 | 拒绝后源文件不变。批准后阻值符合预期、网络不变，无额外文件改动 |
| 联调 | 两个成员同时提交，审批后人工改图，模拟多文件应用中断 | 过期提案被拒绝，恢复不覆盖人工改动，未完成恢复可追踪 |
| 回归 | 分别用内置模型、外部 CLI、SSH 连接和未安装 KiCad 的普通项目运行 | 每条接入路径独立验证授权和执行位置，普通聊天、Git、BMAD 和串口不受影响 |

## 从已有 PCB 创建独立结构版本

在当前工作树选择 KiCad 工程，进入「硬件 → 结构」。本机临时文件查看模式只预览板子。已有工程无需 airoom 设计稿。面板第一次根据 PCB 生成建议参数，此后优先打开同一工程基线的最近结构版本。对话中的员工提案可通过「在硬件面板打开」单独审核。

### 员工和面板的共用接口

- 硬件工具使用当前工作树。具备文件权限的员工调用 `hardware_query`，将 `action` 设为 `mechanical`，用 `path` 指定 discover 返回的工程。首次省略 `plan` 取得建议参数。返回 `revision`、`board`、`plan`、`issues` 与 CAD 可用状态。员工每页最多获得 40 个器件，按 `offset` 翻页。后续检查带原始版本摘要和完整新参数。
- 如果员工无法直接调用工具，使用「请员工设计」把当前参数、前 40 个器件和孔位送入聊天草稿。员工按 `mechanical-design` 的约定交付一个 `hardware-enclosure` JSON 代码块，字段为 `path`、`revision` 和 `plan`。新建电路先提交 `hardware-edit`，批准后选用新版本设计外壳。
- 用户修改参数后点击「更新预览并检查」。有冲突时不能保存。只有用户端可调用 `save_enclosure`，提交路径、版本、已检查参数和界面显示的 `cad` 状态。服务重新提取并检查，导出前后核对工程摘要。每次另存到当前工作树根目录的 `hw-case-日期-时间-随机标识`。目录已存在、源板已修改或 CAD 导出失败时终止，临时目录自动清理。
- `enclosure.json` 保存相对板路径、工程基线、结构参数和文件摘要。旧基线的记录带警告，选中后基于当前 PCB 重新检查。已关联的接口和安装柱按位号重算，参见[PCB 接口、开孔和支柱联动](hardware-engineering_zh.md#pcb-接口开孔和支柱联动)。未关联的孔号按 Y 再按 X 排序，板变更后须人工核实。版本与普通聊天解耦，后续任务可以引用结构目录、基线和交付清单。当前未改 BMAD。通用 Shell 和其他写文件工具仍各自受权限管理。

### 几何与运行时

支持带明确板厚、边长 5–500 mm 的矩形板和单一正交多边形，板框可为 gr_rect、闭合 gr_line 或 gr_poly。仅把直径 1.5–10 mm 的圆形非金属化钻孔作为安装孔候选。外壳参数使用板左上角相对坐标，X 向右、Y 向下，Z 自 PCB 底面向上，全部为 mm。三维和 CAD 输出将 Y 取反。底壳和上盖采用共同装配坐标，导入切片软件后分别放到打印平面。

Rust 服务负责尺寸校验、器件包络、背面焊盘与支柱冲突检查及 OpenSCAD 输出。三维视图使用同一组几何参数。初始灯窗和连接器窗口依据 D、J 位号建议，器件高度采用估值，建议对照数据手册修订。可选择上盖压柱与 PCB 共用安装孔，盲导孔未建螺纹。可配置顶部直插、PCBA STEP 实体检查和矩形探头沿任意直线的插入检查。未加载的器件、紧固件、转动轨迹、线缆、散热和打印公差仍需另行确认。

本机使用独立 Python 环境中的 Open CASCADE 生成底壳和上盖各自的 STEP、STL。Linux 可在用户数据目录安装以下可选依赖。

```sh
cad_env="${XDG_DATA_HOME:-$HOME/.local/share}/dev.airoom.desktop/cad-v1"
uv venv --python 3.12 "$cad_env"
uv pip install --python "$cad_env/bin/python" cadquery-ocp-novtk==8.0.1.1.0
```

服务器或远程工作树须在执行服务一侧部署。缺少运行时仍可生成 OpenSCAD、几何数据、检查报告和版本清单。导出脚本由程序内置，读取固定文件名的数值几何，45 秒超时，回读 STEP 检查每个零件是否为单一有效实体。不会执行员工提供的脚本。

### 回归验证

1. 运行 `cargo test -p airoom-plugin-hardware --lib hardware::tests::` 和 `./plugin test-ui hardware`，后者使用 Node 22。覆盖旋转孔位、底面器件、侧开孔、窗口、旧基线、重复支柱、只读工具、结构版本回读和提案解析。
2. 在隔离工作树放入四孔矩形板副本。检查排针焊孔未被选择，依次切换开盖、合盖、爆炸图、底壳、上盖与半透明模式。调低净空并设置一个未开窗器件的高度超过净空，应显示冲突且禁止保存。
3. 修正后另存，核对原始工程摘要不变、清单文件摘要正确，重新打开后可以基于旧版本继续调整。等待确认期间移动 PCB 上的器件，原提案应被拒绝。
