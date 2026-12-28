import { factoryPlan, factoryMetrics, type Factory } from '../factory';
import { useState } from 'react';
import { assemblyGroups, type AssemblySummary } from '../assembly';

type Delivery = {
  factory?:Factory;
  assembly?: AssemblySummary;
  assemblySides?:{TOP:number;BOTTOM:number};
  proposal: string; folder: string; layers: number; components: number; pads: number;
  checks:[string,string,number?][]; artifacts: {path: string; sha256: string}[];
};
const button='rounded border border-slate-700 hover:bg-slate-800 px-2 py-1.5 cursor-pointer disabled:opacity-50';

export function FactorySummary({report:r,zh}:{report:Factory;zh:boolean}) {
  return <section className="rounded-lg border border-slate-700 p-3 bg-slate-900 space-y-2">
    <div className="flex flex-wrap justify-between gap-1">
      <strong className="text-slate-100">{r.name} · FR-4 · 1 oz</strong>
      <span className={r.exportBlocked?'text-amber-200':'text-teal-200'}>
        {r.exportBlocked?(zh?'工艺检查阻止导出':'Process checks block export'):(zh?'所查项目未见超限':'Within checked limits')}
      </span>
    </div>
    <p>{r.layers} Cu · {r.thickness} mm · {zh?'直线段':'Segments'} {r.segments} · {zh?'已查孔':'Holes checked'} {r.holes}</p>
    <table className="w-full text-right">
      <thead className="text-slate-400"><tr><th className="text-left">mm</th>
        <th>{zh?'下限':'Limit'}</th><th>{zh?'实测最小值':'Minimum found'}</th></tr></thead>
      <tbody>{factoryMetrics(r,zh).map(m=><tr key={m.label} className="border-t border-slate-800">
        <td className="py-1 text-left">{m.label}</td><td>{m.min}</td>
        <td className={m.failed?'font-bold text-rose-300':''}>{m.failed?'↓ ':''}{m.actual}</td>
      </tr>)}</tbody>
    </table>
    <p>{zh?'超限':'Findings'} {r.findings} · {zh?'未完成':'Incomplete'} {r.incomplete} · {zh?'省略明细':'Omitted'} {r.omitted}</p>
    <p className="text-slate-400">{zh?'仅核对同层异网直线间距。焊盘间距、铺铜、板边、孔距、阻焊和下单叠层须另查。横线表示没有测量结果。':
      'Spacing covers same-layer straight tracks on different nets. Check pad gaps, pours, edges, hole spacing, mask and stack separately. Dashes mean no measurement.'}</p>
    <details className="text-slate-400 break-all"><summary className="cursor-pointer">{zh?'工艺来源':'Process source'} · {r.asOf}</summary>{r.source}{r.slotSource && <p>{r.slotSource}</p>}</details>
  </section>;
}

