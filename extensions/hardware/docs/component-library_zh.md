# 器件资料与选型复核

[English](component-library.md) · **简体中文** · [文档](../../../README_zh.md#文档)

## 在硬件面板中使用

1. 「器件库」支持按标识检索 Backplane 随附的符号、封装、STEP 文件和已登记的料号。打开工程后也可搜索当前工程库。标准库查询至少两个字符，最多展示前 60 个文件。
2. 打开包含原理图的 KiCad 工程，选择「器件资料」。插件在副本中导出当前原理图的 XML 网表，按位号汇总，排除 DNP 和不计入 BOM 的符号。另列仅 PCB 的封装、装配标记冲突和多余封装。未打开 PCB 时无法判断焊盘与模型。
3. 「缺料号分组」按标称值和封装聚合。候选还要精确匹配符号。展开位号查看候选、手册链接、来源、摘要和可用的额定参数。料号字段保留图纸原值，候选不会写回。工程内链接仅用于展示。
4. 点击「下载并校验」获取已登记版本的原厂资料。下载需要 curl，PDF 行检索需要 pdftotext。未收录摘要的资料只显示链接。厂商替换文件后校验会失败，旧版缓存仍可用。检索显示 PDF 文件页序，每页仅首个命中行，表格单位和脚注需对照原页。
5. 对有原厂引脚数据的器件，下载引脚表后点击「核对引脚」。可检索引脚名或外设信号。现有映射覆盖 STM32G431RBT6 的 LQFP64 标准封装，来源为 [ST 官方引脚数据](https://github.com/STMicroelectronics/STM32_open_pin_data/tree/45c04599e2e0a788c5ed9b6218dc5a28a36041f7)。PG10 等名称可与带功能后缀的 PG10-NRST 匹配。没有对应数据时仅列符号引脚和焊盘。

## 服务与数据范围

| hardware_query 操作 | 参数 | 结果 |
|---|---|---|
| library | query，可选 path 和 revision | 资料来源和本地库文件匹配，indexStats 为随附库文件数 |
| lib_table | path 和可选 revision | 当前工程符号库和封装库的名称、项目相对文件名、可用或跳过状态 |
| components | path 和可选 revision | summary、缺料号 groups、逐位号 rows、来源 documents |
| component_pins | path、revision、plan.ref | 引脚、焊盘、原厂名称、状态和可用信号 |
| component_document | plan.mpn、query、offset | 本地 PDF 的来源、摘要、匹配页和首行。每次最多 20 页 |
| component_fetch | plan.mpn、plan.kind 取 pdf 或 pinout | 仅供用户面板触发。下载固定来源，校验后原子保存 |

员工查询 components 和 component_pins 每次最多返回 40 行，可按 query 过滤并按 offset 翻页。汇总数据对应整个工程。工程读取前后复核设计版本，资料缓存和工具版本应另行记录。资料内容按外部数据处理。

SQLite 只缓存随附库文件标识和相对路径。目录变动触发事务重建，持久缓存不可用时尝试内存索引。文档以 SHA-256 命名。macOS 默认缓存位于 `~/Library/Caches/dev.airoom.desktop/components`。Linux 默认缓存位于 `~/.cache/dev.airoom.desktop/components`，可用 XDG_CACHE_HOME 隔离测试。关闭插件后可删除缓存，下次查询重建索引，文档需重新下载。

## 扩展与验证

- [资料登记表](../backend/src/hardware/components/sources.json) 按完整料号和种类登记。核对文档、适用型号和版本后才填写摘要。参数应带证据链接。原始 PDF、XML 和模型不打入插件包。
- [候选规则](../backend/src/hardware/components/candidates.json) 按符号、值、封装精确匹配。不要自动猜测单位或忽略后缀。新增芯片家族还需适配原厂表结构、型号和封装检查。
- 在插件仓库运行 `cargo test --locked -p airoom-plugin-hardware` 和 `./plugin test-ui hardware`。有配套运行时和辅助程序时，运行 `cargo test --locked -p airoom-plugin-hardware --lib native_assembly_exclusions_round_trip -- --ignored`，确认示例只计入 R2，列出 R1 和四个安装孔。
- 在样板副本中把一个 MCU 引脚名改错，刷新后该脚应显示冲突。原厂数据缺失、摘要错误或封装不一致时不得统计为原厂匹配。

标准库 STEP 核对路径和索引文件名，立创导入模型核对本地来源摘要。三维实体覆盖需另用 GLB 及装配报告检查。电容有效容量、功率降额、电气连接、外设复用配置和投产条件需单独验证。

## 导入和另存

打开硬件面板的「器件库管理与嘉立创 EDA 导入」。预览在临时目录完成。批准时验证项目版本并另存，放弃预览不修改工程。提案随插件进程退出而失效，最多保留 8 份，30 分钟后过期。已存在的目标不会被覆盖。

### 立创与自定义器件

- 输入立创编号，如 `C25804`。在线模式将该编号发送至 EasyEDA。首次使用通过 curl 获取并核对 easyeda2kicad 1.0.1 的 wheel 摘要，使用 Python 3 的隔离模式运行。转换器不安装到系统环境。请按来源授权使用资料。
- 已缓存转换器时，可选择与编号匹配的 EasyEDA 产品接口 JSON 记录，最大 2 MiB。离线模式不请求 STEP。在线 STEP 不可用时仍可预览二维库，预览中明确标注缺失。
- 检查原理图符号、焊盘、料号及摘要。符号引脚编号集合须与封装非空焊盘编号集合一致。重复的符号引脚编号、空引脚编号和不匹配的封装会被拒绝。KiCad 回读 SVG 仅验证可读性，仍需人工核对电气功能、尺寸、旋转和极性。
- 选择「加入当前工程副本」将同时写入两张工程库表。取消勾选则保存独立库。自定义模式可直接编辑单个 KiCad 符号库和封装的文本定义，每项上限 1 MiB。使用同一库名和封装名，不支持继承符号或附加外部模型。可从单焊盘示例开始。
- 工程库注册和取消注册适用于工程根目录下同名的 `NAME.kicad_sym` 与 `NAME.pretty`。库名使用英文字母、数字、下划线或连字符。立创专用前缀 `LCSC_` 由导入器管理。正在使用的库不能取消注册。取消注册保留文件，重新注册后恢复解析。全局库表保持不变。
- 新增原理图符号时，`schematic[].add[].symbol` 继承工程库的 Footprint、MPN、Manufacturer、LCSC Part 和 Datasheet。显式字段优先。旧实例不会自动补写。工程库昵称优先于标准库，资料页标出两种来源，跳过的库可在「器件库」中查看。

导入时保存 `LCSC_C25804.source.json` 记录及可选 STEP。工程改版按原始字节复制模型，每个模型上限 8 MiB，合计上限 24 MiB。资料报告中的 `digest_matched` 表示工程内记录、符号、封装和 STEP 一致。`model_conflict` 指模型与封装或摘要不符，`source_conflict` 指来源或库文件异常。已记录的模型缺失或不符时阻止三维加载和生产导出。本地摘要无法证明厂商身份、几何匹配或装配正确性。

### 嘉立创 EDA 工程

选择一个工程包、单张图纸或同时选择原理图与 PCB 两个文件，合计最多 8 MiB。使用 Backplane KiCad 的 `kicad-cli import` 转换并回读，查看转换消息、文件清单、图页数及 ERC、DRC。预览允许保留有检查问题的研发副本，请逐项复核图层、网络、器件和转换消息。每项检查最多展示前 30 条问题。新副本包含 `airoom-import.json`。

标准版已用单页 JSON、单板 JSON、双文件和两者打包的 ZIP 最小样例验证。标准版 ZIP 中的单页与单板会分开传给 KiCad。归档预检需要 Python 3，限制 2048 项和 64 MiB 展开大小。重复图纸、多板输出、缺失子图或未关联输出会阻止另存。专业版扩展名仅转交运行时尝试识别，尚未使用真实专业版工程验证。

### BOM 编辑

打开 BOM 页，展开「批量编辑 BOM」。选择 1 至 32 个唯一位号，可设置标称值、MPN、厂商、立创编号、封装或 DNP。留空保持原值。批量操作把相同输入应用到所有选中器件，跨型号操作前请检查选中列表。共享页、多单元及位号不唯一的器件需单独处理。有 PCB 时要求存在匹配封装。预览使用原生编辑器写入副本，再回读两侧字段，展示差异及 ERC、DRC 结果。生产包的 bom.csv 在原有四列后增加 Manufacturer 和 LCSC Part，按列名读取以兼容旧包。

### 面板请求

下列写入预览仅供用户界面调用。员工可以用 `lib_table`、`library`、`components` 和 `bom` 查询，使用原生编辑提案提交修改建议。操作已有工程时附带当前 `path` 和 `revision`。

| action | plan 字段 |
|---|---|
| component_import | lcsc、可选 step，或提供 record 字符串离线转换 |
| component_import | mode 为 custom，提供 library、symbol、footprint |
| component_import | mode 为 register 或 unregister，提供 library |
| project_import | name、files，每个元素为 ext 与 Base64 编码的 data。省略 path、revision |
| bom_edit | refs 及至少一项 value、mpn、manufacturer、lcsc、footprint、dnp |

有运行时和相邻的 airoom-kedit 可执行文件时可单独执行以下回归。

```sh
cargo test --locked -p airoom-plugin-hardware --lib bom_batch_rechecks_staged_project -- --ignored
cargo test --locked -p airoom-plugin-hardware --lib archived_drawings_require_both_outputs -- --ignored
```

## 手册审查、位号联动和图纸批注

在硬件面板的联动输入框输入完整位号，例如 `U2`。点击「原理图定位」「PCB 定位」查看简图，或用「原图高亮」「板图高亮」在 KiCad 导出图上标出器件原点。还可查看估算的 3D 实体、对应 BOM 行和器件资料。清空筛选或点击功能页签可回到全图或完整列表。

- 原理图导出文件与源文件的页序可能不同。程序匹配导出图上可见的完整位号。重复图页、多个单元或缺少唯一位置时不自动选中。SVG 位号检索仅接受英文字母、数字、点、下划线和连字符。若位号未印出，改用简图。图上标记依据 KiCad 默认毫米坐标与 SVG viewBox，3D 仅高亮封装估算体。
- 点击「器件审查」，在器件卡片中选择「手册审查」。面板展示原厂引脚、图纸引脚、焊盘和网络。未找到网络记录、仅一个端点的电源输入、引脚或焊盘冲突会标为待排查。单端点可能是有意留空，多个端点也无法证明电气正确。
- 仅检索已填写型号且摘要通过的本地 PDF，候选型号不参与。按英文关键词给出工作条件、绝对最大额定值、引脚、典型应用和封装各自首次命中的 PDF 页与文本。缺缓存时在资料卡下载。找不到资料时仍可核对网络。手册命中行可能是标题或索引，需对照原页核实表格及脚注。
- 「插入 AI 审查请求」将版本、位号、手册来源、摘要及页码线索写入聊天草稿。用户决定是否发送。员工应分别记录程序检查结果和工程判断。面板不自动判定电气适用性。

### 记录与复核问题

在原理图、PCB 正面或背面选择「圈选批注」，拖选区域，填写说明和风险等级，再点击「记录问题」。器件审查和含可识别位号的 ERC、DRC、综合检查行也可记录问题。展开「图纸批注与问题」可定位、插入聊天、标为已解决、重新打开或确认删除。切换图纸前请保存草稿。

- 本地 SQLite 按工作目录、房间和工程相对路径隔离。macOS 使用 `~/Library/Application Support/dev.airoom.desktop/hardware/reviews.sqlite`。Linux 默认文件为 `~/.local/share/dev.airoom.desktop/hardware/reviews.sqlite`，可通过 XDG_DATA_HOME 指定测试目录。内容保存在本机，未加密，未写入 KiCad 工程或生产包。每个范围最多 300 条，每条说明上限 1000 字符。
- 仅相同工程版本可定位。圈选框使用整张导出图左上角为原点的 X、Y、宽、高百分比，还须匹配视图、页序、图名及图纸摘要。摘要忽略 KiCad 自动写入的导出时间标题。版本变化时保留旧问题并停止叠加。另存工程使用新的独立列表。
- 解决、重开、删除均检查问题版本，并发冲突时刷新列表再复核。解决状态由记录者维护，不影响 ERC、DRC 或生产审批。

### 接口

员工通过 `hardware_query` 调用下列只读操作。建议先用 `inspect` 取得完整 revision，再附带 path、revision、plan.ref。按 offset 翻页，每次至多 40 行。输入的位号区分大小写且需要完整匹配。query 可进一步筛选结果行。

| action | 返回结果 |
|---|---|
| cross_probe | rows 按位号、视图、简图索引、文件、X、Y、值、层排列。坐标单位为毫米，索引 0 为 PCB，原理图从 1 开始。pcb、symbols、sharedSheet、incomplete 用于判定是否能唯一定位 |
| component_review | 仅限在装器件。rows 逐引脚列出符号、焊盘、原厂名、比对状态、原理图网络、引脚类型和端点状态。attention 是待排查引脚数，pinCount 和 vendorMatched 为未分页总数。pdfStatus、pdf、excerpts 为资料状态、来源与页码线索 |

面板专用的 `annotations` 必须附带 path 和当前 revision。不传 plan 时列出 items。创建时传 `op=create`、text、severity（high、normal 或 low）和 anchor。按位号记录用 `{ "ref": "U1" }`，区域记录用 view、index、page、drawing 和 box 四元数组。更新或删除传 `op=update` 或 `op=delete`，附 id 和 version，更新另传 resolved 布尔值。员工工具无批注读写权限。

### 复验

1. 在多页工程副本中检索 U2，确认原理图和 PCB 指向同一器件。输入不存在的位号应提示找不到，不能回退到相似位号。
2. 对已缓存 ST 引脚表及手册的 STM32G431RBT6 检查 64 个引脚，核对第 2 页员工查询从 offset 40 开始。清空隔离测试环境中的缓存后应显示资料不可用，不能判为匹配。
3. 圈选图纸并记录问题，重启插件后打开原工程和房间，确认位置相同。修改工程副本并刷新，旧批注不应覆盖新图。切换房间应看不到原列表。
4. 在插件仓库执行 `cargo test --locked --workspace`、`./plugin test-ui hardware` 和 `./plugin panels hardware`。
