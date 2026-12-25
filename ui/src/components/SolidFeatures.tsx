import {useState} from 'react';
import {Box,ChevronRight,Layers3} from 'lucide-react';
import type {Plan} from '../solid';
import {moveFeature,canMove,suppressionBlock,materials,removable,topologyPlan,type Topology} from '../topology';
import {TopologyViewer} from './TopologyViewer';

type Props={path?:string;revision?:string;plan:Plan;zh:boolean;write:(p:Plan)=>void;query:<T>(r:Record<string,unknown>)=>Promise<T>};
const field='rounded border border-slate-700 bg-slate-950 text-slate-100 min-w-0 w-full p-1.5';
const button='rounded border border-slate-700 px-2 py-1.5 hover:border-teal-400 cursor-pointer disabled:opacity-40';
const names:Record<string,string[]>={box:['长方体','Box'],cylinder:['圆柱','Cylinder'],extrude:['拉伸','Extrude'],revolve:['旋转','Revolve'],
  fillet:['圆角','Fillet'],chamfer:['倒角','Chamfer'],offset_face:['偏移面','Offset face'],fastener:['紧固件','Fastener']};
const dimensions:Record<string,string[]>={height:['高度','Height'],radius:['半径','Radius'],diameter:['直径','Diameter'],distance:['距离','Distance']};

