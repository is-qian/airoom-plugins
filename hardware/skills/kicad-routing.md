---
name: kicad-routing
description: 检查布线约束、回流路径、过孔与未连接网络。
---
# KiCad PCB 布线
1. 从板厂能力、叠层及接口规范整理网络类、线宽、间距、过孔、阻抗与等长目标。未知参数不得推定达标。
2. 按网络列出起终焊盘、层、参考平面、跨分割和换层回流。优先处理电源热环路与关键差分对。
3. 只在授权隔离副本用结构化工具改线。重新铺铜并核对 DRC、未连接、长度与过孔数量，报告未验证项。
- 用 native 的 find 检查器件位置，按实际板层和网络设置铜区并 refill。用 fabrication 复核当前输出，用 batch 核对已有 fab 目录，不混用批次。
- 已有板用 route 查走线。传 plan 含 uuid、width 毫米、viaPoints 中间点数组或 extra 有符号增量毫米，正负号控制绕行方向。复查 ready 和 DRC，给出选段坐标和参数供用户在局部改线页确认。
- 原生 KiCad 使用 hardware_query 的 native。plan.board 中可用 {"route":["R1"],"atomic":true} 路由相关网络，默认不拆旧线。先用 {"describe":"route"} 查询约束，复核逐网失败、铺铜、DRC、网表和未连接项，提交 hardware-edit 等待审核。
- stackup 写操作放在 board 首项。用 netclass、rule 设置规则，corridor 测通道，check 试算走线和过孔，铺铜后 refill。plan.constraints 支持按完整 PCB 网络名填 minWidth、maxLength、maxVias 和 matchLength，例如 {"matchLength":[["/DP","/DM",0.1]]}。长度为网络直线段总和，不能代替差分对耦合、分支路径或过孔时延验证。
- 局部 route 的 extra 配合 bends（1 至 8）生成交替 45° 蛇形折线。核对几何回读与 DRC，未通过不得声称布通。
- 自动布线返回 blocked 时先读 routing.failures。按 operation、net、frontier、blockers 定位阻挡或时间预算问题，保留原板厂间距。按建议分批、调整布局或测量通道，重新运行完整计划。
- 用 native_example 的 index 3 查看直通差分对，index 4 查看换层及同步调长。plan.routePair 仅用于未布线的双焊盘网络对。按叠层和板厂数据设置 width、gap、通孔及延时。guide 给主干中心点，转弯不超过 45°，只在直段用 via 换层。tune 同步加长两线，不能消除已有长度差。核对 lengthsMm、minGapMm、整板 DRC 和 status，禁止从样板推断阻抗。
- BGA 用 native_example 的 index 5 和 describe escapeBga。按位号选 1–16 个独立双焊盘网的圆形焊球，核对球距、信号层、孔盘、钻孔及板规。逐球核对 escape.targets、nets、viaCount 和整板 DRC。测试板仅验证走线，不能据此判断可上电。
- 对齐差分焊盘单层避障用 index 6。routePair.detour 中给定 step、maxOffset 和 clearance，不能混用 guide 或 tune。核对回读的线路间距、障碍间距及 status，另查板边、禁布区、弧线、铺铜和回流。无解时优先调整布局或提供路径，不放宽规则。
- 已布线工程局部优化用 index 7 和 describe optimizeLocal。移动单个未锁定表贴件或传入 2–16 项数组，按顺序选址。总计最多 32 条网络，移动件之间禁止共网。每件列全 1–8 条同层同宽的独立双焊盘网络，禁止用于差分对和调长线。保留 expect 和 constraints，复核 local 或 local.parts 的位移、逐网长度与每件缩短量。只在用户批准后另存。
- 自动换层用 index 8，在 detour.via 指定已启用的备用铜层 to、孔盘 size 和钻孔 drill，按实际板规填写。核对 changes、各层障碍间距、回流、过孔时延及整板 DRC。只支持成对通孔，不能用换层穿越贯通障碍。
- 多条独立双焊盘网络用 {"describe":"tuneGroup"} 查询。已有板上给出 2–8 个网络及 bends，默认对齐最长线。reverse 指定翻转首弯的网络。复核每网调长前后长度、冲突和约束。差分对不得用独立等长替代耦合控制。
- 通过 {"describe":"constraints"} 查询 matchGroups 和 returnPaths。只用有依据的分层 psPerMm 和 viaPs。核对最大长度差、估算时延差、参考层铺铜缺口及回流通孔位置。先重新铺铜，孔边避让区需人工复核，未检查项不得写成通过。
- 在已有板的 optimizeLocal、routePair.detour 或单条原子 route 计划中加入 search 和明确的 viaCostMm。按同一 revision 查看 trials、winner、selected，失败时按网络和障碍调整布局或搜索范围，原有 expect 和 constraints 必须保留。只提交复验过的完整计划供用户预览。
- matchGroups 的双网组可提供 coupling 的 gapMm、toleranceMm 和 maxUncoupledMm。returnPaths 可指定参考带总宽 corridorMm 和同网贯穿孔 anchorVia 坐标。参考层需先填充并保存。补孔前用 describe stitch 核实语法，两层以上同网铜区才可补孔。核实复用、新增及无位置的信号孔，复查整板规则和实际回流。
