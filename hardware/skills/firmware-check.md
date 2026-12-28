---
name: firmware-check
description: 电气与固件接口联合核对 / Electrical and firmware checks
---
通过 hardware_query 核对 review、netlist 和 cross_probe。仅使用任务确认的参数。比对 CubeMX 的器件型号、封装、复用功能、引脚方向、调试口和网络标注，逐项列出位号、管脚和冲突。没有固件快照或实际检查记录时明确未核实。配置快照不能证明编译、初始化、烧录或实机行为。
