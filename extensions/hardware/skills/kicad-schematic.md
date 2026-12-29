---
name: kicad-schematic
description: 追踪图页、器件、引脚与网络，提出原理图变更。
---
# KiCad 原理图
1. 先确定工作树、根图及所有子图实例。按图页路径、唯一标识、单元和引脚定位，重名时先消歧，缺页时明确范围。
2. 从网表核对引脚端点和标签作用域。列出修改前后阻值、封装、网络和 BOM 预期差异。单页器件位置不能证明网络连通。
3. 保留原工程。在副本核对实际网表、BOM 和 ERC，提交差异等待批准。用 library 确认符号和封装来源，evidence 核对引脚编号。
- 原生编辑使用 hardware_query 的 native。先用 plan 为 {"describe":"add"} 获取格式。plan.schematic 内按图页依次 add、find、set、move、delete，子图名称用 sheet。父子图端口和标签需匹配。按 hardware-edit 提交完整提案。
- 从零分块落图先查 {"pins":{"symbols":"Device:R","rot":90}}，再用 native_example 的 index 1 取分块示例。plan_check 与 plan_apply 内的坐标是 1.27 mm 整数格，局部坐标原点按块独立，Y 向下。普通 add 和 PCB 使用 mm。
- 先传 {"plan_check":{"blocks":[…]},"expect":{"NET":["R1.1","R2.1"]}} 做离线预检。按实际全网表填写 expect，使用核实过的 MPN。修正图纸布局、端点和网络差异后才改用 create + plan_apply + board。不能把示例料号当成真实选型。
- 已有工程传 {"audit":true} 检查已保存图纸。增量修改用 schematic 数组，保留子图与人工排版。检查 skipped、预期网表差异和实际 ERC。
