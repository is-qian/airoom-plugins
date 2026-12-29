import { screeningPrompt, type BatchAudit, type G431Screen, type UsbPort, type ReviewCounts } from '../designReview';

type Props = {
  zh: boolean;
  counts: ReviewCounts;
  checks: [string, string, number?, number?, number?][];
  devices?: G431Screen[];
  ports?: UsbPort[];
  findings: string[][];
  source: string;
  severity: string;
  select: (source: string, severity: string) => void;
  insert?: (text: string) => void;
  locate?: (ref: string) => void;
};

const labels: Record<string, [string, string]> = {
  MOSFET: ['MOSFET 驱动与保护', 'MOSFET drive and protection'],
  'fet.symbol': ['无法确认沟道或 G/S/D 引脚', 'Channel or G/S/D pins unverified'],
  'fet.shared': ['核对共网引脚及用途', 'Check shared terminals and intended use'],
  'fet.open': ['网络缺少其他在装器件', 'No other fitted device on net'],
  'fet.driver': ['核实栅极驱动路径', 'Verify gate drive path'],
  'fet.bias': ['未识别直连栅源偏置电阻', 'No direct gate-source bias resistor identified'],
  'fet.pull': ['核实额外偏置支路', 'Verify additional bias path'],
  'fet.biasValue': ['核对偏置阻值或零欧短接', 'Check bias resistance or zero-ohm short'],
  'fet.clamp': ['核实栅源稳压管方向', 'Check gate-source Zener polarity'],
  'fet.flyback': ['核实感性负载的续流路径', 'Verify inductive load flyback path'],
  'fet.flybackPolarity': ['续流二极管方向相反', 'Reversed flyback diode'],
  'fet.leakage': ['补充高阻态漏电流及偏置电阻公差', 'Supply high-Z leakage and resistance tolerance'],
  'fet.highZ': ['高阻态偏置不足', 'Insufficient high-Z bias'],
  'fet.highZClamp': ['未计钳位的高阻态估算超出额定值', 'Unclamped high-Z estimate exceeds rating'],
  'fet.source': ['核实源极电压及电源树', 'Verify source voltage and supply rail'],
  'fet.inputs': ['补充栅压区间与手册限值', 'Supply gate ranges and datasheet limits'],
  'fet.rating': ['栅源电压超出额定范围', 'VGS outside ratings'],
  'fet.drive': ['导通驱动不足', 'Insufficient on drive'],
  'fet.off': ['关断驱动超限', 'Off drive exceeds limit'],
  I2C: ['I²C 上拉与负载', 'I²C pull-ups and load'],
  'i2c.inputs': ['补充模式、总电容及引脚限值', 'Supply mode, total pF and pin limits'],
  'i2c.voltage': ['补充上拉电源电压', 'Supply pull-up voltage'],
  'i2c.missing': ['未识别直连上拉', 'No direct pull-up identified'],
  'i2c.path': ['核实电阻另一端及串联支路', 'Verify resistor destination and series paths'],
  'i2c.down': ['核实对地下拉', 'Check pull-down to ground'],
  'i2c.mixed': ['上拉连接多个电源域', 'Pull-ups on multiple rails'],
  'i2c.split': ['同组信号线上拉电源不同', 'Paired lines use different pull-up rails'],
  'i2c.supply': ['上拉与端点供电不同，核对引脚耐压', 'Different endpoint supply, verify pin tolerance'],
  'i2c.value': ['核实上拉阻值或零欧连接', 'Verify resistance or zero-ohm link'],
  'i2c.shared': ['信号角色冲突或与电源、地共网', 'Conflicting signal roles or shared with supply or ground'],
  'i2c.peer': ['未匹配到同组信号线', 'No unique SDA/SCL partner'],
  'i2c.mode': ['同组信号线模式不一致', 'Different modes on paired lines'],
  'i2c.endpoints': ['核实总线端点数量', 'Check bus endpoints'],
  'i2c.cap': ['核实对地电容值', 'Verify shunt capacitance'],
  'i2c.shunt': ['总电容低于已知对地电容', 'Total below known shunts'],
  'i2c.load': ['总线电容超限', 'Excess bus capacitance'],
  'i2c.domain': ['上拉电压超出允许范围', 'Pull-up voltage outside limits'],
  'i2c.vol': ['核实低电平与供电条件', 'Verify VOL and supply'],
  'i2c.rise': ['上升时间超限', 'Rise time exceeds limit'],
  'i2c.sink': ['上拉阻值过低，灌电流不足', 'Pull-up too strong for sink rating'],
  'i2c.window': ['没有满足条件的上拉阻值', 'No feasible pull-up resistance'],
  'USB-C': ['USB-C 供电接口', 'USB-C power ports'],
  'usb.symbol': ['仅支持六脚供电插座', 'Only six-pin power receptacles supported'],
  'usb.rail': ['核对同组供电或地脚的连接', 'Check paired power or ground connections'],
  'usb.short': ['接口引脚直接短接', 'Shorted connector pins'],
  'usb.polarity': ['核实 VBUS 与地的极性', 'Check VBUS and ground polarity'],
  'usb.shared': ['CC1 与 CC2 同网', 'CC1 and CC2 share a net'],
  'usb.role': ['核实端口角色及 CC 外围', 'Verify port role and CC circuitry'],
  'usb.rd': ['核对独立下拉数量', 'Check independent pull-down count'],
  'usb.value': ['核对 CC 下拉阻值', 'Check CC pull-down resistance'],
  'hse.path': ['核实时钟连接', 'Check clock connections'],
  'hse.frequency': ['核实时钟频率及单位', 'Check frequency and units'],
  'hse.range': ['超出 HSE 频率范围', 'Outside HSE frequency range'],
  'hse.scaling': ['核实电压档位，Range 2 上限 26 MHz', 'Check voltage scaling, Range 2 limit 26 MHz'],
  'hse.enable': ['核实振荡器供电和使能', 'Check oscillator supply and enable'],
  'hse.part': ['频率与振荡器料号不符', 'Frequency differs from oscillator MPN'],
  'hse.load': ['核实晶体负载电容', 'Verify crystal load capacitors'],
  'hse.multiple': ['存在多个 HSE 候选', 'Multiple HSE candidates'],
  Power: ['电源树与预算', 'Power budget'],
  'power.unknown': ['无匹配的电气参数', 'No matched electrical data'],
  'power.pinout': ['封装或电源脚不匹配', 'Package or power pin mismatch'],
  'power.return': ['供电脚与回流网络重合', 'Supply on return net'],
  'power.open': ['供电网络缺少其他器件', 'Supply net has no other device'],
  'power.driver': ['上游供电关系未核实', 'Upstream supply path unverified'],
  'power.drivers': ['电源轨有多个输出源', 'Multiple output drivers'],
  'power.cycle': ['稳压器供电关系成环', 'Regulator supply cycle'],
  'power.enable': ['核实稳压器使能条件', 'Check regulator enable'],
  'power.inputs': ['补充标称电压、电流预算与其他负载', 'Provide voltage, current limit and other loads'],
  'power.current': ['缺少三种工况电流', 'Missing current profile'],
  'power.range': ['超出工作电压范围', 'Outside operating voltage range'],
  'power.analog': ['核对模拟功能最低电压', 'Verify minimum voltage for analog functions'],
  'power.headroom': ['补充所需压差', 'Supply required dropout voltage'],
  'power.dropout': ['最坏输入输出压差不足', 'Insufficient worst-case headroom'],
  'power.nominal': ['与固定输出标称值不同', 'Differs from fixed output nominal'],
  'power.hot': ['估算结温超过设计上限', 'Estimated junction temperature above limit'],
  'power.thermal': ['温升未核实，请核对电压、压差、IQ 和负载', 'Thermal estimate unavailable, check voltages, headroom, IQ and loads'],
  'power.conversion': ['无法回算 DC-DC，请核对电压、负载及空载电流', 'Check DC-DC voltages, loads and no-load draw'],
  'power.copper': ['PCB 供电路径待核实', 'PCB supply path unverified'],
  'power.density': ['铜截面电流密度超限', 'Copper current density exceeds limit'],
  'power.drop': ['PCB 供电压降超限', 'PCB voltage drop exceeds limit'],
  'power.padLow': ['计入压降后低于工作电压下限', 'Pad voltage below operating minimum after drop'],
  'power.over': ['已知负载超出预算', 'Known current exceeds limit'],
  CubeMX: ['固件引脚','Firmware pins'],
  'ioc.device': ['MCU 型号或封装冲突','MCU or package mismatch'],
  'ioc.identity': ['核实完整料号与封装','Confirm device and package'],
  'ioc.open': ['未确认引脚接线','Check pin connectivity'],
  'ioc.missing': ['缺少引脚配置','Missing pin assignment'],
  'ioc.role': ['请指定该网络的预期功能','Specify the expected net function'],
  'ioc.label': ['引脚标签与网络名不同','Pin label differs from net'],
  'ioc.net': ['MCU 上未找到预期网络','Expected MCU net missing'],
  'ioc.debug': ['调试口配置需复核','Check debug pin assignment'],
  'ioc.signal': ['固件功能与预期不符','Unexpected firmware function'],
  Placement: ['贴装坐标', 'Placement'],
  Gerber: ['重导铜层', 'Fresh copper'],
  G431: ['STM32G431 电路', 'STM32G431 circuit'],
  Evidence: ['器件资料', 'Part evidence'],
  Batch: ['已存批次', 'Saved batch'],
  DFM: ['工程工艺规则', 'Project DFM'],
  MPN: ['料号与库存', 'MPN and stock'],
  matched: ['匹配', 'Matched'],
  different: ['存在差异', 'Differences'],
  clear: ['未发现问题', 'Clear'],
  findings: ['有待核对项', 'Findings'],
  screened: ['已筛查', 'Screened'],
  not_applicable: ['不适用', 'Not applicable'],
  incomplete: ['覆盖不足', 'Incomplete'],
  skipped: ['未执行', 'Skipped'],
  failed: ['执行失败', 'Failed'],
  error: ['错误', 'Errors'],
  warning: ['警告', 'Warnings'],
  unverified: ['待核实', 'Unverified'],
  exclusion: ['豁免', 'Exclusions'],
  'drill missing': ['原有加工项缺失', 'Missing cut'],
  'drill extra': ['批次新增加工项', 'Unexpected cut'],
  'drill unverified': ['钻孔无法核实', 'Unverified drills'],
  'drill file functions': ['钻孔文件属性变化', 'Drill file roles changed'],
  'layer differs': ['图层内容变化', 'Layer changed'],
  'missing layer': ['缺少图层', 'Missing layer'],
  'unexpected layer': ['额外图层', 'Unexpected layer'],
  'supply.short': ['供电与回流脚同网', 'Supply and return on same net'],
  'supply.open': ['供电脚缺少外部连接', 'No external supply connection'],
  'supply.split': ['同组供电脚分属不同网络', 'Split supply group'],
  'supply.polarity': ['核实电源网络极性', 'Check rail polarity'],
  'bypass.100nF': ['核实 100 nF 去耦数量', 'Check 100 nF count'],
  'bypass.4u7': ['核实 4.7 µF 储能电容', 'Check 4.7 µF bulk capacitors'],
  'bypass.shared': ['多个引脚最近的电容相同', 'Same nearest capacitor'],
  'bypass.layout': ['无法核对焊盘距离', 'Pad distance unavailable'],
  'boot.bias': ['核对启动偏置及选项字节', 'Verify boot bias and options'],
  'reset.network': ['核对复位模式与滤波', 'Verify reset mode and filtering'],
  'Missing project factory.json': ['缺少工程工艺配置文件', 'Project factory.json missing'],
  'Missing placement.csv': ['缺少贴装坐标文件', 'Placement CSV missing'],
  'missing MPN': ['缺少料号', 'Missing MPN'],
  'missing datasheet': ['缺少手册', 'Missing datasheet'],
  'missing MPN, missing datasheet': ['缺少料号和手册', 'Missing MPN and datasheet'],
  component: ['器件', 'Component'],
};

