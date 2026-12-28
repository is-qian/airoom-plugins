---
name: design-audit
description: 设计审查、定位与复验 / Design review and retest
---
按任务的必检项核对宿主报告。需要细查时通过 hardware_query 调用 review、component_review 或 cross_probe，并核对 revision、contextId 和输入摘要。逐项列出异常网络、位号、手册条件和复现步骤。确认供电、回流、热降额及结构干涉的覆盖边界。测试与最终审查各自记录结论，缺项不能算作已修复。
