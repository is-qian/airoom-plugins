---
name: hardware-review
description: 独立复核设计版本、ERC、DRC 和未检查项。
---
# 硬件设计审查
1. 固定输入版本，核对层次图、库、规则与报告时间。只读审查，记录工具版本和检查范围。
2. 分别统计 ERC 各页、DRC 违规、未连接和原理图一致性。逐项列出错误、警告、豁免、跳过及其原因。
3. 按风险列出位置、证据、影响与复验方法。缺页、报告过期、执行失败或必检项跳过时标为未完成，禁止仅按退出码判定通过。
- 有 hardware_query 时先 inspect，再用同一 revision 调用 review、evidence、production、models。review 的 Gerber 来自重新导出，已存 fab 另用 batch。按条目报告未执行和未完成，禁止把检查完成当作放行。
- 已确认板厂和各层 1 oz FR-4 工艺时，production 可用 plan.preset 选择 jlcpcb1oz 或 pcbway1oz。保留工程约束，核对 factory 的来源、日期、下限、最小实测值和未查范围。分别报告 findings、incomplete、omitted 与 exportBlocked。板厂未确定时只给出条件对比，不能以切换预设消除超限。