export function label(key: string, zh: boolean) {
  return labels[key]?.[zh ? 0 : 1] ?? key;
}

export function BatchSummary({ zh, drills, gerbers, batchRevision }: BatchAudit & { zh: boolean }) {
  return <section className="rounded border border-slate-700 p-2 space-y-1">
    <div className="flex justify-between gap-2">
      <strong>{zh ? '已存批次与重导结果' : 'Saved vs fresh export'}</strong>
      <span className="font-mono text-slate-400">{batchRevision?.slice(0, 10)}</span>
    </div>
    {gerbers && <p>Gerber · {gerbers.expected} {zh ? '层' : 'layers'} · {zh ? '差异' : 'differences'} {gerbers.differences}</p>}
    {drills && drills.status !== 'incomplete' ? <>
      <p>{zh ? '加工项（已存 / 重导）' : 'Cuts (saved / fresh)'} {drills.actual} / {drills.expected} · {zh ? '重导槽孔' : 'fresh slots'} {drills.slots}</p>
      <p className={drills.status === 'matched' ? 'text-teal-300' : 'text-red-300'}>
        {drills.status === 'matched' ? (zh ? '孔位、孔径、槽端点及金属化匹配' : 'Position, diameter, slot ends and plating match')
          : (zh ? '钻孔差异' : 'Drill differences') + ' · −' + drills.missing + ' / +' + drills.extra}
        {!!drills.omitted && ' · ' + (zh ? '省略 ' : 'omitted ') + drills.omitted}
      </p>
    </> : <p className="text-amber-200">{zh ? '钻孔几何未核实' : 'Drill geometry unverified'}</p>}
    <p className="text-slate-400">{zh ? '坐标采用钻孔文件的毫米坐标系，Y 轴与 PCB 编辑器相反。' : 'Drill file mm coordinates, Y inverted from PCB editor.'}</p>
  </section>;
}