export function SolidFeatures({plan,zh,write,query,path,revision}:Props){
  const [choice,select]=useState([0,0]);
  const pi=plan.parts[choice[0]]?choice[0]:0;
  const p=plan.parts[pi];
  const fi=Math.min(choice[1],p.features.length-1);
  const f=p.features[fi] as ({kind:string}&Record<string,unknown>)|undefined;
  const [snapshot,show]=useState<{key:string;data:Topology}>();
  const [loading,wait]=useState(false);
  const [error,fail]=useState('');
  const req=topologyPlan(p,plan.parameters);
  const key=JSON.stringify([req,path,revision]);
  const current=key===snapshot?.key?snapshot.data:undefined;
  async function build(){
    wait(true);fail('');show(undefined);
    try{show({key,data:await query<Topology>({action:'solid_topology',plan:req,path,revision})})}
    catch(e){fail(String(e))}
    finally{wait(false)}
  }
  const selected=p.features[fi];
  const block=suppressionBlock(plan,pi,fi);
  const move=(from:number,to:number)=>{
    const next=moveFeature(plan,pi,from,to);
    if(next){select([pi,to]);write(next);fail('')}
    else if(from!==to)fail(zh?'首项和依赖选面选边的历史不能重排。':'Base features and history used by face or edge selections are locked.');
  };
  const numberField=(label:string,value:number,change:(v:number)=>void,formula?:string)=><label className="min-w-0 text-slate-300" key={label}>{label}
    <input type="number" step="any" key={value} disabled={!!formula} className={field} defaultValue={value} onBlur={e=>{
      const n=e.target.valueAsNumber;
      if(!Number.isFinite(n)){e.target.value=String(value);return}
      if(n!==value)change(n);
    }}/>{formula&&<span className="block text-teal-300 break-all">ƒx {formula}</span>}</label>;
  const lang=zh?0:1;
  const name=(k:string)=>Object.prototype.hasOwnProperty.call(names,k)?names[k][lang]:k;
  return <details className="rounded-lg border border-slate-700 p-2">
    <summary className="font-semibold text-teal-300 cursor-pointer">{zh?'特征树 · 选面选边与材料':'Feature tree · Faces, edges and materials'}</summary>
    <div className="mt-2 space-y-2">
      <div className="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)] gap-2">
        <div className="bg-slate-950 rounded p-1 max-h-72 overflow-auto">
          <p className="text-slate-400 px-1 py-1">{zh?'拖动次级特征排序':'Drag secondary features to reorder'}</p>
          {plan.parts.map((piece,i)=><div key={i}>
            <button className={'border-0 flex gap-1 w-full items-center p-1.5 text-left cursor-pointer '+(pi===i?'text-teal-300 bg-slate-900 rounded':'text-slate-300')} aria-expanded={pi===i}
              onClick={()=>{select([i,0]);fail('')}}><ChevronRight size={12} className={pi===i?'rotate-90':''}/><Box size={14}/><strong className="truncate">{piece.name}</strong></button>
            {pi===i&&piece.features.map((feature,j)=>{
              const op=(feature as {op?:string}).op;
              return <button className={'border-0 flex gap-1 items-center w-full rounded p-1.5 pl-3 text-left cursor-pointer hover:bg-slate-800 '+(fi===j?'bg-teal-900 text-teal-100':'')}
                key={j} draggable={j>0} onDragStart={e=>{e.dataTransfer.setData('application/x-solid-feature',pi+'/'+j);e.dataTransfer.effectAllowed='move'}}
                onDragOver={e=>{if(j&&e.dataTransfer.types.includes('application/x-solid-feature'))e.preventDefault()}}
                onDrop={e=>{
                  e.preventDefault();
                  const [part,from]=e.dataTransfer.getData('application/x-solid-feature').split('/').map(Number);
                  if(part===pi&&!e.currentTarget.closest('fieldset:disabled'))move(from,j);
                }}
                aria-pressed={fi===j} onClick={()=>select([i,j])}>
                <span className="text-slate-400">{j+1}</span>
                <span className={'truncate '+(feature.suppressed?'line-through text-slate-400':'')}>{op==='cut'?'− ':op==='join'?'+ ':''}{name(feature.kind)}</span>
                {feature.suppressed&&<span className="text-amber-300">{zh?'已抑制':'Off'}</span>}
                {feature.formulas&&<span className="text-teal-300">ƒx</span>}
              </button>;
            })}
          </div>)}
        </div>
        <div className="space-y-2 min-w-0">
          <label className="block break-all">{p.name} · {zh?'材料':'Material'}
            <select className={field} value={p.material??''} onChange={e=>{p.material=e.target.value||undefined;write(plan)}}>
              <option value="">{zh?'未指定':'Unspecified'}</option>
              {Object.entries(materials).map(([k,v])=><option key={k} value={k}>{zh?v:k}</option>)}
            </select>
          </label>
          {f&&<div className="space-y-2 bg-slate-950 rounded p-2">
            <strong className="flex gap-1 items-center text-teal-200"><Layers3 size={13}/> #{fi+1} · {name(f.kind)} · mm</strong>
            {fi>0&&<>
              <div className="flex flex-wrap gap-1">
                {[-1,1].map(d=><button className={button} key={d} disabled={!canMove(plan,pi,fi,fi+d)}
                  onClick={()=>move(fi,fi+d)}>{d<0?(zh?'↑ 上移':'↑ Up'):(zh?'↓ 下移':'↓ Down')}</button>)}
                <button className={button+' text-amber-300'} disabled={!!block} onClick={()=>{
                  if(selected.suppressed)delete selected.suppressed;else selected.suppressed=true;
                  write(plan);fail('');
                }}>{selected.suppressed?(zh?'恢复特征':'Resume feature'):(zh?'抑制特征':'Suppress feature')}</button>
              </div>
              {block&&<p className="text-amber-300">{block==='mate'?(zh?'装配基准引用中':'Used by a mate'):
                block==='downstream'?(zh?'请先抑制后续选面或选边特征。':'Suppress later face or edge edits first.'):
                (zh?'请先恢复前面的特征。':'Resume earlier features first.')}</p>}
            </>}
            {['at','size'].map(k=>{
              const vals=f[k];
              if(!Array.isArray(vals)||vals.length!==3||!vals.every(Number.isFinite))return null;
              return <div className="grid grid-cols-3 gap-1" key={k}>{vals.map((v,i)=>numberField(
                (k==='at'?(zh?'原点':'Origin'):(zh?'尺寸':'Size'))+' '+'XYZ'[i],v,n=>{vals[i]=n;write(plan)},selected.formulas?.[k+'.'+i]))}</div>;
            })}
            {Object.keys(dimensions).map(k=>typeof f[k]==='number'&&numberField(dimensions[k][lang],f[k],v=>{f[k]=v;write(plan)},selected.formulas?.[k]))}
            {typeof f.face==='string'&&<p className="break-all text-slate-400">{f.face}</p>}
            {Array.isArray(f.edges)&&<p className="break-all text-slate-400">{zh?'选边':'Edges'} · {JSON.stringify(f.edges)}</p>}
            {f.kind==='fastener'&&<p>{zh?'标准件几何只读':'Read-only catalog geometry'}</p>}
            {fi>0&&fi===p.features.length-1&&(removable(plan,pi,fi)?
              <button className={button+' text-rose-300'} onClick={()=>{p.features.pop();select([pi,fi-1]);write(plan)}}>{zh?'移除末项':'Remove last feature'}</button>:
              <p className="text-amber-300">{zh?'装配基准正在引用此特征。':'Referenced by a mate.'}</p>)}
          </div>}
        </div>
      </div>
      {p.features.some(x=>x.suppressed)?<p className="text-amber-300">{zh?'恢复全部特征后可继续选面选边。':'Resume all features to add face or edge edits.'}</p>:
      f&&f.kind!=='fastener'&&(current?
        <TopologyViewer key={key} data={current} zh={zh} append={feature=>{
          p.features.push(feature);select([pi,p.features.length-1]);write(plan);show(undefined);
        }}/>:
        <button className={button+' w-full bg-teal-950 text-teal-100'} disabled={loading||p.features.length>=24} onClick={()=>void build()}>
          {loading?(zh?'正在生成零件…':'Building part…'):(zh?'重建零件并选面或选边':'Build part and pick faces or edges')}
        </button>)}
      {error&&<p role="alert" className="break-all text-rose-300">{error}</p>}
    </div>
  </details>;
}

