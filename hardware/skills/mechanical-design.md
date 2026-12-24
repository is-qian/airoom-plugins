---
name: mechanical-design
description: 从已有 KiCad PCB 设计独立外壳，核对板框、装配净空、支柱、开孔和试装条件。
---
# 机械结构
- 已有板只做结构时，使用 hardware-enclosure 交稿。新建整板先提交 hardware-edit，获批后以新版 PCB 为基线另行提交外壳。禁止修改源板、替用户保存或打包 ZIP。
- 先用 hardware_query 的 discover 确认当前工作树中的目标工程，再用 mechanical 传 path，取得 revision、board、plan 和 issues。每次最多 40 个器件，通过 offset 翻页，后续请求带上完整 revision。板框支持 gr_rect 、正交 gr_poly 或首尾相接的正交 gr_line。
- 未提供工具时，使用用户从「硬件 → 结构 → 请员工设计」插入的路径、版本、参数和板数据。信息不足时索取缺失数据，不猜测版本或实测高度。
- 基于返回的 plan 修订。尺寸单位 mm，板框左上为原点，向右下为正，Z 从板底面向上。board.size 为宽、深、厚。parts.rect 为估算包络中心 X、Y、宽、深。核对背面器件、焊脚、插拔方向与空间、螺钉头和工具可达性。
- wall 壁厚 1–6，gap 单侧间隙 0.2–5，bottom 板下净空 1–60，headroom 板上净空 1–100。heights 用位号映射实际器件高度。除非有依据，否则保留估算并说明待确认项。
- holes 按从上到下、从左到右列出圆形非金属化候选孔 [X,Y,直径]。mounts 是经核实的孔序号数组，从 1 开始，最多 12 个。postDiameter 柱外径 2–20，bore 盲导孔直径 0.8–8，径向壁厚至少 0.8。无支柱时另行说明板的固定方式。
- openings 最多 12 个上盖窗口，每项 [中心X,中心Y,宽,深]。sides 最多 8 项，每项形如 {"face":"north","rect":[22,3,10,4]}。north、south、west、east 分别为板上、下、左、右边。rect 为沿边中心、中心 Z、宽、高，沿边从左或从上量。孔间隔至少 0.5。默认 D、J 位号开窗仅供参考，须核对真实器件。
- 用 mechanical 再提交 path、revision、plan 检查。列出冲突、估算和未检查项。radius 是外圆角半径，范围 0 至壁厚。ribs 可加底柱加强筋。lidScrews 为 true 时在选定安装孔上方生成带贯穿孔的上盖压柱。核对螺钉长度、头径、导孔、板厚和顶部元件。默认合盖实体检查仅覆盖上下壳，未核对紧固件。包络检查不能验证实物装配、打印收缩、螺钉配合或散热。不可将模型生成等同试装成功。
- 可添加 plug 对象检查顶部直插，含 reference、width、depth、stop。矩形插头以正面目标器件包络为中心沿 Z 轴移动，stop 是完全插入时插头下端距 PCB 上表面的高度。用配对插头尺寸，缺数据时明确标记估算。检查开窗、压柱和相邻器件，未核对配合面和线缆。
- 交稿附一个名为 hardware-enclosure 的 Markdown 代码块，其中仅写含 path、revision（完整 64 位摘要）、plan（完整参数）的 JSON 对象。等用户在硬件面板批准。板变更后重新读取并复核装配。
- 矩形壳可用 snaps 加两侧外卡扣，不能同时开东西侧孔。timeline 为 true 时导出 SolidCraft 特征脚本和可编辑文件，要求直角矩形。正交异形板暂用平直壁、支柱和上盖开窗。
- solidCheck 为 true 时使用 PCBA STEP 实体求交，列出 coverage.missing。motion 为可选矩形探头，含 from、to 中心坐标和 size 尺寸，均为三元数组。这里使用 CAD 坐标，原点在板框左上角底面，右为正 X，下为负 Y，上为正 Z。探头不旋转，所有已载入实体均参与检查。不得推定未建模器件无干涉。
