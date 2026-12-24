# 原生 KiCad 编辑

先[安装硬件扩展](../README.md)，再进入「硬件 → 原生 KiCad 编辑」。新建四层示例会载入一份操作计划，点击「执行并预览」后才能看到结果。已有工程可先预演同步 PCB，查看新增或替换的封装。预演和只读查询不会产生可批准版本。审核时切换图页、PCB 正反面及修改前后的图纸，展开 ERC、DRC、BOM、器件和网络变化。检查结果有错误时仍可另存研发草稿。

## 六层分块示例

在原生编辑器选择「六层分块示例」，点击「仅预检原理图」。返回编辑后点击「执行并预览」，核对预期网表、布线约束、原理图、铜层和检查结果，再决定是否批准。示例用两个电阻演示功能分块、网络类、自定义规则、通道、过孔、走线和双面铺铜。示例料号为占位符，实际走线只用正面，不能据此评估高速板性能。

员工用 `hardware_query` 的 `native_example` 操作传入 `index: 1` 获取[完整计划](../hardware/src/hardware/native-planning.json)。以下字段位于 `native` 请求的 `plan` 中。通过 `{"describe":"place_board"}` 等请求查询详细参数。

### 原理图规划和审查

- 先用 `{"pins":{"symbols":"Device:R","rot":90}}` 查询标准符号的引脚编号、方向和位置。分块规划使用随运行时安装的符号库。各块独立使用 1.27 mm 整数网格，Y 轴向下。直接编辑和 PCB 坐标仍以 mm 计。
- `plan_check` 接收内联图纸计划，可带 `expect`。使用 1 至 64 个标题唯一的功能块，检查符号、文字、导线和连接关系。预检不会登记提案。修正阻断项后用 `create` 与 `plan_apply` 在新工程根图落图，按需附加 `board`。分块落图与 `schematic` 不能混用。已有工程或层次图继续用 `schematic` 增量编辑。
- 对已有工程选择「审查当前图纸」或传入 `{"audit":true}`。几何审查针对暂存的各张图纸，超过复杂度上限或无法解析的图页列入 `skipped`。报告最多展示 40 项。几何检查依赖符号和文字边界估算，须结合 ERC、实际网表和人工读图复核。

### 布局与布线

先保存未布线、未铺铜的板和锚点。进入「整板自动布局」，填写固定位号、移动端焊盘、同网锚点焊盘和目标距离。以两个电阻为例，以下计划固定 R1，引导 R2 的 1 号焊盘靠近 R1 的 1 号焊盘。

```json
{
  "board": [
    {"place_board":{"fixed":["R1"],"near":[["R2.1","R1.1",4,3]]},"dry_run":true}
  ],
  "constraints": {"fixed":["R1"]}
}
```

- 单独执行布局预演，检查提议移动的所有器件、距离和冲突。近邻距离是布局目标。预演时 ERC 和 DRC 对应已保存工程。点击「转为布局修改计划」后重新执行，核对实际封装位移和检查结果再批准。已有走线、过孔或铺铜的板使用局部编辑。
- `place_board` 支持功能组、去耦和禁布区。按已保存的 PCB 求解，提交前核对封装标识、面、位置和方向。拒绝移动固定或锁定器件。封装替换会核对编号焊盘集合，仍需核实引脚功能和封装尺寸。
- 叠层写操作只能有一次且排在 `board` 首项。配套运行时缺少完整的叠层写入接口，在 KiCad 打开副本之前修改并在保存后回读。启用阻抗控制标记不会计算实际阻抗。
- 局部改线支持水平或垂直直线段，`extra` 指定有方向的增量，`bends` 选 1 至 8 个交替的 45° 绕线段组。提交前检查实际线长和 DRC。空间不足、锁定、同层铜区等可能限制调整。

### 审批条件

