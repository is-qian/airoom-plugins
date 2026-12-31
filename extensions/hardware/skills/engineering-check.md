---
name: engineering-check
description: 机电装配、电源和仿真分析 / Mechanical fit, power and simulation
---
只用 hardware_query 核对当前阶段所需的项目。报告引用工具和工程版本，不得另存或导出。

- 结构相关任务用 mechanical、solid 核对尺寸、安装孔、器件包络及装配干涉，区分缺失模型和真实间隙。
- 电路仿真先核实网表、地、激励、负载与模型来源。通过 simulate 分析指定工况，记录单位、扫描范围或瞬态采样条件，列出限值、偏差及待实测项。模型或节点缺失时不判通过。
- 电源和信号分析用 electrical 核对压降、热余量、参考平面和差分长度。注明叠层假设、分支和过孔的覆盖范围。引用 review 的电源或外设结果时核对任务已确认的输入。
