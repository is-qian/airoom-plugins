import {useMemo,useRef,useState} from 'react';
import type {Plan} from '../solid';
import {dimensionsOf,withFormulas} from '../parameters';

export type ParameterReport={values:Record<string,number>;suppressed:string[]};
type Props={zh:boolean;plan:Plan;write:(p:Plan)=>void;query:<T>(request:Record<string,unknown>)=>Promise<T>;path?:string;revision?:string};
type Result={plan:Plan;parameters:ParameterReport};
const field='rounded border border-slate-700 bg-slate-950 text-slate-100 min-w-0 w-full p-1.5';
const button='rounded border border-slate-700 px-2 py-1.5 hover:border-teal-400 cursor-pointer disabled:opacity-40';
const terms:Record<string,string>={minRadius:'最小弯曲半径',allowance:'两端总预留',available:'可用长度',at:'原点',size:'尺寸',height:'高度',diameter:'直径',distance:'距离',radius:'半径',wall:'壁厚',gap:'间隙',bottom:'板下净空',headroom:'板上净空',postDiameter:'柱外径',bore:'导孔直径',end_diameter:'终端直径',thickness:'厚度',angle:'角度',dx:'筋长 X',dy:'筋长 Y',columns:'列数',rows:'行数',count:'数量',pitch_x:'列距',pitch_y:'行距',cx:'圆心 X',cy:'圆心 Y'};
const fmt=(n:number)=>Number(n.toPrecision(7));

export function SolidParameters(props:Props){
  const {zh,plan}=props;
  const modal=useRef<HTMLDialogElement>(null);
  const [open,setOpen]=useState(false);
  return <>
    <button className={button+' text-teal-200'} onClick={()=>{setOpen(true);modal.current?.showModal()}}>
      ƒx · {zh?'全局参数与尺寸关联':'Parameters and linked dimensions'} · {Object.keys(plan.parameters??{}).length}
    </button>
    <dialog ref={modal} onClose={()=>setOpen(false)} style={{width:'min(560px,94vw)',maxHeight:'90vh',margin:'auto'}}
      className="rounded-lg border border-slate-700 p-4 bg-slate-900 text-slate-100 text-xs">
      {open&&<Draft {...props} close={()=>modal.current?.close()}/>}
    </dialog>
  </>;
}