`expect` 和 `constraints` 都是单次计划可选字段。新版本的计划应显式携带仍然适用的约束。计划未提供这些字段时不会自动沿用旧规则。

| 字段 | 检查依据 |
| --- | --- |
| `expect` | 完整列出多端网络和各自的 REF.PIN 集合。允许网络名省略首个斜杠。额外的多端网络、缺脚或错接均报告差异 |
| `minWidth`、`maxVias` | 按 PCB 中的完整网络名限制最小线宽和过孔数 |
| `maxLength`、`matchLength` | 以 mm 计，分别检查网络直线段总长和两个网络的总长差。分支全部计入，不含过孔、焊盘和铜区，含圆弧或缺少可算线段时无法通过长度检查 |
| `fixed` | 以已有 PCB 为基线，要求指定封装位号唯一，位置、方向和安装面不变 |

分块预检有阻断项、回读网表不匹配或指定布线约束未通过时，不登记可批准版本。普通图纸几何提示、ERC 和 DRC 仍需审查。允许保存研发草稿不代表可导出生产包。

## 布线失败与差分对

原生编辑器和员工的 `hardware_query` 共用以下规则。自动布线返回失败、未执行网络或耗尽预算时，整次预览返回 `status: blocked`，不会生成可批准的提案。即使非原子操作在临时副本留下部分铜线，也不会写回工程。查看 `routing.count` 和 `routing.failures` 的前 12 条诊断。按结果序号、网络、搜索边界、阻挡物、位置和估算间距缺口复查。超时可能没有阻挡物。先分批尝试受限网络，检查扇出、禁布区和已有走线，保留板厂间距。

在「原生 KiCad 编辑」载入「差分对测试板」，或请求 `{"action":"native_example","index":3}` 获取[四层试样](../hardware/src/hardware/native-pair.json)。两个电阻引出两条 USB 命名的测试网络。试样只用于验证布线几何和约束，未实现 USB 接口或阻抗设计。

已有工程先保存布局，在「差分对布线」填写完整网络名、线宽、边到边间距、长度差和铜层，再点「填入差分对计划」。也可将下列字段直接填入 `native` 的 `plan`。以下参数仅供测试。

```json
{
  "routePair": {"nets":["/USB_DP","/USB_DM"],"width":0.2,"gap":0.25,"layer":"F.Cu"},
  "constraints": {
    "matchGroups": [{
      "nets":["/USB_DP","/USB_DM"],
      "maxDeltaMm":0.05,
      "timing":{"psPerMm":{"F.Cu":6},"maxSkewPs":1}
    }]
  }
}
```

每次处理一对。先执行原理图及 PCB 操作，再按副本的实际焊盘位置布线。每条网络须有两个未布线焊盘，无过孔和信号铜区。按最小总距离配成两排，极性须一致，中心距至少等于线宽加间距。省略 `guide` 时，平行焊盘排支持直通和 45° 错位引出，互相垂直的焊盘排支持倒角转向。程序不会搜索避障路线，复杂布局请明确给出路径。

### 成对换层和同步调长

选择「换层与调长测试板」或请求 `{"action":"native_example","index":4}`。以下字段替换试样的 `routePair`。调长及过孔参数仅供测试。

```json
{
  "nets": ["/USB_DP", "/USB_DM"],
  "width": 0.2,
  "gap": 0.25,
  "layer": "F.Cu",
  "guide": [
    {"at":[113,115],"via":{"to":"In1.Cu","size":0.6,"drill":0.3}},
    {"at":[119,115]},
    {"at":[124,120]},
    {"at":[132,120],"via":{"to":"F.Cu","size":0.6,"drill":0.3}}
  ],
  "tune": {"extra":1.2,"bends":2}
}
```

