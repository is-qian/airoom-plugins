---
name: hardware-design
description: 在普通聊天中提交可由硬件面板预览并生成 KiCad、PCBA 和外壳的完整方案。
---
# 硬件设计交稿
先核对供电、引脚、器件数据手册、机械限制。明确假设和缺失依据。禁止覆盖原工程或代为批准。只分析时不用交稿。
- 新建和修改电路统一使用 hardware_query 的 native 操作。native_example 取完整示例，native 的 plan 传 {"describe":true} 查目录或 {"describe":"add"} 查参数。已有工程先 inspect，传真实 path、revision。新建时省略二者，plan.create 传 {"name":"Board","size":[60,40],"layers":2}，板框左上默认 [100,100] mm。
- plan.schematic 和 plan.board 各为操作数组，依次执行。每次调用都从原始基线开始。先预演 import_netlist，再带全套操作验证最终预览。核对引脚、BOM、ERC、DRC、未布通网络和同步报告。按 hardware-edit 围栏 JSON 提交完整请求，例如 {"action":"native","path":"Board.kicad_pro","revision":"替换为实际摘要","plan":{"schematic":[{"set":"R1","value":"470"}],"board":[{"import_netlist":{"match_mode":"uuid"}}]}}。等待用户审核，另存为 10.99 草稿。不得自行发布、直接写原件或将预览当成交付。
- 通过 history 查版本说明。批量改值先核对旧值、图页、位号、料号和封装，再对相应图页和 PCB 提交 set 操作。先用 library 核实器件，执行后检查网表和 BOM 差异。工具不可用时提交未验证的 hardware-edit 请求并标明原因，禁止声称已保存。
- blueprint 仅读取旧稿。已有工程以 KiCad 文件为准。只有旧稿时逐项核对器件库、引脚、坐标原点、网络及封装，无法确定的映射先向用户确认。不得将旧稿直接作为新计划执行。
- 电路批准另存后，按新 PCB 版本用 mechanical 检查结构，另交 hardware-enclosure。生产包需用户单独检查并批准。列举已交付文件时使用项目相对路径，不打包 ZIP。
- simulate 测试电路中 parts 每行按类型 R/L/C/I/V、两端数字节点、SI 数值填写，地为 0。可加 tran [步长秒,终止秒]、pulse 电压源序号，或直流 vary 元件序号、sweep 倍率数组和 target ["V(2)",2.5] 选择最近样本。序号从 1 起。用工程网表时，改传 models，逐位号提供 ["R",["1","2"],1000] 等模型或显式端口 "port"，另传 ground 网络名和 sources 如 [["V","VIN","GND",5]]。核实模型、极性和端口，不可将缺失器件设为端口规避检查。
- 工程仿真还支持 D 按阳极、阴极排序，值为 [IS,N,RS]，NMOS 按漏、栅、源排序，值为 [VTO,KP]，衬底接源，一级简化模型。同一封装可用多个模型组成数组，全部引脚均须覆盖。probe 指定最多 16 个网络。将假设参数与厂家模型分开报告。
- 原生分块示例用 native_example 的 index 1 获取。用 plan_check 预检后，create + plan_apply 将功能块绘制到新根图。已有工程用 audit、schematic 增量编辑。按需求用 expect 核对引脚全网表，constraints 约束 PCB。blocked 表示没有可批准版本，inspection 只返回查询结果。