function Draft({zh,plan,write,query,path,revision,close}:Props&{close:()=>void}){
  const [rows,setRows]=useState(()=>Object.entries(plan.parameters??{}));
  const label=(text:string)=>zh?text.replace(/ · (\w+)/,(_,key)=>' · '+(terms[key]??key)).replace('PCB + Case','联查外壳'):text;
  const slots=useMemo(()=>dimensionsOf(plan),[plan]);
  const [bindings,setBindings]=useState<Record<string,string>>(()=>Object.fromEntries(
    slots.filter(s=>s.owner.formulas?.[s.key]!==undefined).map(s=>[s.id,s.owner.formulas![s.key]])));
  const [busy,wait]=useState(false);
  const [error,fail]=useState('');
  const [result,show]=useState<Result>();
  const computed=result?dimensionsOf(result.plan):slots;
  const clear=()=>{show(undefined);fail('')};
  const update=(id:string,value?:string)=>{
    const next={...bindings};
    if(value===undefined)delete next[id];else next[id]=value;
    setBindings(next);clear();
  };
  async function calculate(){
    clear();
    const next=withFormulas(plan,rows,bindings);
    if(!next){fail(zh?'参数名不得重复，请以英文字母或下划线开头，最多 32 个字母、数字或下划线。':'Use unique names like wall_mm (1–32 characters).');return}
    wait(true);
    try{show(await query<Result>({action:'solid_resolve',plan:next,path,revision}))}
    catch(e){fail(String(e))}
    finally{wait(false)}
  }
  return <fieldset className="min-w-0 space-y-3 p-0 border-0" disabled={busy}>
    <div className="flex justify-between items-center">
      <strong className="text-teal-300 text-sm">{zh?'全局参数 · mm / ° / 数量':'Global parameters · mm / ° / count'}</strong>
      <button className={button} disabled={rows.length>=32} onClick={()=>{setRows([...rows,['','']]);clear()}}>{zh?'+ 添加参数':'+ Add parameter'}</button>
    </div>
    <p className="text-slate-300 py-1">{zh?'支持四则运算和括号，如 (Length - 2 * Inset) / 2。名称区分大小写。':'Use + - * / and parentheses, e.g. (Length - 2 * Inset) / 2. Names are case sensitive.'}</p>
    {path&&<p className="text-teal-300">{zh?'联查 PCB 只读尺寸 · 长 / 宽 / 标称厚度':'Linked PCB spans and nominal thickness · read only'}<br/>
      {['PCB_X','PCB_Y','PCB_T'].map(k=>result?k+' = '+fmt(result.parameters.values[k]):k).join(' · ')}</p>}
    <div className="pt-1 grid grid-cols-[1fr_1.55fr_0.8fr_auto] items-center gap-1.5">
      <span>{zh?'名称':'Name'}</span><span>{zh?'值或公式':'Value or formula'}</span><span>{zh?'计算值':'Result'}</span><span/>
      {rows.map(([name,expr],i)=><div className="contents" key={i}>
        {[name,expr].map((v,k)=><input className={field} key={k} aria-label={k?'ƒx '+name:(zh?'参数名 ':'Name ')+(i+1)}
          value={v} maxLength={k?128:32} spellCheck={false} onChange={e=>{
            setRows(rows.map((row,j)=>j!==i?row:row.map((x,n)=>k===n?e.target.value:x) as [string,string]));clear();
          }}/>)}
        <span className="text-teal-200 tabular-nums break-all">{result?fmt(result.parameters.values[name]):'—'}</span>
        <button className={button} aria-label={(zh?'删除 ':'Delete ')+name} onClick={()=>{setRows(rows.filter((_,j)=>j!==i));clear()}}>×</button>
      </div>)}
    </div>
    <div className="flex gap-2 items-center">
      <strong className="text-teal-300 shrink-0">{zh?'关联尺寸':'Link dimension'}</strong>
      <select className={field} aria-label={zh?'关联尺寸':'Link dimension'} value="" onChange={e=>update(e.target.value,'')}>
        <option value="" disabled>{zh?'选择零件、特征、线缆或外壳尺寸':'Choose a part, feature, cable or case dimension'}</option>
        {slots.filter(s=>bindings[s.id]===undefined).map(s=><option key={s.id} value={s.id}>{label(s.label)} · {fmt(s.value)}</option>)}
      </select>
    </div>
    <div className="max-h-64 overflow-y-auto grid grid-cols-[1.5fr_1.3fr_0.65fr_auto] items-center gap-1.5">
      {computed.map(s=>bindings[s.id]!==undefined&&<div key={s.id} className="contents">
        <span className="break-all text-slate-300">{label(s.label)}</span>
        <input className={field} value={bindings[s.id]} aria-label={label(s.label)} maxLength={128} spellCheck={false} onChange={e=>update(s.id,e.target.value)}/>
        <span className={'break-all tabular-nums '+(result?'text-teal-200':'text-slate-400')}>{fmt(s.value)}</span>
        <button className={button} aria-label={(zh?'解除关联 ':'Unlink ')+s.label} onClick={()=>update(s.id)}>×</button>
      </div>)}
    </div>
    <p className="text-slate-400">{result?(zh?'尺寸已重算。应用后请重建并检查装配。':'Values refreshed. Build and check the assembly after applying.'):(zh?'灰色数值为原尺寸。解除关联会保留原尺寸。':'Gray values are original dimensions. Unlinking retains them.')}</p>
    {error&&<p role="alert" className="break-all text-rose-300">{error}</p>}
    <div className="flex gap-2 justify-end">
      <button className={button} onClick={close}>{zh?'取消':'Cancel'}</button>
      <button className={button} onClick={()=>void calculate()}>{zh?'重新计算':'Recalculate'}</button>
      <button className={button+' bg-teal-900'} disabled={!result} onClick={()=>{if(result){close();write(result.plan)}}}>{zh?'应用尺寸':'Apply dimensions'}</button>
    </div>
  </fieldset>;
}