- `guide` 按顺序给出最多 32 个主干中心线坐标，单位为板坐标 mm，不含焊盘。进出方向垂直于焊盘排，每次转向最多 45°。起始层为外层，终点焊盘须在最后一层可用。仅在直线段成对设置通孔，`to` 是后续走线层，孔贯穿全板。换层时按孔盘直径展开间距。
- 可选 `tune` 在最长主干段同步加长两根线，`extra` 是每根线的新增毫米数，符号控制首弯方向。`bends` 为 1 至 8。同步加长仍会保留转向造成的长度差，须另设 `constraints.matchGroups` 限制长度差或估算时延差。换层后要为各层提供 `psPerMm` 和每个通孔的 `viaPs` 才能检查时延。
- 保存后逐段核对网络、层、宽度、端点、孔位、孔径和孔盘。差分图按网络着色，支持叠加或单层查看，仅展示回读的两条线和通孔。`lengthsMm` 按网络顺序给出直线段总长，`deltaMm` 是两者之差的绝对值。旧字段 `lengthMm` 仅在两线等长时给出。上述长度不含孔筒。`coupledMm` 记录扣除引出及通孔展开后的主干中心线长度，`fanoutMm` 仅统计两端引出。`minGapMm` 检查两网间同层线段和贯通孔盘的最小边间距，容许 0.000002 mm 坐标舍入，不计焊盘。阻抗、回流和信号完整性须另行核实。
- 差分对和下述等长调整均要求整板 DRC 无条目、未跳过库并且已检查图板一致性。几何和 DRC 通过后，指定的网表或信号约束仍能阻止另存。请按 `status` 核对整次提案。

### 多网络蛇形等长

打开已保存工程，选择「多网络蛇形等长」，按逗号分隔填写 2 至 8 个独立网络，或用 `{"describe":"tuneGroup"}` 查询协议。仅允许同时提交 `expect` 和 `constraints`。下例使用最长网络作为目标。

```json
{
  "tuneGroup": {"nets":["/D0","/D1","/D2"],"bends":2,"reverse":["/D1"]},
  "constraints": {"matchGroups":[{"nets":["/D0","/D1","/D2"],"maxDeltaMm":0.01}]}
}
```

- 只加长，显式 `targetMm` 不得小于原最大长度。每网限两个焊盘和一条连续路径，最多 512 个直线段，仅支持通孔，不支持圆弧、分支或同网铜区。选用最长的未锁定、未分组水平或垂直线段，也可用 `segments` 将网络名映射到指定线段 UUID。沿用局部改线的同层铺铜限制。
- `bends` 为 1 至 8。`reverse` 指定相对原线段起止方向翻转首弯的网络。不会自动尝试另一个方向或更改间距规则。预览逐网列出调长前后的线长，回读与目标相差超过 0.00005 mm 时拒绝。组内任一修改失败均不另存。独立调长不保持差分耦合，成对走线请使用 `routePair.tune`。

## 等长、时延与回流复核

已有板可以只传 `constraints` 做只读检查。附加到修改计划时，信号规则不满足、缺少必要输入或 DRC 有错误都会阻止审批。先确认铺铜已重新填充。以下示例假设两层参考面均为 GND，实际应按叠层填写。

```json
{
  "constraints": {
    "matchGroups": [{
      "nets":["/D0","/D1","/D2"],
      "maxDeltaMm":0.5,
      "timing":{"psPerMm":{"F.Cu":6,"B.Cu":6.2},"viaPs":9,"maxSkewPs":10}
    }],
    "returnPaths": [{
      "net":"/D0","reference":"GND",
      "planes":{"F.Cu":"In1.Cu","B.Cu":"In2.Cu"},"stitchMm":2
    }]
  }
}
```

