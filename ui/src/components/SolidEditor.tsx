import {useState} from 'react';
import {Mates,SolidSketch} from './SolidSketch';
import {SolidViewer} from './SolidViewer';
import {newSketch,solidPlan,solidRequest} from '../solid';

type Report={
  meshes?:string[]; views?:Record<string,string>; status:'clear'|'blocked'; proposal?:string; folder?:string;
  board?:{nominal:number;exported:number;margin:number};
  coverage?:{included:number;total:number;missing:string[]};
  parts:{name:string;file:string;volume:number;bounds:number[];pose:number[][];relative?:{at:number[];turn:number}}[];
  checks:{pair:string[];gap:number;minimum:number;overlap:number;contactArea?:number;status:'no_contact'|'clear'|'overlap'|'gap'}[];
};
type Props={
  zh:boolean; path:string; revision?:string; available:boolean;
  query:<T>(req:Record<string,unknown>)=>Promise<T>; insert?:(value:string)=>void;
};
const button='border border-slate-700 rounded px-2 py-1.5 hover:border-teal-400 cursor-pointer disabled:opacity-50';
const field='w-full min-w-0 p-1 rounded border border-slate-700 bg-slate-950 text-slate-100';
const fmt=(v:number)=>v>0&&v<0.00001?v.toExponential(2):Number(v.toFixed(5)).toString();

