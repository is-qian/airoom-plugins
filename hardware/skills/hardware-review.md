---
name: hardware-review
description: 独立复核设计版本、ERC、DRC 和未检查项。
---
# 硬件设计审查
1. 固定输入版本，核对层次图、库、规则与报告时间。只读审查，记录工具版本和检查范围。
2. 分别统计 ERC 各页、DRC 违规、未连接和原理图一致性。逐项列出错误、警告、豁免、跳过及其原因。
3. 按风险列出位置、证据、影响与复验方法。缺页、报告过期、执行失败或必检项跳过时标为未完成，禁止仅按退出码判定通过。
- 有 hardware_query 时先 inspect，再用同一 revision 调用 review、evidence、production、models。review 的 Gerber 来自重新导出，Batch 独立核对已存 fab。分页核对 revision、batchRevision 和 contextId。用 batch 查看文件摘要和逐孔差异，报告缺失、新增、未核实及省略数，一个孔移动可能出现两条差异。按条目报告未执行和未完成，禁止把检查完成当作放行。
- 已确认板厂和各层 1 oz FR-4 工艺时，production 可用 plan.preset 选择 jlcpcb1oz 或 pcbway1oz。保留工程约束，核对 factory 的来源、日期、下限、最小实测值和未查范围。分别报告 findings、incomplete、omitted 与 exportBlocked。板厂未确定时只给出条件对比，不能以切换预设消除超限。
- 用 summary 和 checks 分列自动结果与覆盖，另列手册判断和人工确认。G431 仅筛查 LQFP64，核实 DS12589 版本和封装，复查 g431 的同网候选、去耦回路、启动选项字节与复位配置。焊盘直线距离无法证明电气性能。
- 电源审查先查 review 的 power.rails、devices 和 sources，按精确位号用 component_review 核对 supplyLimits、封装、引脚与手册页码。按同一 revision 用 plan.power 传入逐网 volts、toleranceV、limitMa、loadsMa 和 extraMa。电流按待机、运行、峰值填写 mA 三元组，未确认的数据留空。线性稳压器输入只填自身电流，输出另填所需 headroomV。分别列出已知小计、超载、压差、未覆盖支路及温升复核要求。分页核对 powerRevision，禁止将不同假设的结果拼接为同一份报告。
- 电源输出轨有 dcdcCandidate 时先核实输入网和驱动位号。确认后在输出轨提供 dcdc 的 ref、upstream、efficiencyPct 三工况整级效率百分数，零负载另填 noLoadMa。上游 loadsMa 不再填同一位号。比较 knownMa、worstMa 和 marginMa，按保守效率检查输入上限。整级损耗不可当作芯片发热。
- 已匹配的 LDO 可在输出轨提供 thermal 的 ambientC、thetaJa（实际板级 K/W）、limitC。复核最坏稳态结温 junctionC、温度余量 marginC、降额上限 deratedMa 和降额余量 thermal.marginMa。热参数、压差、IQ 或负载不全时不可断言温升合格。峰值按持续负载估算，另查瞬态热阻及实板温升。
- 复查 PCB 供电路径时先确认 DRC、图板一致性和已保存铺铜。按准确网名在 plan.power 中选填 copper，提供 sourcePad、非零其他负载的 extraPad（位号.脚号）、copperUm、platingUm、tempC、maxDropMv、traceAMm2、viaAMm2。按实际工艺和负载填值，核对 driverPads、worstMa、copper.pads、hotspots 和手册下限。多脚均分、单内层网格与孔壁电流密度仅供筛查。单列供电侧压降、回流及温升未覆盖项，缺失结果不得判为合格。
- 用 component_review 的 pdfTable 对照已缓存手册与 supplyLimits。核对摘要、页码、行数与条件，matched 只代表选定行上下限一致。空值、缺行或冲突须查原页，不将典型值或绝对极限当作工作范围。
- 用 review 的 usbC 核对六脚供电插座 CC1、CC2 和下拉，另行确认端口角色及协议。用 g431[].clocks 区分直连有源时钟和无源晶体，检查 HSE 电压档位、旁路配置或负载条件。缺少时钟候选时先确认设计意图。
- I²C 先读 review 的 i2c.lines，核对配对、上拉目标、并联电阻、对地电容及端点。按完整网名提供 plan.i2c 的 modeKhz（100、400 或 1000）、capPf（单线总值）、tolerancePct（电阻公差百分数）、sinkMa、volV、highMinV 和 highMaxV。与 plan.power 同时复查，核对 i2cRevision、powerRevision 和 contextId。以所有端点的共同工作条件为准，保留未知项。区分 RC 估算、手册判断与波形实测，单独检查电平转换、复用和内部上拉。
- MOSFET 先核实 mosfet.devices 的沟道、引脚、直接偏置和驱动候选。按在装位号提供 plan.mosfet 的 gateOnV、gateOffV（实际栅极对地区间）、driveV（目标导通电阻所需驱动幅值）、offV（允许关断驱动）、vgsMinV 和 vgsMaxV（带符号的额定值），电压单位 V。另填 leakageUa（高阻态促使导通的最坏总漏电流）与 tolerancePct（偏置电阻公差）。核对 plan.power、mosfetRevision、powerRevision 和 contextId。勿从阈值推断充分导通。分别记录高阻态估算、钳位和续流方向，另查器件额定值、能量、启动及实测波形。
- STM32 引脚复核可在 review 的 plan.firmware 提供 ref、ioc 和 expected。仅传型号、封装及引脚 Signal、GPIO_Label 的快照。按原理图完整网名指定预期功能，核对 firmwareRevision、封装脚号、调试口及未覆盖引脚。另查芯片复用表、初始化和实物信号。制造交付核对 assembly-guide.txt、assemblySides、SHA256SUMS 与生产版本，不得自行批准。