- `matchGroups` 比较组内最大值和最小值。可单独指定长度差或估算时延差。长度为网络直线段总和。时延为逐层线长乘以该层每毫米皮秒数，再加过孔数乘以单孔皮秒数。只对双焊盘网络估算，含圆弧、缺失层系数或有过孔但缺少 `viaPs` 时无法判定。支线、焊盘、耦合及过孔残桩需要额外核对。
- `returnPaths` 对照保存的指定网络填充多边形，沿线段中心线检查覆盖。缺少映射或填充时标记无法核实。可选的 `stitchMm` 按中心距搜索同参考网络的贯穿过孔。几何检查无法确认铺铜岛电气连通、参考面适用性及实际回流电流。焊盘、过孔避让区也可能形成缺口。
- `pcb.signals` 返回各网络的长度和估算时延、出现缺口的线段数、缺失层、首个缺口及首个缺少邻近回流通孔的位置。检查最多 32 组规则、64 个等长组成员。超出几何计算预算时请分批检查。

## 旧项目迁移

- 新建和修改电路统一使用原生编辑。已保存的 KiCad 工程直接打开，无需转换旧稿。原样复制不运行编辑器。改值和局部改线由原生引擎在副本中执行，批准时保存已检查的文件，不重新运行计划。原始工程仍可用原版本工具打开。
- 旧 `.airoom.json` 通过 `blueprint` 只读访问。聊天旧稿或存档可点「请员工迁移」插入草稿。没有源文件时需重新核对器件库、极性、引脚编号和坐标原点。自定义库写入、旧稿分组锁、简易等长对和一键外壳不能自动转换。外壳请在新 PCB 保存后独立设计。历史 `hardware-revision` 提案继续从「修改与版本」预览。
- 保留内置技能 ID `hardware-design`，新交稿只用 `hardware-edit`。旧版 example、draft、preflight、trial 和 save_route 接口已移除。运行时不可用会提示缺失，不启用备用生成器。
- 旧工程先按 UUID 预演同步。如果同一个位号被当成新增封装，检查是否缺少对应标识。仅当图纸和板上位号唯一且一一匹配时，再按位号预演。核实变更后将 dry_run 改为 false 再预览。同步输出存在重复已编号封装时丢弃副本。新运行时可能发现旧版未报告的字段不一致，需复核后再局部改线。
- 简图、三维包络、结构和贴装核对兼容旧 at 与原生 transform 的平移、旋转。非单位缩放不支持。局部改线对锁定、编组和同层铜区保持限制。

## 安装孔与选装件

在原生编辑器中载入「安装孔与选装件示例」，或通过 `hardware_query` 请求 `{"action":"native_example","index":2}`。预览中应有五项装配标记变化。H1 至 H4 只存在于 PCB，R1 为不装配件。批准另存草稿后预览生产包，BOM 和贴装表均只含 R2。取消导出时保留已另存的设计。

以下片段演示为已有工程增加一个无电气连接的安装孔。坐标为示例，使用前按实际板框和孔距调整。

```json
{
  "board": [
    {"place_footprint":{"lib":"MountingHole:MountingHole_3.2mm_M3","ref":"H1","at":[107,108]}},
    {"set":"H1","board_only":true,"in_bom":false,"in_pos":false},
    {"find":{"kind":"footprint","board_only":true}}
  ]
}
```

- `board_only` 对应 KiCad 封装的“仅 PCB”，仅适用于 PCB 的 `set` 和 `find`。它与原理图符号的 `on_board` 分开，不会自动排除 BOM 或贴装表。取消“仅 PCB”用 `board_only:false`，再核对原理图对应关系。
- 需要原理图符号的安装孔保留正常同步。按设计分别设置 BOM 和贴装排除项。带电气焊盘的接地安装孔需要保留在网表内。
- 选装件用 `dnp:true`，在原理图与 PCB 保持相同设置。编辑预览的 `pcb.assemblyChanged` 为变化位号数，`pcb.assemblyChanges` 列出前 40 项的位号、原标记和新标记。空标记显示为短横线。

## 生产包