export function SolidEditor({zh,path,revision,available,query,insert}:Props){
  const [text,setText]=useState('');
  const [past,remember]=useState<string[]>([]);
  const [future,redo]=useState<string[]>([]);
  const [linked,link]=useState(false);
  const [view,select]=useState('iso');
  const [busy,wait]=useState(false);
  const [report,show]=useState<Report>();
  const [error,fail]=useState('');
  const [saved,save]=useState('');
  const plan=solidPlan(text);
  const req=solidRequest(text,linked,path,revision);
  const update=(v:string)=>{setText(v);fail('');save('');show(undefined)};
  const write=(v:unknown)=>{
    if(text.length<=131072)remember([...past.slice(-29),text]);
    redo([]);update(JSON.stringify(v,null,2));
  };
  const travel=(back:boolean)=>{
    const stack=back?past:future;
    if(!stack.length)return;
    (back?redo:remember)([...(back?future:past),text]);
    (back?remember:redo)(stack.slice(0,-1));
    update(stack[stack.length-1]);
  };
  async function run(action:'solid_example'|'solid'|'publish'|'discard'){
    fail('');wait(true);save('');select('iso');
    try{
      if(action==='solid_example')write(await query({action}));
      else if(action==='solid' && req)show(await query<Report>(req));
      else if(report?.proposal){
        const result=await query<{folder:string;published:boolean}>({action,proposal:report.proposal});
        if(result.published)save(result.folder);
      }
    }catch(e){fail(String(e))}
    finally{if(action==='publish'||action==='discard')show(undefined);wait(false)}
  }
  const views=Object.keys(report?.views??{});
  if(report?.meshes)views.push('orbit');
  const current=views.includes(view)?view:views[0];
  const angles:Record<string,string>=zh?{orbit:'交互 3D',iso:'轴测',front:'正视',bottom:'底视'}:{orbit:'Orbit 3D',iso:'Isometric',front:'Front',bottom:'Bottom'};
  const labels=zh?{no_contact:'未贴合',gap:'间隙不足',overlap:'实体干涉',clear:'符合'}:{no_contact:'No contact',gap:'Low gap',overlap:'Overlap',clear:'Clear'};
  return <details className="rounded-lg border border-slate-700 px-3 py-2 bg-slate-900 text-xs text-slate-200">
    <summary className="cursor-pointer font-semibold">{zh?'SolidCraft · 零件与装配':'SolidCraft · Parts and assembly'}</summary>
    <fieldset disabled={busy} className="space-y-3 min-w-0 mt-3 border-0 p-0">
      {!available && <p className="text-amber-300">{zh?'需要 SolidCraft 和 CAD 运行时':'Requires SolidCraft and the CAD runtime'}</p>}
      {!report?.proposal && <>
        <div className="flex flex-wrap gap-2 items-center">
          <button className={button} onClick={()=>void run('solid_example')}>{zh?'载入底板与阶梯销示例':'Load plate and pin example'}</button>
          {!text.trim() && <>
            <button className={button} onClick={()=>write(newSketch('extrude'))}>{zh?'新建拉伸草图':'New extruded sketch'}</button>
            <button className={button} onClick={()=>write(newSketch('revolve'))}>{zh?'新建旋转草图':'New revolved sketch'}</button>
          </>}
          {(past.length>0||future.length>0) && <>
            <button className={button} disabled={!past.length} onClick={()=>travel(true)}>{zh?'撤销':'Undo'}</button>
            <button className={button} disabled={!future.length} onClick={()=>travel(false)}>{zh?'重做':'Redo'}</button>
          </>}
          {insert && <button className={button} onClick={()=>insert((zh?'请用 hardware_query 的 solid_example 和 solid 设计并复核装配，返回可粘贴的完整 plan JSON 和未核实项。':'Use hardware_query solid_example and solid to design and check an assembly. Return pasteable plan JSON and list unknowns.')+'\n'+JSON.stringify(req??(linked?{path,revision}:{})))}>{zh?'请员工设计':'Ask for a design'}</button>}
        </div>
        <label className="flex gap-2 items-center">
          <input type="checkbox" checked={linked} disabled={!revision} onChange={e=>{link(e.target.checked);update(text)}}/>
          {zh?'联查当前 PCB 与已加载器件':'Include PCB and loaded components'}
        </label>
        {linked && <p className="break-all text-slate-400">{path} · {revision?.slice(0,10)}<br/>{zh?'板框左上角底面为原点，向右 +X、向下 −Y、向上 +Z。':'Origin at bottom of top-left corner. Right +X, down −Y, up +Z.'}</p>}
        {plan && <div className="space-y-2">
          <label className="flex items-center gap-2">{zh?'最小间隙 (mm)':'Minimum gap (mm)'}
            <input className={field+' max-w-20'} type="number" defaultValue={plan.clearance??0} key={plan.clearance} step="any" min="0" max="20"
              onBlur={e=>{if(!Number.isFinite(e.target.valueAsNumber)){e.target.value=String(plan.clearance??0);return}if(e.target.valueAsNumber!==(plan.clearance??0))write({...plan,clearance:e.target.valueAsNumber})}}/>
          </label>
          <div className="grid grid-cols-[1.5fr_repeat(4,1fr)] gap-1 items-center">
            {[zh?'相对位置':'Relative pose','X','Y','Z','Z°'].map(k=><span className="text-slate-400" key={k}>{k}</span>)}
            {plan.parts.map((p,i)=><div className="contents" key={i}>
              <strong className="break-all">{p.name}{p.parent && <small className="block text-slate-400">↳ {p.parent}</small>}</strong>
              {p.mate?<span className="col-span-4 text-teal-300">{zh?'由约束定位':'Positioned by mate'}</span>:[...p.at,p.turn??0].map((v,j)=><input className={field} type="number" step="any" aria-label={p.name+' '+['X','Y','Z','Z°'][j]} key={j+'-'+v} defaultValue={v}
                onBlur={e=>{const n=e.target.valueAsNumber;if(!Number.isFinite(n)){e.target.value=String(v);return}if(n===v)return;
                  if(j===3)p.turn=n;else p.at[j]=n;write(plan)}}/>)}
            </div>)}
          </div>
          <Mates {...{plan,write,zh}}/>
          <SolidSketch {...{plan,write,zh}}/>
        </div>}
      </>}
      <details open={!plan||undefined}>
        <summary className="text-slate-300 cursor-pointer">{zh?'特征与装配参数 · JSON':'Features and placement · JSON'}</summary>
        <textarea className={field+' mt-2 h-48 font-mono'} placeholder={zh?'粘贴 plan JSON 或载入示例':'Paste plan JSON or load example'} aria-label="SolidCraft JSON"
          value={text} readOnly={!!report?.proposal} onChange={e=>{remember([]);redo([]);update(e.target.value)}} spellCheck={false}/>
      </details>
      {!report?.proposal && <button disabled={!req||!available} className={button+' w-full bg-teal-950 text-teal-100'} onClick={()=>void run('solid')}>{zh?'重建并检查装配':'Build and check assembly'}</button>}
      {busy && <p role="status">{zh?'正在处理…':'Working…'}</p>}
      {error && <p role="alert" className="break-all text-rose-300">{error}</p>}
      {report && <>
        <div className="flex justify-between font-semibold">
          <span>STEP · {report.parts.length} {zh?'个零件':'parts'}{report.board?' + PCBA':''}</span>
          <span className={report.proposal?'text-teal-300':'text-rose-300'}>{report.proposal?(zh?'可另存':'Ready to save'):(zh?'装配检查未通过':'Assembly blocked')}</span>
        </div>
        {views.length>1 && <div className="flex flex-wrap gap-1">{views.map(k=>
          <button key={k} aria-pressed={k===current} className={button+(k===current?' bg-teal-900 text-teal-100':'')} onClick={()=>select(k)}>{angles[k]}</button>)}</div>}
        {current==='orbit' && report.meshes?<SolidViewer zh={zh} meshes={report.meshes} parts={report.parts}/>:report.views?.[current]?<img className="bg-slate-950 w-full rounded-lg max-h-64 object-contain" src={'data:image/png;base64,'+report.views[current]} alt="SolidCraft STEP"/>:<p>{zh?'未生成快照':'Snapshot unavailable'}</p>}
        {report.parts.map((p,i)=><div key={p.file} className="flex justify-between flex-wrap gap-1">
          <span>{p.name} · {p.file}.sc</span>
          <span>{p.bounds.slice(3).map((v,i)=>fmt(v-p.bounds[i])).join(' × ')} mm · {fmt(p.volume)} mm³</span>
          {plan?.parts[i]?.mate && p.relative && <span className="w-full text-teal-300">{zh?'相对位置':'Relative pose'} · {p.relative.at.map(fmt).join(', ')} mm · {fmt(p.relative.turn)}°</span>}
        </div>)}
        {report.board && report.coverage && <div className="text-slate-300">
          <p>PCBA · {report.coverage.included}/{report.coverage.total} STEP · {zh?'标称 / 导出板厚':'Nominal / exported'} {fmt(report.board.nominal)} / {fmt(report.board.exported)} mm</p>
          <p>{zh?'板厚差保守加到所有板件间隙':'Extra clearance on all PCB pairs'} +{fmt(report.board.margin)} mm</p>
          {!!report.coverage.missing.length && <p className="text-rose-300">{zh?'缺模型':'Missing models'} · {report.coverage.missing.join(', ')}</p>}
        </div>}
        {!!report.checks.length && <table className="w-full text-xs text-right">
          <thead className="text-slate-400"><tr><th className="text-left">{zh?'检查对象':'Pair'}</th><th>{zh?'间隙 / 下限 mm':'Gap / min mm'}</th><th>{zh?'重叠 mm³':'Overlap mm³'}</th><th>{zh?'结果':'Result'}</th></tr></thead>
          <tbody>{report.checks.map(c=><tr className="border-t border-slate-700" key={c.pair.join('/')}>
            <td className="text-left py-1.5 break-all">{c.pair.join(' / ')}
              {c.contactArea!==undefined && <small className="block">{zh?'贴合面积':'Contact'} · {fmt(c.contactArea)} mm²</small>}</td><td>{fmt(c.gap)} / {fmt(c.minimum)}</td><td>{fmt(c.overlap)}</td>
            <td className={c.status==='clear'?'text-teal-300':'text-rose-300'}>{labels[c.status]}</td>
          </tr>)}</tbody>
        </table>}
        <p className="text-slate-400">{zh?'仅核对静态实体。装配 STEP 仅含机械零件，公差、运动和实物配合待验证。':'Static solids only. Assembly STEP contains mechanical parts only. Verify tolerances, motion and physical fit.'}</p>
        {report.proposal && <div className="flex gap-2">
          <button className={button} onClick={()=>void run('discard')}>{zh?'返回修改':'Back to edit'}</button>
          <button className={button+' bg-teal-900 flex-1'} onClick={()=>void run('publish')}>{zh?'批准另存装配':'Approve and save assembly'}</button>
        </div>}
      </>}
      {saved && <p className="text-teal-300 break-all" role="status">{zh?'已另存':'Saved'} · {saved}</p>}
    </fieldset>
  </details>
}
