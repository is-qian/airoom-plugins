---
name: kicad-pcb-layout
description: 核对板框、封装、禁布区和器件布局。
---
# KiCad PCB 布局
1. 核对 PCB 与原理图版本、板框尺寸、安装孔、堆叠、禁布区和连接器方向，按位号检查封装及焊盘映射。
2. 先固定机械约束，再按供电回路、去耦、时钟、模拟和热源分区。给出坐标原点、单位、板面、旋转角和移动理由。
3. 保留原工程。仅在隔离副本使用结构化工具，复核边界、间距、装配高度和 DRC，等待批准后应用。
- hardware_query 的 native 支持 plan.board 操作数组。先用 {"import_netlist":{"dry_run":true,"match_mode":"uuid"}} 核对同步计划，再同步和移动。若旧工程 UUID 不一致，核对位号唯一性和封装映射后再用 reference 预演。避免默认删除额外封装，保留无关走线。检查关联器件、焊盘网络与板边距离，按 hardware-edit 交稿。
- 使用 place_board 前先批准保存未布线、未铺铜的 PCB 和锚点。用 plan {"board":[{"place_board":{"fixed":["U1"],"near":[["C1.1","U1.4",2,1]]},"dry_run":true}],"constraints":{"fixed":["U1"]}} 预演。按实际工程替换同网焊盘与目标距离。参考 describe 查询 decaps、clusters、keepouts。复核所有可移动器件、锁定、冲突及距离，关闭 dry_run 后再次审核。已布线板只做局部调整。
- 仅 PCB 的无电气连接安装孔在 place_footprint 后用 {"set":"H1","board_only":true,"in_bom":false,"in_pos":false}，再用 find 核对。接地孔保留原理图与网络。用 native_example 的 index 2 查看安装孔与不装配件示例。交稿列出装配标记变化，核对 DNP 和 BOM 排除项在原理图与 PCB 一致。
- 用 native 的 priorityPlacement:{fixed:[]} 获取同网去耦、时钟和电源候选。核对 placementGuide.links 中的器件用途、焊盘和异面标志。在未布线板检查返回的 plan 并预演，已有铜区或布线只列建议。逐项确认边界、禁布区和近邻距离。