选择包含完整原理图和 PCB 的工程，点击「检查并预览生产包」。用户操作 `export` 要求当前 path 和 revision。服务独立重跑 ERC、DRC 和一致性检查，警告、排除、缺库、未连接或未完成检查均阻止导出。随后核对 X2 铜层、钻孔连通性、网表和装配数据。每张表独立核对，分组、重复、漏件和未声明的多余位号会阻止导出。预览与 review.json 均提供 `assembly` 摘要。

| 摘要字段 | 判定依据 |
| --- | --- |
| `bomCount`、`placementCount` | 两张 CSV 各自核对后的位号数 |
| `boardOnly` | 仅 PCB、明确排除两表、无焊盘或只有无编号无网络的非金属化孔。不能与网表位号重名 |
| `dnp` | 原理图网表和 PCB 均标记为不装配，两表同时排除 |
| `excludedFromBom` | 其余器件中，原理图网表与 PCB 同时标记不计入 BOM 的位号 |
| `excludedFromPlacement` | 其余器件中，PCB 标记不计入贴装表的位号 |

自动导出需要有可核对的贴装件。使用 KiCad 绝对毫米坐标，Y 轴取反，坐标容差为 0.01 mm，旋转角按 360° 周期比较，容差为 0.01°。单独检查已有 placement.csv 时兼容缺少 Rot 列的旧表，`placementRotation:false` 表示未检查角度。生产包必须有 Rot 列。

批准后另存到 `hw-fab-*`，含铜层、双面阻焊、锡膏、丝印、板框、金属化和非金属化钻孔、BOM、坐标、板体 STEP、检查报告及带 SHA-256 的 review.json。来源路径和版本指向原工程。工艺和物料检查单独列出，未配置或有发现时仍须人工复核。生产包保持 draft，未核对完整 PCBA、贴片机角度约定、元器件极性或实物装配。

## 实现和部署

