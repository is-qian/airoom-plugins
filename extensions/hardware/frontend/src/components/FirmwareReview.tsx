import { useRef, useState } from 'react';
import { firmwareInput, pinSnapshot, type FirmwareInput, type FirmwareReport } from '../boardOptimization';

const field='block mt-1 bg-slate-950 text-slate-100 border border-slate-700 rounded p-1.5 w-full min-w-0';
export function FirmwareReview({zh,input,report,digest,submit,locate}:{
  zh:boolean; input?:FirmwareInput; report?:FirmwareReport; digest?:string;
  submit:(input?:FirmwareInput)=>void; locate?:(ref:string)=>void;
}) {
  const t=(a:string,b:string)=>zh?a:b;
  const [ref,choose]=useState(input?.ref??'U1');
  const [text,edit]=useState(input?.ioc??'');
  const [mapping,map]=useState(Object.entries(input?.expected??{}).map(([k,v])=>k+'='+v).join('\n'));
  const [error,fail]=useState('');
  const [loading,wait]=useState(false);
  const seq=useRef(0);
  const dirty=!!digest && (text!==input?.ioc || ref!==input.ref || mapping!==Object.entries(input.expected??{}).map(([k,v])=>k+'='+v).join('\n'));
  const pins=report?.pins??[];
  const hits=pins.filter(p=>p.status==='matched').length;
  return <details open={!!digest} className="rounded-lg border border-slate-700 p-2">
    <summary className="cursor-pointer text-teal-200">STM32CubeMX · {t('引脚一致性','Pin consistency')} {!dirty && report && ' · '+hits+'/'+pins.length}</summary>
    <p className="mt-2 text-slate-400">{t('仅读取所选 .ioc 的型号、封装、引脚功能和标签。修改文件后需重新选择。','Reads device, package, pin signals and labels only. Reselect a changed .ioc file.')}</p>
    <div className="grid grid-cols-3 gap-2 my-2">
      <label>MCU<input className={field} value={ref} onChange={e=>choose(e.target.value)}/></label>
      <label className="col-span-2 min-w-0">.ioc<input type="file" accept=".ioc" className={field} onChange={async e=>{
        const file=e.currentTarget.files?.[0];
        e.currentTarget.value='';
        if(!file)return;
        const id=++seq.current;
        edit('');fail('');wait(true);
        try {
          if(file.size>2*1024*1024)throw Error(t('文件超过 2 MiB','File exceeds 2 MiB'));
          const raw=await file.text();
          if(id===seq.current)edit(pinSnapshot(raw));
        } catch(e){if(id===seq.current)fail(String(e))}
        finally{if(id===seq.current)wait(false)}
      }}/></label>
    </div>
    <label>{t('引脚配置快照','Pin snapshot')}<textarea className={field+' font-mono text-xs'} rows={4} disabled={loading} value={text} onChange={e=>edit(e.target.value)}/></label>
    <label>{t('预期功能，每行 网络=Signal','Expected functions, one net=Signal per line')}<textarea className={field+' font-mono text-xs'} placeholder="TX485=USART2_TX" rows={2} value={mapping} onChange={e=>map(e.target.value)}/></label>
    <div className="flex gap-2 my-2">
      <button className="rounded px-2 py-1 bg-teal-800 cursor-pointer" disabled={loading} onClick={()=>{
        try {fail('');submit(firmwareInput(ref,text,mapping,zh))}catch(e){fail(String(e))}
      }}>{t('核对引脚','Check pins')}</button>
      {digest && <button className="cursor-pointer" onClick={()=>submit()}>{t('移除固件快照','Remove firmware snapshot')}</button>}
    </div>
    {error && <p role="alert" className="text-rose-300">{error}</p>}
    {dirty && <p className="text-amber-200">{t('输入已变更，重新核对后再使用结果。','Inputs changed. Run the check again before using results.')}</p>}
    {digest && <p className="text-slate-400">{t('上次核对','Last check')} · {digest.slice(0,12)} · {report?.device} {report?.package}</p>}
    {!dirty && report && <><button className="text-teal-200 underline" onClick={()=>locate?.(report.ref)}>{report.ref} · {report.part}</button>
      <div className="max-h-72 overflow-auto"><table className="w-full text-left text-xs tabular-nums">
        <thead className="sticky top-0 bg-slate-900"><tr>{[t('引脚','Pin'),t('网络','Net'),'Signal',t('预期','Expected'),t('结果','Result')].map(s=><th key={s} className="p-1">{s}</th>)}</tr></thead>
        <tbody>{[...pins].sort((a,b)=>['error','warning','unverified','matched'].indexOf(a.status)-['error','warning','unverified','matched'].indexOf(b.status)).map(p=><tr key={p.pin}
          className={'border-t border-slate-800 '+(p.status==='error'?'text-rose-300':p.status==='matched'?'text-teal-200':'text-amber-200')}>
          <td className="p-1">{p.pin} · {p.number||'?'}</td><td>{p.net||'—'}</td><td>{p.signal||'—'}</td><td>{p.expected||'—'}</td>
          <td>{zh?({error:'冲突',warning:'警告',unverified:'待核实',matched:'匹配'} as Record<string,string>)[p.status]:p.status}</td>
        </tr>)}</tbody>
      </table></div></>}
    <p className="text-slate-400 mt-1">{t('核对原理图网表和配置快照。复用表、代码初始化与实际波形另查。','Compares netlist and snapshot. Verify alternate functions, initialization and waveforms separately.')}</p>
  </details>;
}
