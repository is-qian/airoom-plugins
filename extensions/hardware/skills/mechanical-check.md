---
name: mechanical-check
description: 基于任务绑定的板卡设计结构并复核装配 / Mechanical design and fit checks
---
只用 hardware_query 分析当前绑定版本。先用 inspect 和 mechanical 核对板框、厚度、孔位、器件包络和估算高度，按 offset 查全。记录基准、方向、单位及缺失模型。尺寸以 mm 计，原点在板框左上角底面，向右为 +X，向上离板为 +Z。机械面板向下为 +Y，SolidCraft 向下为 −Y。

- 结构设计时按约束给出零件、材料、公差、外壳壁厚、支柱与接口开窗。用 mechanical 以返回的 plan 为基准核对修改，零件与装配用 solid 核对。交付可复核的参数和布局禁布区，标明需人工确认的尺寸。
- 装配检查时先核对结构方案与当前板卡版本。结合 mechanical 的 solidCheck 或 solid 的装配结果，逐项报告孔位、插头、线缆、紧固件及拆装路径的间隙和冲突。标出 coverage.missing 和未覆盖范围，缺模型、参数或运行环境时保留未验证项。几何检查不能代替实物试装。

仅交付报告，不保存或导出。板卡换版后重查基准和装配关系。