export function ReviewSummary({ zh, counts, checks, devices, ports, findings, source, severity, select, locate, insert }: Props) {
  const alerts = (ref: string, group: 'usb' | 'hse') => findings
    .filter(row => row[3] === ref && row[2]?.startsWith(group + '.'))
    .map(row => <p key={row[row.length - 1]} className={row[1] === 'error' ? 'text-red-300' : 'text-amber-200'}>
      {label(row[1], zh)} · {label(row[2], zh)} · {row[4]} {group === 'hse' && row[2] !== 'hse.multiple' && (row[2] === 'hse.load' ? row[5] : row[7])}
    </p>);
  const metrics = [
    ['error', counts.errors, 'text-red-300'],
    ['warning', counts.warnings, 'text-amber-200'],
    ['unverified', counts.unverified, 'text-sky-300'],
    ['exclusion', counts.excluded, 'text-slate-300'],
  ] as const;
  return <section className="space-y-2">
    <div className="flex justify-between items-center gap-2">
      <strong>{zh ? '设计审查' : 'Design review'}</strong>
      <button className="text-teal-300 cursor-pointer" onClick={() => select('', '')}>{zh ? '全部结果' : 'All results'}</button>
    </div>
    <div className="grid grid-cols-4 gap-1">
      {metrics.map(([key, count, color]) => <button key={key} aria-pressed={severity === key}
        className={color + ' p-1 rounded border border-slate-700 cursor-pointer aria-pressed:border-teal-300 aria-pressed:bg-slate-800'}
        onClick={() => select(source, severity === key ? '' : key)}>
        <strong className="block text-base">{count}</strong>{label(key, zh)}
      </button>)}
    </div>
    <div className="rounded bg-slate-900 divide-y divide-slate-800">
      {checks.map(([name, status, count, pads, nets]) =>
        <button key={name} aria-pressed={source === name} className="flex items-center gap-2 w-full px-2 py-1 hover:bg-slate-800 cursor-pointer aria-pressed:bg-slate-800"
          onClick={() => select(source === name ? '' : name, severity)}>
          <span className="text-left flex-1">{label(name, zh)}</span>
          {pads ? <span className="text-slate-400">{pads} pads · {nets} nets</span> : null}
          <span className={['matched','screened','clear'].includes(status) ? 'text-teal-300' : status === 'not_applicable' ? 'text-slate-400' : ['failed','different'].includes(status) ? 'text-red-300' : 'text-amber-200'}>
            {label(status, zh)}{count ? ' · ' + count : ''}
          </span>
        </button>)}
    </div>
    {ports?.map(port => <details key={port.ref} className="border border-slate-700 rounded p-2 space-y-2 break-words">
      <summary className="cursor-pointer text-teal-200">{port.ref} · USB-C · {zh ? '供电与 CC 下拉' : 'Power and CC pull-downs'}</summary>
      <button className="cursor-pointer text-teal-300" onClick={() => locate?.(port.ref)}>⌖ {port.ref}</button>
      {alerts(port.ref, 'usb')}
      <p>A9 / B9 · VBUS · {port.vbus.map(n => n || '—').join(' / ')}</p>
      <p>A12 / B12 · GND · {port.ground.map(n => n || '—').join(' / ')}</p>
      {port.cc.map((line, i) => <div className="border-t border-slate-700 pt-1" key={line.pin}>
        <p>CC{i+1} · {line.pin} · {line.net || '—'}</p>
        {line.pulls.map(p => <button key={p.ref} onClick={() => locate?.(p.ref)} className="block cursor-pointer text-teal-300">
          ⌖ {p.ref} · {p.value} · {p.ohms ?? '?'} Ω
        </button>)}
        {!line.pulls.length && <p className="text-amber-200">{zh ? '未找到直接下拉' : 'No direct pull-down'}</p>}
        {!!line.other.length && <p>{zh ? '其他连接' : 'Other connections'} · {line.other.join(', ')}</p>}
      </div>)}
      <p className="text-slate-400">ST AN5225 · {zh ? '按无源受电端的独立 5.1 kΩ 标称下拉筛查。另查端口角色、电流和协议。' : 'Screened for separate nominal 5.1 kΩ passive sink terminations. Verify role, current and protocol.'}</p>
    </details>)}
    {devices?.map(d => <details key={d.ref} className="border border-slate-700 rounded p-2 space-y-1">
      <summary className="cursor-pointer text-teal-200">{d.ref} · STM32G431 · {zh ? '供电、去耦与启动依据' : 'Supply, bypass and boot evidence'}</summary>
      <p>VDD {d.vdd} · VSS {d.vss} · VBAT {d.vbat}</p>
      <p>VDDA {d.vdda} · VSSA {d.vssa} · VREF+ {d.vref}</p>
      <p>100 nF × {d.bypass.length} · 4.7 µF × {d.bulk.length} · MCU × {d.railDevices}</p>
      {d.distances.map(hit => <div className="flex gap-2 items-center" key={hit.pin}>
        <span className="font-mono">{d.ref}.{hit.pin} →</span>
        <button className="text-teal-300 cursor-pointer" onClick={() => locate?.(hit.cap)}>⌖ {hit.cap}</button>
        <span>{hit.mm.toFixed(3)} mm · {hit.opposite ? (zh ? '异面' : 'opposite side') : (zh ? '同面' : 'same side')}</span>
      </div>)}
      {alerts(d.ref, 'hse')}
      {d.clocks?.length === 0 && <p className="text-slate-400">{zh ? '未识别直连 HSE 候选，请核对时钟来源。' : 'No direct HSE candidate identified. Verify clock source.'}</p>}
      {d.clocks?.map(clock => <div key={clock.ref} className="my-2 space-y-1 rounded bg-slate-900 p-2 break-words">
        <strong>HSE · {clock.active ? (zh ? '有源振荡器' : 'Active oscillator') : (zh ? '无源晶体' : 'Passive crystal')}</strong>
        <p><button className="cursor-pointer text-teal-300" onClick={() => locate?.(clock.ref)}>⌖ {clock.ref}</button> · {clock.value} · {clock.mpn || 'MPN ?'}</p>
        <p>PF0 · {clock.input || '—'} / PF1 · {clock.output || '—'}</p>
        {clock.active && <p>VDD · {clock.vdd || '—'} / EN · {clock.enable || '—'}</p>}
        {clock.caps.map((caps, i) => <p key={i}>PF{i} · {caps.map(c => c.ref + ' ' + c.value).join(', ') || '—'}</p>)}
        <p className="text-slate-400">{clock.active
          ? (zh ? '复核 HSE 旁路及电压档位，Range 1 / 2 上限为 48 / 26 MHz。' : 'Verify bypass and scaling. Range 1 / 2 limits are 48 / 26 MHz.')
          : (zh ? '晶体频率范围 4–48 MHz，另查负载、寄生及起振余量。' : 'Crystal range 4–48 MHz. Check load, parasitics and startup margin.')}</p>
      </div>)}
      <p>PG10 / NRST · {d.nrst} · 100 nF {d.reset.join(', ') || '—'}</p>
      <p>PB8 / BOOT0 · {d.boot} · ↓ {d.down.join(', ') || '—'} · ↑ {d.up.join(', ') || '—'}</p>
      <p className="text-slate-400">ST DS12589 Rev 6 · pp. 19, 46, 68, 98, 100–101, 116–117</p>
      <p className="text-amber-200">{zh ? '按同网器件计数。距离取最近候选焊盘中心的平面直线距离。另查供电电压、回流路径、模拟去耦与选项字节。' : 'Counts span the rail. Distances are planar to nearest candidate pad centres. Verify voltage, return paths, analog bypass and option bytes separately.'}</p>
      {insert && <button className="text-teal-300 cursor-pointer p-1.5 rounded border border-slate-700" onClick={() => insert(screeningPrompt(d, zh))}>
        {zh ? '插入电路复核请求' : 'Insert circuit review request'}
      </button>}
    </details>)}
  </section>;
}