[Backplane 69730fe](https://github.com/BackplaneWorks/Backplane/tree/69730fe2aa95316229e8f16f71877e3b2f295194) 的 Rust 源码按 MIT 许可移植，保留 [许可全文](../crates/airoom-kedit/src/Backplane-LICENSE)。移植范围包括 native/host/src/kicad 下的 knew、kedit、kroute、sch_sym、sch_plan、sch_audit 及相关子模块，整板布局使用 bp-placement，以及 bp-kicad-core 中的 nng、proto、fl、sexpr。独立进程 airoom-kedit 实现 Call，接收已暂存的工程，按运行时描述符编码请求并串行调用无界面 KiCad。适配点包括新工程初始化、套接字生命周期、图页选择、电源符号检索、同步网表路径、库操作限制和进程退出清理。图纸预览和检查由 airoom 负责。

Linux x86_64 使用 scripts/install-hardware-linux.sh 安装硬件运行时，辅助程序由硬件扩展提供。编辑需要 Backplane KiCad 10.99.0-bp.17.3、API 2。原有标准 KiCad 9 CLI 继续承担旧格式工程读取。原生保存可能升级文件格式，建议保留原始版本，在配套 KiCad 中打开新稿。仅安装主程序不会安装编辑进程。

## 工具协议

普通聊天的内置工具与硬件 MCP 共用 hardware_query。员工须具备项目文件读取权限。通过 native_example 获取[示例计划](../hardware/src/hardware/native-example.json)，通过 native 的 plan 传 {"describe":true} 获取实际开放目录，或传 {"describe":"add"} 查询参数。上游说明中的 raw、原始 IPC、任意网表文件路径、写库和实时共编未开放。每次调用从同一输入版本重新执行，先 schematic 后 board。操作中的坐标单位为 mm，默认板框左上角为 [100,100]。

新建请求举例

```json
{
  "action": "native",
  "plan": {
    "create": {"name": "Board", "size": [60, 40], "layers": 4},
    "schematic": [
      {"add": [{"symbol": {"lib": "Device:R", "ref": "R1", "at": [101.6, 76.2], "value": "1k", "footprint": "Resistor_SMD:R_0805_2012Metric"}}]}
    ],
    "board": [
      {"import_netlist": {"match_mode": "uuid"}},
      {"move": "R1", "to": [125, 115], "rot": 90}
    ]
  }
}
```

这个示例只演示放置和同步，未接线。修改已有工程时去掉 create，在请求顶层填写 discover 返回的工作树相对 path 和 inspect 返回的完整 revision。员工把整个请求放入 hardware-edit 代码块，用户从聊天打开。直接在面板输入时只填写 plan 对象。对已有工程可先将 import_netlist 的 dry_run 设为 true，检查报告后再交完整计划。不要将位号匹配、删除额外封装或拆线当作默认行为。

| 操作 | 用途 |
| --- | --- |
| find、lib_items、lib_item | 文档选择器和已加载库查询 |
| add、delete、set、move、flip | 图元、符号、子图、连线、标签、封装、过孔和区域编辑 |
| import_netlist、place、place_board、place_footprint | 从同名原理图同步、布局和放置 |
| route、optimize、corridor、check、refill | 局部布线、优化、通道、约束及铺铜 |
| netclass、rule、stackup、page_settings、title_block | 规则、叠层、图纸和标题栏 |

## 保存和恢复

硬件服务校验源版本和图页，在临时目录复制设计文件及已识别的本地库。每份计划最多 96 KiB，每种文档最多 256 个操作。单份待审文件合计上限 64 MiB。进程运行超时 150 秒。现有工程沿用单文件 8 MiB、工程 32 MiB 的限制。仅支持能由当前工程读取器收集的依赖，遇到无法暂存的库表会拒绝。外部模型、独立资料和生产目录不会随版本复制。需重新检查三维模型和生成生产文件。现有工作树和系统工具权限仍须单独管理。

任一批次报错、超时或保存未确认就丢弃临时副本。同步报告、局部布线结果和 ERC、DRC 项目可能包含问题，需人工审查。面板展示最多 24 张图，图像累计超过 12 MiB 后停止追加，单类检查显示前 50 行，差异每方向最多 100 行。员工工具有独立返回大小上限。只有用户端的预览会登记提案。复用原有 30 分钟、最多 8 项的待审队列，按工作树和房间绑定，进程重启后需重新预览。批准时再次检查源摘要，以不覆盖方式保存到 hw-v-*，同时写入 airoom-version.json 和 airoom-native.json。后者保存计划及检查摘要。源文件、原设计稿和旧版贴装数据保持原样。返回旧版本时直接切换工程。

## 复验

```sh
cargo build --locked -p airoom-kedit -p airoom-gerber
cargo test --locked -p airoom-kedit
cargo test --locked -p airoom-plugin-hardware --lib native_ -- --include-ignored --skip native_legacy --test-threads=1
```

- native_hierarchy_route_and_approval 验证四层板、子图、标注、连线与布线、预演、跨房间拒绝、重复批准和过期拒绝。
- native_mcu_and_failed_batch 验证 STM32G431RBTx 标准库放置、64 个焊盘、断线错误可见、原理图和 PCB 删除，以及后续操作失败时原件不变。
- native_block_design_and_constraints 验证六层示例、网络错接、超长阻断、规则和铺铜回读及生产导出。native_guided_layout_and_stackup 验证布局预演、固定器件保护、封装不兼容、八层叠层、翻面与安装孔。
- 前端 hardware.test.mjs 覆盖聊天交稿、目录越界和缺少版本。真实模型自主设计、复杂控制板的整板自动布局、实时共编、所有操作组合及实物验证不在上述测试覆盖范围。

完整联调的样例准备和命令见[接口和部署](hardware-audit_zh.md#接口和部署)。native_delivery 覆盖批量改值、板体结构、改线、生产包及过期审批，native_legacy 覆盖旧稿只读、本地库和原生改版，route_revision 覆盖旧工程字段差异、重复封装拦截和位号同步。
