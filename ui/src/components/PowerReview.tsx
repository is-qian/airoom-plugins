import { MosfetReview } from './MosfetReview';
import { mosfetPlan, type MosfetReport } from '../mosfetReview';
import { I2cReview } from './I2cReview';
import { i2cPlan, type I2cReport } from '../i2cReview';
import { useState } from 'react';
import { label } from './ReviewSummary';
import { powerFindings, powerPlan, type ReviewPlan, type PowerReport, type Triple } from '../powerReview';

type Props = {
  zh: boolean;
  report?: PowerReport;
  mosfet?: MosfetReport;
  i2c?: I2cReport;
  findings: string[][];
  run: (plan?: ReviewPlan) => void;
  locate?: (ref: string) => void;
};
const input = 'w-full rounded bg-slate-950 text-slate-100 border border-slate-700 px-1 py-1 text-right font-mono min-w-0';
const grid = 'grid grid-cols-[1.35fr_1fr_1fr_1fr] gap-1 items-center';
const fmt = (v: number) => String(Number(v.toFixed(4)));

export function PowerReview({zh, report, i2c, mosfet, findings, run, locate}: Props) {
  const [error, fail] = useState('');
  const [dirty, edit] = useState(false);
  const {inputs, rails, devices, sources} = report ?? {inputs:null, rails:[], devices:[], sources:{}};
  const modes = zh ? ['待机','运行','峰值'] : ['Standby','Run','Peak'];
  const iq = new Set(rails.filter(r => r.upstream).map(r => r.drivers[0]));
  const header = (label: string) => <div className={grid+' text-slate-400 text-right'}>
    <span className="text-left">{label}</span>{modes.map(m => <span key={m}>{m}</span>)}
  </div>;
  const result = (title: string, values: Triple | null, margin = false) => values && <div className={grid+' text-right'}>
    <span className="text-left text-slate-300">{title}</span>
    {values.map((v,i) => <span key={i} className={'font-mono break-all '+(margin && v<0?'text-red-300':'text-teal-200')}>{fmt(v)}</span>)}
  </div>;
  const hasBus = !!i2c?.lines.length;
  const hasFet = !!mosfet?.devices.length;
  if (!rails.length && !hasBus && !hasFet) return null;
  return <form className="space-y-2" onChange={()=>{edit(true);fail('');}} onSubmit={event=>{
    event.preventDefault();
    try {
      const data = new FormData(event.currentTarget);
      run({power: rails.length ? powerPlan(rails,data,zh) : undefined,
        i2c: i2cPlan(i2c?.lines??[],data,zh), mosfet: mosfetPlan(mosfet?.devices??[],data,zh)});
    } catch(e) { fail((e as Error).message); }
  }}>
    {hasFet && <MosfetReview zh={zh} report={mosfet} findings={findings} locate={locate}/>}
    {hasBus && <I2cReview zh={zh} report={i2c} findings={findings} locate={locate}/>}
    {!!rails.length && <details open={!!inputs} className="rounded border border-slate-700 p-2 space-y-2">
    <summary className="cursor-pointer text-teal-200">{zh?'电源树与功耗预算':'Power tree and budget'} · {rails.length} {zh?'条电源轨':'rails'}</summary>
    {powerFindings(findings).map(({severity,rule,refs,detail},i)=><p key={i}
      className={'break-words '+(severity==='error'?'text-red-300':'text-amber-200')}>
      {label(rule,zh)} {Array.from(refs).join(', ')} {detail}
    </p>)}
    {rails.map(r => <div key={r.net} className="rounded bg-slate-900 p-2 space-y-1">
      <strong className="break-all">{r.upstream && r.upstream+' → '}{r.drivers.length>0 && r.drivers.join(' / ')+' → '}{r.net}</strong>
      <p className="text-slate-400 break-all">{Object.entries(r.loads).map(([ref,pins])=>ref+' ['+pins.join(', ')+']').join(' · ')}</p>
      {inputs && <>
        <p>{inputs[r.net]?.volts ?? '—'} V ± {inputs[r.net]?.toleranceV ?? 0} V · {zh?'有效预算':'Effective limit'} {r.effectiveLimitMa ?? '—'} mA</p>
        {r.availableV!=null && <p>{zh?'最坏压差 / 所需':'Worst headroom / required'} {fmt(r.availableV)} / {inputs[r.net]?.headroomV ?? '—'} V</p>}
        {header(zh?'已检查输入':'Reviewed inputs')}
        {result(r.complete ? (zh?'电流 mA':'Current mA') : (zh?'已知 mA':'Known mA'),r.knownMa)}
        {result(zh?'余量 mA':'Margin mA',r.marginMa,true)}
        {result(zh?'功率 mW':'Power mW',r.powerMw)}
        {result(zh?'稳压损耗 mW':'LDO loss mW',r.lossMw)}
        {!r.complete && <p className="text-amber-200">{zh?'负载缺项或供电关系不明确，仅列已知小计。':'Incomplete loads or ambiguous sources. Known subtotal only.'}</p>}
      </>}
    </div>)}
    <details>
      <summary className="text-teal-200 cursor-pointer">{zh?'器件工作条件与手册依据':'Operating conditions and datasheets'} · {devices.filter(d=>d.matched).length}/{devices.length}</summary>
      {devices.map(d=>{
        const s=d.matched ? sources[d.mpn] : null;
        return <div key={d.ref} className="py-2 border-b border-slate-700 break-words">
          <button type="button" className="cursor-pointer text-teal-300" onClick={()=>locate?.(d.ref)}>⌖ {d.ref}</button> {d.mpn}
          {s ? <>
            <p>{s.source} · p.{s.page} · {s.package}</p>
            {s.inputs.map(p=><p key={p.pin}>{p.pin} · {p.name} {p.minV}–{p.maxV} V
              {p.name==='VDDA' && (zh?' · 下限随模拟功能变化，详见表 17':' · Minimum depends on analog functions, see Table 17')}</p>)}
            {s.ldo && <p>p.{s.ldo.page} · {s.ldo.nominalV} V · {s.ldo.limitMa} mA @ VIN {s.ldo.testV} V</p>}
            <p className="text-slate-400 break-all">{s.sha256?'SHA-256 '+s.sha256:(zh?'未绑定 PDF 摘要':'No pinned PDF digest')}</p>
          </> : <span className="text-amber-200"> · {zh?'料号、封装或引脚未核实':'Verify MPN, package and pins'}</span>}
        </div>;
      })}
    </details>
    <p className="text-slate-400">{zh?'仅统计原理图电源脚。请将接口、无源支路及其他负载合计填入「其他」。空行表示未知，无负载请填 0。公差留空按标称值。':'Schematic power pins only. Include ports, passive branches and other loads under Other. Blank rows are unknown. Enter 0 for no load. Blank tolerance uses nominal voltage.'}</p>
      {rails.map((r,i)=>{
        const saved = inputs?.[r.net];
        const field=(name:'volts'|'toleranceV'|'limitMa'|'headroomV',title:string)=><label className="min-w-0">{title}
          <input type="number" step="any" min={name==='limitMa'||name==='volts'?'0.000001':'0'} max={name==='limitMa'?1e6:1000}
            name={i+'-'+name} aria-label={r.net+' '+title} className={input} defaultValue={saved?.[name]}/></label>;
        const current=(key:string,label:string,values?:Triple)=><div key={key} className={grid}>
          <span className="break-all">{label}</span>
          {modes.map((mode,j)=><input key={j} className={input} type="number" min="0" max={1e6} step="any"
            name={i+'-'+key+'-'+j} aria-label={[r.net,label,mode,'mA'].join(' ')} defaultValue={values?.[j]}/>)}
        </div>;
        return <fieldset key={r.net} className="p-2 space-y-1 border border-slate-700 rounded min-w-0">
          <legend className="px-1 text-sky-200 break-all">{r.net}</legend>
          <div className="grid grid-cols-2 gap-1">
            {field('volts',zh?'标称 V':'Nominal V')}{field('toleranceV',zh?'偏差 ±V':'Tolerance ±V')}
            {field('limitMa',zh?'电流预算 mA':'Limit mA')}{r.upstream && field('headroomV',zh?'所需压差 V':'Required drop V')}
          </div>
          {header(zh?'负载 mA':'Load mA')}
          {Object.keys(r.loads).map((ref,row)=>current('load'+row,ref+(iq.has(ref)?' IQ':''),saved?.loadsMa?.[ref]))}
          {current('extra',zh?'其他':'Other',saved?.extraMa)}
        </fieldset>;
      })}
      {iq.size>0 && <p className="text-slate-400">{zh?'IQ 只填稳压器自身电流。输出负载自动回算到输入端。各级功率不能相加，另查温升与降额。':'IQ is the regulator ground current only. Output loads propagate upstream. Do not add rail powers. Check thermal derating separately.'}</p>}
    </details>}
    {(hasBus || hasFet) && <p className="text-slate-400">{zh?'电源和外围电路输入一起重算或清空。':'Recalculate or clear power and peripheral inputs together.'}</p>}
    <p className="text-amber-200">{dirty ? (zh?'输入已改，上方仍是上次审查结果。':'Inputs changed. Results above are from the previous review.') :
        (zh?'输入仅保留在本次会话的当前设计版本。':'Inputs apply to this revision in this session only.')}</p>
      {error && <p role="alert" className="text-red-300">{error}</p>}
      <div className="flex gap-3">
        <button type="submit" className="cursor-pointer px-3 py-1.5 bg-teal-800 rounded">{zh?'重算并复查':'Recalculate and review'}</button>
        <button type="button" className="cursor-pointer text-slate-300" onClick={()=>run()}>{zh?'清空并复查':'Clear and review'}</button>
      </div>
  </form>;
}
