# 硬件设计与验证

[器件资料、原厂手册与引脚核对](component-library_zh.md)

[本轮实施计划、进度和验收](hardware-engineering_zh.md) · [基础使用及工程格式](kicad-integration_zh.md) · [员工交稿约定](../hardware/skills/hardware-design.md) · [结构参数](../hardware/skills/mechanical-design.md)

普通聊天和右侧硬件面板共用 [Rust 硬件服务](../hardware/src/hardware/mod.rs)。工程定位依赖当前工作树与相对路径。版本为输入文件摘要。检查结果的 contextId 关联路径、房间、版本和工具版本，调用方仍需核对项目、工作树和操作类型。保留原生 KiCad 文件交付、人工审核和新目录保存。没有新增 ZIP 扫描、面板员工管理和 BMAD 阶段。

## 快速验收

1. 空项目中打开「硬件」，搜索 R_0805。选择「原生 KiCad 编辑 → 新建四层示例」，运行预览。拒绝后目录不变。再次预览并批准后检查图纸，再独立预览及另存生产包。
2. 选择已有工程。打开「综合检查」核对每项状态。勾选自动复查后，在测试副本更改同级符号库。页面可见时约每五秒检查版本。仅在当前页对变化的完整工程复查。前后两份报告都完整执行 ERC、DRC，才比较问题标识。标识消失也可能源于器件 UUID 变化。
3. 从「器件核对」点位号，切换原理图和 PCB 简图。图纸视图可圈选区域插入聊天。百分比相对于当前图像，不能直接用作布线坐标。
4. 「修改与版本」按位号加入两项改值，填写可选说明并原生预览，审核后批准另存。回读新目录的网表和 BOM。对旧版本可再次另存。版本说明随工程保存，工作树内有权限的员工可用 history 读取，勿填隐私或凭据。记录可由工程文件作者修改，仅作参考。
5. 「结构」中修改外圆角、加强筋、共用螺钉和顶部直插参数。在测试副本设置大于窗口的插头，更新预览时应报冲突并禁止保存。尺寸合适且无其他冲突后方可另存，查看 interference.json 和两个 SolidCraft 报告。

## 对照调研的 26 项

