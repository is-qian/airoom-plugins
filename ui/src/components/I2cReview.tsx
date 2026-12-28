import { fields, type I2cReport } from '../i2cReview';
import { label } from './ReviewSummary';

const box = 'w-full bg-slate-950 border border-slate-700 rounded px-1 py-1 text-slate-100 font-mono text-right';
const fmt = (v: number | null) => v == null ? '—' : String(Number(v.toFixed(3)));

export function I2cReview({zh, report, findings, locate}: {
  zh: boolean; report: I2cReport; findings: string[][]; locate?: (ref:string)=>void;
}) {
  const ref = (r:string) => <button type="button" disabled={!locate} onClick={()=>locate?.(r)}
    className="border-0 bg-transparent p-0 text-teal-200 enabled:cursor-pointer">⌖ {r}</button>;
  return <details open={!!report.inputs} className="rounded border border-slate-700 p-2 space-y-2">
    <summary className="cursor-pointer text-teal-200">{zh?'I²C 上拉与总线负载':'I²C pull-ups and bus load'} · {report.lines.length} {zh?'条信号线':'lines'}</summary>
    <p className="text-slate-400">{zh?'在电源树填写上拉电源电压和偏差。每条线的总电容包含器件、布线、连接线及已列出的对地电容。':
      'Set rail voltage and tolerance in Power tree. Total pF includes pins, traces, cables and listed shunts.'}</p>
    {report.lines.map((line,i)=>{
      const b = line.budget;
      const saved = report.inputs?.[line.net];
      const issues = findings.filter(row=>row[0]==='I2C' && row[4]===line.net);
      return <fieldset className="min-w-0 bg-slate-900 border border-slate-700 rounded p-2 space-y-1 break-words" key={line.net}>
        <div className="flex flex-wrap items-center justify-between gap-1">
          <strong className="text-sky-200 break-all">{line.net}</strong>
          <span className="text-slate-300">{line.roles.join(' / ')} · {line.voltageV?.map(fmt).join('–')??'—'} V</span>
        </div>
        <div className="flex gap-x-2 flex-wrap">{line.pins.map(([r,p])=><span key={JSON.stringify([r,p])}>{ref(r)}.{p}</span>)}</div>
        {line.pulls.map((p,j)=><p key={j} className={p.known?'':'text-amber-200'}>{ref(p.ref)} · {p.value} → {p.rail||'—'}</p>)}
        {!!line.caps.length && <p>{zh?'对地电容':'Shunt'} · {line.caps.map(c=><span key={c.ref}>{ref(c.ref)} {fmt(c.pf)} pF </span>)}</p>}
        <div className="grid grid-cols-2 gap-2 py-1">
          <div><span className="text-slate-400">{zh?'等效上拉':'Equivalent pull-up'}</span>
            <p className="font-mono">{fmt(line.ohms)} Ω</p></div>
          <div><span className="text-slate-400">{zh?'上升时间 / 上限':'Rise / limit'}</span>
            <p className={'font-mono '+(b.riseNs!=null && b.limitNs!=null && b.riseNs>b.limitNs?'text-red-300':'')}>{fmt(b.riseNs)} / {fmt(b.limitNs)} ns</p></div>
        </div>
        <p>{zh?'标称阻值下限 / 上限':'Nominal min / max'} · {fmt(b.minOhms)} / {fmt(b.maxOhms)} Ω</p>
        {b.requiredMa!=null && <p>{zh?'所需 / 保证灌电流':'Required / rated sink'} · {fmt(b.requiredMa)} / {saved?.sinkMa??'—'} mA</p>}
        {b.limitPf!=null && <p>{zh?'总电容 / 模式上限':'Total / mode limit'} · {saved?.capPf??'—'} / {b.limitPf} pF
          {b.maxPf!=null && <span> · {zh?'当前上拉最多':'With these pulls ≤'} {fmt(b.maxPf)} pF</span>}</p>}
        {issues.map((row,j)=><p key={j} className={row[1]==='error'?'text-red-300':'text-amber-200'}>
          {label(row[2],zh)} {row[2]!=='i2c.inputs' && row.slice(5,-1).filter(s=>s!==report.source).join(' · ')}
        </p>)}
        <div className="grid grid-cols-2 gap-x-2 gap-y-1 pt-1">
          <label>{zh?'模式 kHz':'Mode kHz'}
            <select aria-label={line.net+' kHz'} className={box} name={'line-'+i+'-modeKhz'} defaultValue={saved?.modeKhz??''}>
              <option value="">—</option>{[100,400,1000].map(v=><option key={v}>{v}</option>)}
            </select>
          </label>
          {fields.map(([key,cn,en,min,max])=><label key={key} className="min-w-0">{zh?cn:en}
            <input type="number" name={'line-'+i+'-'+key} aria-label={line.net+' '+(zh?cn:en)}
              step="any" className={box} min={min} max={max} defaultValue={saved?.[key]}/></label>)}
        </div>
      </fieldset>;
    })}
    <p className="text-slate-400">{zh?'按所有端点共同满足的限值填写，灌电流与低电平取同一测试条件。电阻公差留空按标称值。请另查引脚复用、内部上拉及波形。':
      'Use limits shared by all pins and a matched IOL/VOL test point. Blank tolerance uses nominal resistance. Verify pin mux, internal pulls and waveforms.'}</p>
    <p className="text-slate-400">{report.source}</p>
  </details>;
}
