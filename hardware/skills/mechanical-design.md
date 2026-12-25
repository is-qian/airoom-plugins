---
name: mechanical-design
description: 设计 SolidCraft 零件、静态装配与 KiCad 外壳，核对装配间隙、板框、模型覆盖和试装条件。
---
# 机械结构

## 独立零件与静态装配

- 明确外观意图、固定尺寸、可调尺寸、材料、工艺和装配顺序。把未提供的公差、打印收缩、刀具半径和紧固件空间列为待确认项。
- 用 hardware_query 的 solid_example 获取底板与阶梯销示例。用 solid 提交 plan，检查通过后给用户完整的 plan JSON，供粘贴到「SolidCraft · 零件与装配」。不代为保存，不传原生指令或文件路径作为特征。
- plan 含 clearance 和按父级在前排序的 parts。每件指定 name、相对父级原点的 at、可选 parent、绕局部 Z 的 turn 角度和 features。首个建实体的 op 为 new，其后为 join 或 cut。支持 box、cylinder、extrude、revolve、fillet、chamfer、offset_face。旋转截面坐标为半径和高度，拉伸草图在 XY 面。尺寸用 mm，角度用度。
- 散热托盘用 solid_example 的 index 7。shell 从选定的 face 向内抽壳。rib 沿 XY 直线向 +Z 加筋。grid、circular、mirror 用 seed 引用较早的圆柱切孔或凸台，从 1 起算并保留抑制项序号。重排时维护 seed 和装配基准。数量含源特征，逐组核对 patterns 的 verified、expected 和 missing 坐标。未核实圆柱面时先查几何，另查孔深和贯通要求。
- index 8 展示同轴双圆 loft 和沿 XZ 圆弧的圆截面 sweep。直径与弯曲半径可关联全局参数，弯曲半径须大于截面半径。示例为实心件，不能当作已贯通的管路。
- 参数化零件可从 solid_example 的 index 6 开始。parameters 给出命名算式字符串，零件、特征或联查外壳用 formulas 绑定已有数值，例如 {"size.0":"Length","size.2":"Wall * 2"}。联查时传 path 和 revision，可引用 PCB_X、PCB_Y、PCB_T 三个只读跨度和板厚变量，板内 Y 为负。先用 solid_resolve 核对参数和尺寸，再用 solid 复核实际几何与干涉。
- 调整特征顺序时同步维护父子件 mate.axes，从 1 编号并计入 suppressed 特征。复核报告中的 parameters.suppressed，明确省略了哪些操作。不能通过抑制设计要求中的特征规避检查。交付完整 assembly.json 计划，保留公式与源特征。剖切和两点测量仅供目视复核。
- offset_face 用面板选得的原生 face 和带符号的 distance，正值向外。保留 fillet 和 chamfer 的 edges 及已有 targets。几何更改导致选边失效时，请用户在特征树重新选边，不猜名称、不移除校验字段。修改后重查装配。
- 已知材料时填写 parts[].material，例如 Aluminum、Steel 或 PLA。报告 massProperties 的 missing、质量 massG、重心 centerMm 和绕重心惯量 inertiaGmm2，单位 g、mm 和 g·mm²。未指定材料时不假定密度。说明估算限于初始位姿的均质计划零件，联查板卡、外壳、打印填充等不计入。
- 整机估算启用 plan.systemMass。各机械件和紧固件指定材料，标准件按实例计一次。联查外壳输入 trayDensityGcm3 和 lidDensityGcm3，每根线缆输入 gramsPerMeter，仅计装机段。limitG 为可选的整机上限。未核实的数据列为缺项。
- 联查板卡用 boardDensityGcm3 乘 STEP 板体体积，再按 componentG 逐位号计入克数。明确说明器件重心按包络估算。整板实测输入改用 pcba:{massG,x,y,z}，同时移除分项板卡输入。检查版本和坐标系。换板后不能直接沿用旧数据。
- 核对 systemMass.items、missing、unknownRefs、massG、centerMm 和 marginG。incomplete 时 knownMassG 只是小计，over_limit 表示超重。两者均不能另存。保留质量与装配要求，检查顶层 status。整机估算不含未建模的辅料和端子。
- 拉伸或旋转轮廓可用 dimensions 锁定有向边分量，例如 [{"edge":1,"dx":36,"dy":0}]。从 1 编号，末边闭合到首点。更新 points 并核对差值，旋转截面半径不得为负。
- 子件可用 mate 替换 at 和 turn，例如 {"axes":[3,1],"plane":"bottom","distance":0,"angle":45}。axes 按父件和子件顺序引用圆柱或旋转特征，从 1 编号，省略表示 XY 原点对齐。bottom 或 top 对齐同侧 Z 边界，above 或 below 使子件位于父件上方或下方。distance 沿父件 +Z，angle 绕 Z。复核 relative 和全局 pose。
- 明确要求平面贴合且允许零间隙时，使用 above 或 below、零 distance 和 contact:true，核实 contactArea 和 no_contact。不可只凭包围盒对齐宣称接触。交互 STL 与爆炸图仅辅助观察，不作为配合或运动依据。
- 联查 PCBA 时先 inspect，solid 请求同时带 path 和 revision，提醒用户勾选联查同一 PCB。以板框左上角底面为原点，向右 +X，向下 −Y，向上 +Z。检查 coverage.missing、各对 gap 和 minimum、干涉体积 overlap。披露未建模部件。不得通过取消联查、调低间隙或忽略缺失模型宣称满足装配要求。
- 用 solid_example 的 index 4 或 5 获取齿轮比双摆臂或对心曲柄滑块示例。motion.joint 选 hinge，drives 中每组使用独立子树。gear 的 teeth 依次为主动与从动齿数，平行轴反向旋转。crank 从完全伸出起算，direction 垂直转轴，length 大于 radius，回缩为负。核对孔位、转轴、限位和初始相位，不能把运动参数当成已验证的啮合或销轴配合。
- 要求覆盖运动区间时使用 adaptive:true。检查 frames[].outputs、failed 和 sweep.unresolved，报告超限与未核实区间。拆卸时在 plan.removal 依次指定 part 和 direction（±X、±Y、±Z）。逐件直线移出，子件留在原位。核实 removal.steps、skipped 和逆向装入顺序 insertion。另列线缆、工具、紧固件和实体缺失等未验证项。
- 用 solid_example 的 index 9 复现固定线缆与滑块检查。plan.cables 最多 4 根，每根 points 为 2–12 个装配 XYZ 点。按实际数据填写外径 diameter、中心线半径 radius、规格下限 minRadius、两端总预留 allowance 和可选的可用长度 available。全部使用 mm。可用 formulas 关联 points.0.2 等尺寸。
- 核对 cables[].length、required、spare、issues 和 Cable#序号 的静态、运动及拆卸结果。未提供 available 时说明余量未知。每根线缆单独导出 STEP。固定走线不覆盖软线随动、端子、预留段几何。
- 说明 assembly.step 仅含机械零件。核实基准、方向、材料配合、运动轨迹和实物试装，分开报告已测量结果和工程判断。

