import { gateDefaults, gateFields, type MosfetReport } from '../mosfetReview';
import { label } from './ReviewSummary';

const number = (n: number) => String(Number(n.toFixed(4)));
const interval = (values: number[] | null) => values ? values.map(number).join(' … ')+' V' : '—';

export function MosfetReview({zh, report, findings, locate}: {
  zh: boolean; report: MosfetReport; findings: string[][]; locate?: (ref:string)=>void;
}) {
  const link = (id:string) => <button type="button" disabled={!locate} onClick={()=>locate?.(id)}
    className="border-0 bg-transparent p-0 text-teal-200 enabled:cursor-pointer">⌖ {id}</button>;
  const diode = ({ref,correct}:{ref:string;correct:boolean|null}) => <span key={ref}>
    {link(ref)} <span className={correct?'text-teal-200':'text-amber-200'}>
      {correct ? (zh?'方向匹配':'Polarity matches') : (zh?'核对方向':'Check polarity')}</span>{' '}
  </span>;
  return <details open={!!report.inputs} className="rounded border border-slate-700 p-2 space-y-2">
    <summary className="cursor-pointer text-teal-200">{zh?'MOSFET 驱动与保护':'MOSFET drive and protection'} · {report.devices.length}</summary>
    <p className="text-slate-400">{zh?'输入栅极对地电压区间，单位 V。源极取地或电源树电压。导通驱动用目标导通电阻对应的电压幅值，勿填阈值。':
      'Enter gate-to-ground ranges in V. Source uses ground or Power tree. Use drive magnitude for the specified RDS(on), not threshold.'}</p>
    {report.devices.map((q,i)=>{
      const v=q.voltage, saved=gateDefaults(report.inputs?.[q.ref]);
      const issues=findings.filter(row=>row[0]==='MOSFET' && row[3]===q.ref);
      return <fieldset key={q.ref} className="min-w-0 space-y-1 break-words rounded bg-slate-900 p-2 border border-slate-700">
        <div className="flex gap-x-2 flex-wrap items-center">
          <strong>{link(q.ref)} · {q.kind}</strong>
          {q.pins && Object.entries(q.pins).map(([role,[pin,net]])=><span key={role}>{role}{pin===role?'':'.'+pin} {net}</span>)}
        </div>
        {q.paths?.map(p=><p key={p.ref}>{zh?'驱动候选':'Drive candidate'} · {p.net} → {link(p.ref)} {p.value} → G</p>)}
        {!!q.bias?.length && <p>{zh?'栅源偏置':'G–S bias'} · {q.bias.map(b=><span key={b.ref}>{link(b.ref)} {b.value} </span>)}
          {q.biasOhms!=null && ' · '+number(q.biasOhms)+' Ω'}</p>}
        {q.highZ && <p className="text-sky-200">{zh?'高阻态驱动':'High-Z drive'} {number(q.highZ.driveV)} V
          {q.highZ.maxOhms!=null && <> · {zh?'标称偏置上限':'Max nominal bias'} {number(q.highZ.maxOhms)} Ω</>}</p>}
        {!!q.clamps?.length && <p>{zh?'栅源钳位':'G–S clamp'} · {q.clamps.map(diode)}</p>}
        {q.loads?.map(l=><p key={l.ref}>{zh?'续流':'Flyback'} · {link(l.ref)} ↔ {l.net} · {l.diodes.map(diode)}</p>)}
        {v && <div className="grid grid-cols-2 gap-1 bg-slate-950 rounded p-2">
          <p className="col-span-2 text-slate-400">{zh?'源极':'Source'} {interval(v.sourceV)} · {q.channel==='N'?'VGS':'−VGS'} {zh?'作为驱动':'drive'}</p>
          <div>{zh?'导通 VGS':'On VGS'}<p className="font-mono text-sky-200">{interval(v.onVgs)}</p></div>
          <div>{zh?'关断 VGS':'Off VGS'}<p className="font-mono text-sky-200">{interval(v.offVgs)}</p></div>
        </div>}
        {issues.map((row,j)=><p key={j} className={row[1]==='error'?'text-red-300':'text-amber-200'}>
          {label(row[2],zh)} {row[2]!=='fet.inputs' && row[4]}
        </p>)}
        {v && <div className="grid grid-cols-2 gap-x-2 gap-y-1">
          {gateFields.map(([key,cn,en])=><label key={key} className="min-w-0">{zh?cn:en}
            <input type="number" name={'fet-'+i+'-'+key} aria-label={q.ref+' '+(zh?cn:en)}
              step="any" min={key==='leakageUa'||key==='tolerancePct'?0:-1000} max={key==='leakageUa'?1e6:1000} defaultValue={saved[key]}
              className="w-full bg-slate-950 border border-slate-700 rounded px-1 py-1 text-slate-100 font-mono text-right"/></label>)}
        </div>}
      </fieldset>;
    })}
    <p className="text-slate-400">{zh?'漏电流取高阻态下促使导通的最坏合计。仅检查静态区间及直接连接。请另查驱动能力、上电时序、尖峰、钳位电压和续流能量。':
      'Use total worst-case leakage toward turn-on. Static ranges and direct connections only. Verify drive strength, startup, spikes, clamp voltage and flyback energy separately.'}</p>
  </details>;
}
