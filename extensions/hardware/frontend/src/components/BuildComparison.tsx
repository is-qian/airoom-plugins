import {useMemo} from 'react';
import {compareBuilds,compareEvidence,type Build} from '../buildHistory';
import {SolidViewer} from './SolidViewer';

function fmt(x:number){
  return (x>=.000005?'+':'')+Number(x.toFixed(5));
}

function Evidence({before,after,zh}:{before:Build;after:Build;zh:boolean}){
  const {values,checks}=compareEvidence(before,after);
  const value=(n?:number)=>n==null?'—':Number(n.toPrecision(7));
  const check=(c?:Build['checks'][number])=>c?
    <span className={c.status==='clear'?'text-teal-300':'text-rose-300'}>
      {value(c.gap)} / {value(c.minimum)} mm · {value(c.overlap)} mm³ · {c.status==='clear'?(zh?'通过':'Clear'):(zh?'异常':'Failed')}
    </span>:<span>{zh?'无记录':'No record'}</span>;
  return <div className="tabular-nums space-y-1 break-words">
    {!!values.length&&<p><strong>{zh?'参数值变化':'Parameter changes'}</strong> · {values.map(v=>v.name+' '+value(v.from)+' → '+value(v.to)).join(' · ')}</p>}
    {(before.massG!=null||after.massG!=null)&&<p><strong>{zh?'机械件估算质量':'Estimated mechanical mass'}</strong> · {value(before.massG)} → {value(after.massG)} g
      {before.massG!=null&&after.massG!=null&&' ('+fmt(after.massG-before.massG)+' g)'}</p>}
    {(before.systemG!=null||after.systemG!=null)&&<p><strong>{zh?'整机估算质量':'Estimated system mass'}</strong> · {value(before.systemG)} → {value(after.systemG)} g
      {before.systemG!=null&&after.systemG!=null&&' ('+fmt(after.systemG-before.systemG)+' g)'}</p>}
    {before.systemCenter&&after.systemCenter&&<p>{zh?'整机重心变化':'System center shift'} ΔXYZ · {after.systemCenter.map((v,i)=>fmt(v-before.systemCenter![i])).join(', ')} mm</p>}
    {!!checks.length&&<details>
      <summary className="cursor-pointer text-teal-200">{zh?'静态检查变化':'Static check changes'} · {checks.length}</summary>
      <p>{zh?'间隙 / 下限 · 重叠体积 · 结果':'Gap / minimum · overlap · result'}</p>
      {checks.map(c=><div key={c.key} className="py-1">
        <strong>{c.pair.join(' / ')}</strong>
        <p>#{before.id} · {check(c.from)}</p><p>#{after.id} · {check(c.to)}</p>
      </div>)}
    </details>}
  </div>;
}

export function BuildComparison({before,after,zh,fixedMeshes}:{
  before:Build;after:Build;zh:boolean;fixedMeshes?:{name:string;mesh:string}[]
}){
  const diff=compareBuilds(before,after);
  const overlay=useMemo(()=>{
    if(before.meshes?.length!==before.parts.length||after.meshes?.length!==after.parts.length)return;
    const items=(b:Build)=>b.parts.map(p=>({...p,name:'#'+b.id+' · '+p.name}));
    return {parts:[...items(before),...items(after)],meshes:[...before.meshes,...after.meshes]};
  },[before,after]);
  return <div className="space-y-2 bg-slate-950 rounded p-2">
    <p className="font-semibold">#{before.id} → #{after.id} · {zh?'机械零件 · 初始装配位姿':'Mechanical parts · initial assembly poses'}</p>
    {overlay?<SolidViewer key={before.id} {...overlay} index={0} zh={zh} previous={before.parts.length} fixedMeshes={fixedMeshes}/>:
      <p className="text-amber-300">{zh?'缺少预览网格，仅显示数值对比。':'Preview meshes unavailable. Showing numerical changes only.'}</p>}
    <Evidence {...{before,after,zh}}/>
    {diff.map(d=><div key={d.name} className="tabular-nums">
      <strong>{d.name}</strong> · {d.change==='paired'?'':(d.change==='added'?(zh?'新增':'Added'):(zh?'移除':'Removed'))+' · '}
      ΔV {fmt(d.volume)} mm³
      {d.change==='paired'&&<>
        <p>{zh?'包围盒变化':'Bounds change'} ΔXYZ ({d.size.map(fmt).join(', ')}) mm</p>
        <p>{zh?'原点位移':'Origin shift'} ({d.shift.map(fmt).join(', ')}) mm · {zh?'转角':'Rotation'} {fmt(d.turn)}°</p>
      </>}
    </div>)}
    <p className="text-slate-400">{zh?'按名称配对，尺寸沿装配坐标轴。叠加用于目视复核，数值相同也可能有局部形状变化。':'Matched by name. Extents use assembly axes. Inspect the overlay for local changes even if values match.'}</p>
  </div>;
}