export function HardwareDelivery({preset,setPreset,path,revision,zh,query,enabled,blueprint,archive,insert}:{
  preset:string; setPreset?:(preset:string)=>void;
  path:string; revision?:string; zh:boolean; enabled:boolean; blueprint?:boolean; archive?:string;
  query:<T>(request:Record<string,unknown>)=>Promise<T>; insert?:(text:string)=>void;
}) {
  const [text,setText]=useState(archive);
  const [pack,setPack]=useState<Delivery>();
  const [saved,setSaved]=useState('');
  const [busy,wait]=useState(false);
  const [error,fail]=useState('');
  async function run(action:'export'|'publish'|'discard'|'blueprint'){
    wait(true);fail('');setSaved('');
    try{
      if(action==='blueprint'){
        const result=await query<{plan:unknown}>({action,path,revision});
        setText(JSON.stringify(result.plan,null,2));
      }else if(action==='export'){
        setPack(await query<Delivery>({action,path,revision,plan:factoryPlan(preset)}));
      }else if(pack){
        await query({action,proposal:pack.proposal});
        if(action==='publish')setSaved(pack.folder);
      }
    }catch(e){
      fail(zh && String(e).includes('Factory or project process checks failed')
        ? '板厂或工程规则超限，或检查未完成。请在「工艺与物料」核对明细。' : String(e));
    }
    finally{
      if(action==='publish'||action==='discard')setPack(undefined);
      wait(false);
    }
  }
  if(!setPreset && !enabled && !blueprint && !archive && !pack)return null;
  return <fieldset disabled={busy} className="space-y-2 min-w-0">
    {setPreset && !pack && <label className="flex items-center gap-2">
      <span className="shrink-0">{zh?'板厂预设':'Factory preset'}</span>
      <select className="min-w-0 flex-1 rounded bg-slate-900 border border-slate-700 p-1.5"
        value={preset} onChange={e=>{fail(''); setSaved(''); setPreset(e.target.value)}}>
        <option value="">{zh?'不附加预设 · 保留工程规则':'Project rules only'}</option>
        <option value="jlcpcb1oz">JLCPCB · FR-4 · 1 oz</option>
        <option value="pcbway1oz">PCBWay · FR-4 · 1 oz</option>
      </select>
    </label>}
    {enabled && !pack && <button className={button} onClick={()=>void run('export')}>{zh?'检查并预览生产包':'Check and preview manufacturing package'}</button>}
    {blueprint && !text && <button className={button} onClick={()=>void run('blueprint')}>{zh?'查看旧版设计稿':'View archived plan'}</button>}
    {text && <details open className="rounded border border-slate-700 p-2">
      <summary>{zh?'旧版设计稿 · 只读':'Archived plan · Read only'}</summary>
      <p className="text-amber-200">{zh?'已有工程请直接编辑 KiCad 源文件。仅有旧稿时，请员工核对引脚、封装和布局后重新交稿。':'Edit the existing KiCad project. For plans without source files, request a native proposal after checking pins, footprints and placement.'}</p>
      <pre className="overflow-auto max-h-48 text-xs">{text}</pre>
      {insert && <button className={button} onClick={()=>insert((zh?'请将以下旧稿作为参考，核实引脚、封装和布局，使用原生 KiCad 提交 hardware-edit 提案。':'Use the archive below as a reference. Verify pins, footprints and layout. Submit a native hardware-edit proposal.')+'\n'+(archive?'':JSON.stringify({path,revision})+'\n')+text)}>{zh?'请员工迁移':'Request migration'}</button>}
    </details>}
    {pack && <div className="rounded border border-slate-700 p-2 space-y-2">
      <strong className="text-teal-200">{zh?'生产包预览':'Package preview'} · {pack.layers} Cu · {pack.components} {zh?'网表器件':'netlist parts'} · {pack.pads} {zh?'焊盘':'pads'}</strong>
      {pack.factory && <FactorySummary report={pack.factory} zh={zh}/>}
      {pack.assembly && <div className="space-y-1">
        <p>BOM · {pack.assembly.bomCount} · {zh?'贴装位号':'Placement refs'} · {pack.assembly.placementCount}</p>
        {pack.assemblySides && <p>{zh?'装配复核草稿':'Assembly checklist'} · assembly-guide.txt · TOP {pack.assemblySides.TOP} · BOTTOM {pack.assemblySides.BOTTOM}</p>}
        {assemblyGroups(pack.assembly,zh).map(({label,refs})=>
          <p className="break-words text-amber-200" key={label}>{label} ({refs.length}) · {refs.join(', ')}</p>)}
      </div>}
      <p>{zh?'ERC、DRC、一致性和铜层连通性检查通过。STEP 仅含板体，仍需核对工艺、贴片机角度约定和极性。':'ERC, DRC, parity and copper connectivity checks passed. Board-only STEP. Verify process, machine rotation conventions and polarity separately.'}</p>
      {pack.checks.map(([name,state,count])=><p key={name} className={state==='clear'?'text-teal-200':'text-amber-200'}>
        {zh && name==='Placement' ? '贴装检查' : name} · {zh ? ({clear:'未发现问题',incomplete:'未完成',skipped:'未执行',findings:'待复核'} as Record<string,string>)[state]??state : state} {count||''}</p>)}
      <p className="break-all">{pack.folder}</p>
      <details><summary>{zh?'文件及校验值':'Files and hashes'} · {pack.artifacts.length} + review.json {pack.assemblySides && '+ SHA256SUMS'}</summary>
        <div className="overflow-auto max-h-60">{pack.artifacts.map(f=><div className="text-xs break-all mt-1" key={f.path}>{f.path}<div className="text-slate-400 font-mono">{f.sha256}</div></div>)}</div>
      </details>
      <button className={button} onClick={()=>void run('discard')}>{zh?'取消导出':'Cancel export'}</button>
      <button className={button+' bg-teal-900'} disabled={!enabled} onClick={()=>void run('publish')}>{zh?'批准另存生产包':'Approve and save package'}</button>
    </div>}
    {busy && <p role="status">{zh?'处理中…':'Working…'}</p>}
    {saved && <p role="status" className="break-all text-teal-200">{zh?'已保存':'Saved'} · {saved}</p>}
    {error && <p role="alert" className="break-all text-amber-200">{error}</p>}
  </fieldset>;
}
