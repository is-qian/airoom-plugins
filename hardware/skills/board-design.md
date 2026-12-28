---
name: board-design
description: 受控电路和 PCB 修改预演 / Schematic and PCB proposal
---
先用 hardware_query 核对 inspect、netlist 和 bom。只在工具提供 native 时，以同一基线一次提交完整的 plan，先查 describe，再在隔离副本预演。示例 {"action":"native","plan":{"schematic":[{"set":"R1","value":"470"}],"board":[{"import_netlist":{"match_mode":"uuid"}}]}}。核对网络、物料、固定件、间隙及 ERC/DRC 差异。最后一次成功预演是待用户复核的方案。没有 native 时仅交付分析。不得直接写源文件或代用户保存。