## PCB 外壳流程
- 已有板只做结构时，使用 hardware-enclosure 交稿。新建整板先提交 hardware-edit，获批后以新版 PCB 为基线另行提交外壳。禁止修改源板、替用户保存或打包 ZIP。
- 先用 hardware_query 的 discover 确认当前工作树中的目标工程，再用 mechanical 传 path，取得 revision、board、plan 和 issues。每次最多 40 个器件，通过 offset 翻页，后续请求带上完整 revision。板框支持 gr_rect 、正交 gr_poly 或首尾相接的正交 gr_line。
- 未提供工具时，使用用户从「硬件 → 结构 → 请员工设计」插入的路径、版本、参数和板数据。信息不足时索取缺失数据，不猜测版本或实测高度。
- 基于返回的 plan 修订。尺寸单位 mm，板框左上为原点，向右下为正，Z 从板底面向上。board.size 为宽、深、厚。parts.rect 为估算包络中心 X、Y、宽、深。核对背面器件、焊脚、插拔方向与空间、螺钉头和工具可达性。
- wall 壁厚 1–6，gap 单侧间隙 0.2–5，bottom 板下净空 1–60，headroom 板上净空 1–100。heights 用位号映射实际器件高度。除非有依据，否则保留估算并说明待确认项。
- holes 按从上到下、从左到右列出圆形非金属化候选孔 [X,Y,直径]。mounts 是经核实的孔序号数组，从 1 开始，最多 12 个。postDiameter 柱外径 2–20，bore 盲导孔直径 0.8–8，径向壁厚至少 0.8。无支柱时另行说明板的固定方式。
- holeRefs 与 holes 同序。只用非空且唯一的位号设置 mountRefs，例如 ["H1","H2"]。mounts 保留未关联的孔号，两者合计最多 12 个，不能重复。换版后重新检查 links.mounts，禁止用旧孔号替代失效关联。
- ports 可按唯一位号跟随封装包络，例如 [{"reference":"J1","face":"south","clearance":0.6,"plug":{"width":9,"height":4,"projection":3}}]。核实朝向、单边余量和 heights。顶窗用 top，侧孔用矩形板四边，移除重复固定窗。可选的侧向 plug 按配对插头填宽、高和肩部至前端长度。复核 links.ports 的 rect、reach、clearancePerSide 和 spare。伸出长度未知时说明未核实。检查终点为器件包络面，不能据此认定插合成功。
- openings 最多 12 个上盖窗口，每项 [中心X,中心Y,宽,深]。sides 最多 8 项，每项形如 {"face":"north","rect":[22,3,10,4]}。north、south、west、east 分别为板上、下、左、右边。rect 为沿边中心、中心 Z、宽、高，沿边从左或从上量。孔间隔至少 0.5。默认 D、J 位号开窗仅供参考，须核对真实器件。
- 用 mechanical 再提交 path、revision、plan 检查。列出冲突、估算和未检查项。radius 是外圆角半径，范围 0 至壁厚。ribs 可加底柱加强筋。lidScrews 为 true 时在选定安装孔上方生成带贯穿孔的上盖压柱。核对螺钉长度、头径、导孔、板厚和顶部元件。默认合盖实体检查仅覆盖上下壳，未核对紧固件。包络检查不能验证实物装配、打印收缩、螺钉配合或散热。不可将模型生成等同试装成功。
- 可给选中支柱统一配置 screw。按实际数据填写 diameter、头下长度 length、headDiameter、headHeight、lengthTolerance 和 gripTolerance 两个单向偏差、最小伸入 minEngagement、孔底余量 tipClearance、刀杆直径 driverDiameter、从头顶到手柄的 reach 及 handleDiameter。lidScrews 关闭时先固定 PCB 再合盖，开启时先合盖再拧紧。
- 逐孔核对 links.screws 的长度区间 lengthRange、伸入范围 penetration、tipGap、radialGap 和手柄避障 minReach。区间为空或 issues 非空时调整并重查。solidCheck 另核对 screw#孔号 的 STEP 冲突和缺失模型。仅覆盖竖直操作，先拔外接插头。不得把几何伸入当作有效螺纹或强度证明。静态装配联查前移除 screw。
- 可添加 plug 对象检查顶部直插，含 reference、width、depth、stop。矩形插头以正面目标器件包络为中心沿 Z 轴移动，stop 是完全插入时插头下端距 PCB 上表面的高度。用配对插头尺寸，缺数据时明确标记估算。检查开窗、压柱和相邻器件，未核对配合面和线缆。
- 交稿附一个名为 hardware-enclosure 的 Markdown 代码块，其中仅写含 path、revision（完整 64 位摘要）、plan（完整参数）的 JSON 对象。等用户在硬件面板批准。板变更后重新读取并复核装配。
- 矩形壳可用 snaps 加两侧外卡扣，不能同时开东西侧孔。timeline 为 true 时导出 SolidCraft 特征脚本和可编辑文件，要求直角矩形。正交异形板暂用平直壁、支柱和上盖开窗。
- solidCheck 为 true 时使用 PCBA STEP 实体求交，列出 coverage.missing。motion 为可选矩形探头，含 from、to 中心坐标和 size 尺寸，均为三元数组。这里使用 CAD 坐标，原点在板框左上角底面，右为正 X，下为负 Y，上为正 Z。探头不旋转，所有已载入实体均参与检查。不得推定未建模器件无干涉。