export type Mass={parts:{name:string;massG:number;densityGcm3:number;material:string}[];missing:string[];
  massG?:number;centerMm?:number[];inertiaGmm2?:number[][]};
const fmt=(n:number)=>Number(n.toPrecision(6));
export function MassReview({mass,zh}:{mass:Mass;zh:boolean}){
  return <div className="rounded-lg bg-slate-950 p-3 space-y-2">
    <div className="flex justify-between font-semibold text-teal-300">
      <span>{zh?'质量属性 · 初始位姿':'Mass properties · Initial pose'}</span>
      {mass.massG!=null&&<span>{fmt(mass.massG)} g</span>}
    </div>
    {mass.parts.map(r=><div key={r.name} className="flex gap-2 justify-between flex-wrap">
      <span>{r.name} · {zh?materials[r.material]:r.material}</span><span>{r.densityGcm3} g/cm³ · {fmt(r.massG)} g</span>
    </div>)}
    {!!mass.missing.length&&<p className="text-amber-300 break-all">{zh?'材料未指定，无法汇总':'Missing materials, totals unavailable'} · {mass.missing.join(', ')}</p>}
    {mass.centerMm&&<p>{zh?'装配重心':'Center of mass'} XYZ · {mass.centerMm.map(fmt).join(', ')} mm</p>}
    {mass.inertiaGmm2&&<details className="overflow-x-auto">
      <summary className="cursor-pointer text-teal-200">{zh?'绕重心的惯量张量':'Centroidal inertia tensor'} · g·mm²</summary>
      <table className="w-full text-right tabular-nums"><thead><tr><th/><th>X</th><th>Y</th><th>Z</th></tr></thead>
        <tbody>{mass.inertiaGmm2.map((row,i)=><tr key={i}><th>{'XYZ'[i]}</th>{row.map((v,k)=><td key={k}>{fmt(v)}</td>)}</tr>)}</tbody>
      </table>
    </details>}
    <p className="text-slate-400">{zh?'按均质实体估算，仅含计划内零件，不计联查板卡和外壳。':'Uniform solids in the plan only. Linked PCBA and case excluded.'}</p>
  </div>;
}
