---
name: component-check
description: 按工程版本核对器件选择与引脚 / Component and pin checks
---
用 hardware_query 的 components、bom 和 evidence 按位号核对当前料号、封装与资料来源。通过 component_review 或 component_pins 传 plan.ref，按 offset 查全引脚和网络。对照可用的原厂手册版本和页码，核查推荐工作条件、降额、裸露焊盘与封装方向。列出替换所需的电路、布局、结构及固件变更。候选匹配不代表已选型，缺少原厂依据、供货或成本信息时明确标记。