| 项目 | 已接入的操作 | 限制和后续工作 |
|---|---|---|
| 1 器件库 | library 检索同级工程库与标准库，展示引脚、电气类型、焊盘、模型及边界图形数 | 空项目省略 path 和 revision，标准库至少两个字符，最多 60 条匹配。继承符号需另查基类 |
| 2 原理图预检 | native 在副本执行后回读网表、BOM 和 ERC | 未做完整图纸排版、文字和导线相交检查 |
| 3 手册核对 | evidence 按位号提取 MPN、手册字段、引脚、焊盘及缺失项 | 需人工或员工核实手册页码、复用单元与共享子图 |
| 4 布局规划 | 通过原生 move、place 和图纸预览核对实际放置 | 已移除简易稿分组和界面锁定，未做跨员工规划审批 |
| 5 布线 | 原生 board 操作使用 Backplane kroute，route 提供线段查询和局部调整 | 不沿用旧稿的差分对快捷参数，未实现通用差分路由 |
| 6 工程约束 | production 核对最小线宽、钻孔和指定网络直线段总长 | electrical 估算微带阻抗、参考铜区覆盖、串联压降和结温。弧线和过孔未计入长度，无场求解 |
| 7 仿真 | simulate 用定制 KiCad 和 ngspice 执行独立或网表电路的直流选优、瞬态分析 | 仅内置受限模型。需要逐项核对参数 |
| 8 生产反查 | fabrication 重导铜层和钻孔，batch 读取 PCB 同级 fab 目录，与重新导出的原理图网表比对 | 需要 X2 焊盘属性和完整铜层，检查开路、短路、遗漏及未确定项。未执行 Lean 证明 |
| 9 贴装与批次 | 已存批次还比对同名 Gerber 归一化内容和钻孔数。分别核对 BOM 和贴装排除项，检查 placement.csv 位号、面、坐标及可用的 Rot 列 | 未做图层可视叠加或核实贴片机角度约定、极性、每个钻孔几何 |
| 10 BOM 修改 | 单批最多 32 个位号，更改原理图及 PCB 的 Value | 不自动更改 MPN、封装或 DNP |
| 11 库存 | 按本地历史快照和单板数量检查库存、生命周期 | 无实时询价、替代料或下单 |
| 12 工艺 | 工程可指定来源、日期、最小线宽和孔径，可叠加[板厂预设](#板厂预设) | 不改写用户的 KiCad 规则文件 |
| 13 问题定位 | 报告包含标识、可用坐标及可识别的位号入口 | 无位号的几何问题仍须人工定位 |
| 14 联动 | 简图按唯一位号切换原理图与 PCB | 不支持任意层次实例的 UUID 联动 |
| 15 批注 | SVG 选区、图页、版本发送至聊天草稿 | 暂无持久批注图层 |
| 16 跟随 | 员工完成后重新发现交付物，图纸可选每五秒跟随磁盘更新 | 未接入逐笔实时跟随 |
| 17 自动检查 | 检查过期、按需复查、当前面板内的问题变化 | 不在关闭面板后后台轮询 |
| 18 恢复 | 原样另存快照，父版本和摘要可追溯 | 原目录被覆盖前须另存。无法凭摘要找回已删除的文件 |
| 19 受限编辑 | 原生执行、回读校验及版本审批 | 不支持原位写回和实时共编 |
| 20 远程 | 工具在实际服务端工作树执行 | 未增加 SSH 双向 CAD 镜像 |
| 21 运行时 | discover 返回 KiCad 版本及可选引擎。面板与专用工具共用相同调用逻辑 | 外部自由 Shell、烧录器没有统一版本管理 |
| 22 员工工具 | 内置模型、Codex App Server 动态工具、Claude 流式 CLI 的 stdio MCP | 仅普通对话。外部 CLI 要求文件权限和相关技能。Claude 已有 MCP 参数时保留原配置。未验证付费模型实聊及其他 CLI |
| 23 技能 | 更新交稿、布线、审查、选型与机械技能。工具结果按需分页 | 尚无跨版本技能迁移或按需装载整个工具目录 |
| 24 资源 | 每个服务进程最多并发两项硬件请求，重型计算设超时 | 无跨进程统一排队、独占烧录器和测试板调度 |
| 25 项目记忆 | history 可查版本说明、父版本与改值记录 | 仅覆盖已保存的工程版本，无跨会话通用记忆树 |
| 26 预算 | 对输入、输出、布线搜索及子进程有资源上限 | 无任务费用预算或中断后的自动续作 |

## 核查边界

- 综合检查汇总 ERC、DRC、原理图一致性和新导出的制造连接。保存前单独核对买料、装配和实际交付批次。skipped、incomplete、failed 分别代表未执行、覆盖不足、失败。matched 仅表示本次检查的电气连接相符。
- 新设计会在检查允许时生成制造数据。已安装 [Gerber 校验器](../crates/airoom-gerber/README.md) 时反查不匹配或无法完成将移除该批制造输出。未安装时保持原有导出并标注 skipped。校验器复用 Backplane 69730fe 的三个 MIT 模块。分发时保留其许可证。
- GLB 支持已引用的标准库 STEP 模型和板体，未引用模型的器件会缺失。PCBA 3D 是包络视图。另支持单轮廓正交异形板。矩形壳支持卡扣与可选 SolidCraft 特征树。solidCheck 可检查 PCBA 与壳体，务必核对模型覆盖。
- plug 对象含 reference、width、depth、stop。以正面目标器件包络中心为轴，矩形插头沿 Z 轴运动，stop 是插到底时插头底面与板顶距离。开窗每侧预留 0.2 mm，其他器件使用估算包络。保存时用直线扫掠棱柱和两个壳体求交。另有 motion 任意方向直线扫掠。未检查旋转、目标配合、线缆、螺钉强度或实际试装。
- 硬件查询不能批准、另存版本或保存结构。外部 CLI 的其他权限仍各自生效。工程副本与超时控制不提供操作系统沙箱。只对可信工程启用外部工具。

## 接口和部署

员工通过 hardware_query 传 action。首次 discover，之后使用 inspect 返回的工程相对路径和完整 revision。读取结果可按 query 和 offset 分页，行式结果每次最多 40 项，工具序列化结果上限 32 KiB。统一使用 hardware-edit 交稿，仍可读取历史 hardware-revision 单项及批量提案。历史版本的说明、文件内容均作为数据处理。

以下两份 JSON 分别用于空项目查库和仿真。第二份中的路径按已打开的原理图调整，测试电路单独给出。V、I、R、C 采用国际单位，节点 0 为地，扫描系数作用于第一个元件。最多 64 个元件和 16 个工作点。

```json
{"action":"library","query":"Resistor_SMD:R_0805"}
```

```json
{"action":"simulate","path":"Board/Board.kicad_sch","plan":{"parts":[["V",1,0,5],["R",1,2,1000],["R",2,0,1000]],"sweep":[0.9,1,1.1]}}
```

可选工艺文件与 PCB 同级同名，例如 Board.factory.json。以下为测试值，按实际供应商及日期替换。线宽、孔径和长度使用 mm。库存按原理图 MPN 对应，缺失时标记待核查。工艺约束不会自动写入板厂订单或布线器。

```json
{
  "source":"example",
  "date":"2026-01-02",
  "minTrace":0.2,
  "minDrill":0.2,
  "maxLength":{"SIG":4},
  "stock":{"P1":{"available":0,"lifecycle":"obsolete"}}
}
```

### 板厂预设

选择 PCB 后，在「板厂预设」选择供应商，面板会打开「工艺与物料」。默认仅保留原工程规则。切换工程或重开面板后重新选择。选择只用于本次查看和预览导出，保留原有 `*.factory.json`、KiCad 规则和库存快照。插件不会发起订单。

`hardware_query` 的 `production` 支持传入 `plan`。先用 `inspect` 获取版本，再以相同路径和版本发起查询。用户预览生产包的 `export` 接受相同的 `plan`，员工不可调用导出。

```json
{"action":"production","path":"design/Board.kicad_pro","revision":"<revision>","plan":{"preset":"jlcpcb1oz"}}
```

2026-12-24 核对的规则取自 [JLCPCB 工艺表](https://jlcpcb.com/capabilities/pcb-capabilities)、[PCBWay 标准工艺表](https://www.pcbway.com/capabilities.html)及其[槽孔说明](https://www.pcbway.com/pcb_prototype/Plated_through_slots.html)。下表给出插件使用的筛选下限，单位为 mm。实际参数以板厂确认的叠层、工艺和订单为准。

| 预设 | 线宽及同层异网直线间距 | 钻孔 | 过孔单边孔环 | 金属化焊盘单边孔环 | 金属化槽宽 | 非金属化槽宽 |
|---|---|---|---|---|---|---|
| `jlcpcb1oz` 双层 | 0.10 | 0.15 | 0.05 | 0.18 | 0.50 | 1.00 |
| `jlcpcb1oz` 多层 | 0.09 | 0.15 | 0.05 | 0.15 | 0.35 | 1.00 |
| `pcbway1oz` | 0.10 | 0.15 | 0.15 | 0.15 | 0.50 | 0.80 |

只覆盖偶数层 FR-4、各铜层标称 0.035 mm、常规通孔工艺。JLCPCB 预设另查过孔外径 0.25 mm 与非金属化圆孔 0.50 mm。金属化槽以及 PCBWay 非金属化槽按长宽比至少 2 检查。孔环限中心钻孔和常见规则焊盘形状。检查线宽包含弧线，间距只比较同层不同网络的直线段铜边。焊盘及铺铜间距、同网间距、孔距、板边、阻焊桥、拼板和特殊工艺需另行复核。

- 查看 `factory.limits`、`observed`、`source`、`asOf`、`findings` 和 `incomplete`。超限及未完成明细写入 `rows`，最多保留 1000 条，超出记入 `factory.omitted`。缺少叠层、特殊孔型、走线圆弧间距或超过 400 万次间距候选比较均不能判为通过。
- 指定预设时，工程 DFM 或板厂检查有问题会设置 `factory.exportBlocked` 并阻止该预设下的生产包提案。库存、贴装、ERC、DRC 和铜层反查仍按原流程处理。未指定预设时沿用原流程。批准另存前再次核对预设名称，另存后在 `review.json` 和 `production.json` 中可查看同一份规则摘要。
- 复验时可用 `native_example` 的第 5 号 BGA 样板。4 个过孔外径 0.55 mm、钻孔 0.30 mm，单边孔环 0.125 mm。PCBWay 预设应报告 4 项超限并阻止导出，JLCPCB 预设应允许继续其他检查。

### 安装与验证

Linux x86_64 可运行 [可选安装脚本](../scripts/install-hardware-linux.sh)。需提前准备标准 KiCad CLI、Rust、curl、tar 和 uv。脚本将固定摘要的 Backplane KiCad 10.99.0-bp.17.3、SolidCraft 0.67.0 及独立 Python 环境安装到用户应用数据目录。编辑、铜层反查和硬件 MCP 三个辅助程序随硬件插件安装到同一目录。当前验证的常规导出版本是 KiCad 9.0.8。其他平台需另行适配可选引擎。普通项目不依赖这些引擎。

在插件仓库执行构建和验证。在隔离目录 sample 中放入 ecc83-pp 示例和 complex_hierarchy 多页示例的完整子图，在 review/RGB4 中放入待验证 Rev B 的副本，在 review/hw-Planes 中放入含本地库及旧稿的 Planes 四层样例。专项测试依赖这些固定数据与运行时。下方测试跳过 Lean 见证文件生成。

```sh
(cd ui && npm run build)
npm --prefix ui test
cargo build --locked -p airoom-gerber -p airoom-kedit
cargo test --locked -p airoom-plugin-hardware -p airoom-gerber -- --skip lean_witnesses --test-threads=1
AIROOM_KICAD_FIXTURE="$PWD/sample" AIROOM_REVIEW_FIXTURE="$PWD/review" cargo test -p airoom-plugin-hardware --lib hardware:: -- --ignored --test-threads=1
cargo build --locked --release --workspace
```

专项之外再用一次性测试板验证已存批次。先确认 batch 返回 matched，只删除测试副本正面铜层中的 D01 绘制行，再次运行至少应报告开路或覆盖不足。缺少 X2、层数不符、解析失败均不得标为匹配。故障恢复可切回旧二进制和原工程目录，保留新生成的独立版本。回退前保留版本说明与结构参数，旧版本可能不支持新增字段。
