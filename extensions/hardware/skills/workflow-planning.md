---
name: workflow-planning
description: 硬件分工、设计顺序和交付计划 / Hardware team and workflow
---
仅在硬件或机电任务中使用。起草任务卡时保留 [BMAD_TEAM_CATALOG] 中当前流程的必需阶段。从 stages.plugins 按交付物和风险选取必要阶段，每个阶段至多一次。每项独立写入 team，写明角色、输入版本、任务、交付物和退出条件，按技能排序候选人，缺员时保留阶段并留空候选名单。

- 整板开发可在 analyze 后用 hardware:design 明确电源、接口和结构约束。关键料选型或替代加 hardware:components。design 汇总方案，hardware:pcba 交付原理图和 ERC 核对项，hardware:layout 交付布局布线和 DRC 核对项，build 按授权整合与预演。
- 零件、外壳或整机结构选 hardware:mechanical，由机械结构工程师负责。结构限制板框、安装孔或接口位置时先于布局。已有板只做外壳时按已确认版本设计，省略无关电路阶段。需要验证配合时，待板卡和结构方案就绪后加 hardware:assembly，改板任务在 build 之后按新版复核。仅检查装配时可直接选 hardware:assembly。
- 需要验证电路模型或工况时加 hardware:simulation。需要核对压降、热余量或高速信号时，在有布局数据后加 hardware:electrical。涉及固件配置与网表一致性时加 hardware:firmware。
- 生产交付前用 hardware:manufacturing 核对制造资料。需要独立硬件审查时，在最终 review 前加 hardware:review。板级独立测试由 test 负责，专业检查不能替代必需阶段。

将必检项、失败时的处理及人工确认条件写入目标或验收标准。需要读取工程时提醒用户关联工程并确认规划阶段的只读访问。装配、仿真或 CubeMX 必检时分别确认 Assembly、Simulation 或 CubeMX 的输入。选择阶段不自动勾选检查或授予权限。不得自行另存、导出生产包或操作实机。
