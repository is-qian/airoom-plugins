import {screwBlocked,screwSelection,type Plan,type Review,type Screw} from '../enclosure';

const labels:Record<keyof Screw,[string,string]>={
  diameter:['螺杆直径','Shank Ø'],length:['头下长度','Under-head length'],
  headDiameter:['头部直径','Head Ø'],headHeight:['头部高度','Head height'],
  lengthTolerance:['长度偏差 ±','Length ±'],gripTolerance:['夹持厚度偏差 ±','Grip ±'],
  minEngagement:['最小伸入深度','Min. penetration'],tipClearance:['最小孔底余量','Min. tip gap'],
  driverDiameter:['刀杆直径','Shaft Ø'],reach:['刀杆伸出长度','Shaft reach'],handleDiameter:['手柄直径','Handle Ø'],
};
const mm=(v:number)=>Number(v.toFixed(3)).toString();

export function ScrewSettings({zh,plan,change,count}:{
  zh:boolean;plan:Plan;change:(patch:Partial<Plan>)=>void;count:number;
}){
  const screw=plan.screw;
  return <section className="rounded-lg border border-slate-700 bg-slate-900 p-2.5 space-y-2">
    <label className="flex gap-2 text-teal-200 font-semibold">
      <input type="checkbox" checked={!!screw} disabled={!screw&&!count}
        onChange={e=>change({screw:e.target.checked?{
          diameter:2.5,length:plan.lidScrews?14:4,headDiameter:4.5,headHeight:2,
          lengthTolerance:0.1,gripTolerance:0.2,minEngagement:2,tipClearance:0.5,
          driverDiameter:4,reach:15,handleDiameter:18,
        }:undefined})}/>
      {zh?'螺钉与工具空间检查':'Screw and driver access'}
    </label>
    {!count && <p className="text-amber-200">{zh?'请先选择安装孔':'Select mounting holes first'}</p>}
    {screw && <>
      <p className="text-slate-300">{plan.lidScrews
        ? zh?'合盖后拧紧，穿过上盖、压柱和 PCB。':'Tighten through the lid, spacer and PCB after closing.'
        : zh?'开盖固定 PCB，再核对合盖净空。':'Secure the PCB with the lid off, then check closed clearance.'}
        {' · '}{count} × {zh?'同规格':'identical'} · mm</p>
      <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
        {(Object.keys(labels) as (keyof Screw)[]).map(k=><label key={k}>
          {labels[k][zh?0:1]}
          <input className="min-w-0 w-full rounded border border-slate-700 bg-slate-950 px-1.5 py-1 text-slate-100"
            type="number" min={0} step="any" value={screw[k]}
            onChange={e=>change({screw:{...screw,[k]:Number(e.target.value)}})}/>
        </label>)}
      </div>
      <p className="text-amber-200">{zh?'初值仅供演示。请按供应商图纸和实测工具填写，刀杆从螺钉头顶量至手柄。更改装配方式后需复核长度。仅核对几何伸入，不验证螺纹强度。':'Example values only. Check supplier dimensions and measure from head top to handle. Recheck length after switching assembly mode. Penetration does not establish thread strength.'}</p>
    </>}
  </section>;
}

export function ScrewReport({zh,review,index,select}:{
  zh:boolean;review:Review;index?:number;select:(i:number)=>void;
}){
  const row=screwSelection(review,index);
  if(!row) return null;
  const {grip,radialGap,tipGap,penetration,minReach,lengthRange}=row;
  const screw=review.plan.screw;
  if(!screw) return null;
  const lengthOk=lengthRange && screw.length>=lengthRange[0]-1e-9 && screw.length<=lengthRange[1]+1e-9;
  const data=zh?['夹持厚度','径向间隙','伸入范围','最小孔底余量']:['Grip','Radial gap','Penetration','Min. tip gap'];
  const values=[mm(grip),mm(radialGap),penetration.map(mm).join(' – '),mm(tipGap)];
  const mode=review.plan.lidScrews?(zh?'合盖':'Closed'):(zh?'开盖':'Open');
  return <section className="rounded-lg border border-slate-700 bg-slate-900 p-2.5 space-y-2">
    <div className="flex items-center gap-2 flex-wrap">
      <strong className="text-teal-200">{zh?'工具路径':'Driver path'} · {mode}</strong>
      {review.links?.screws?.map(r=>{
        const bad=screwBlocked(review,r);
        return <button key={r.index} aria-pressed={r===row} onClick={()=>select(r.index)}
          className={'cursor-pointer rounded border px-2 py-1 '+(r===row?'border-teal-300 bg-slate-800 ':'border-slate-600 ')+(bad?'text-red-300':'text-slate-100')}>
          {bad?'⚠ ':''}{r.reference??'#'+r.index}
        </button>;
      })}
    </div>
    <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
      {values.map((value,i)=><div key={i} className="rounded bg-slate-950 p-2 tabular-nums">
        <p className="text-slate-400">{data[i]}</p><strong>{value} mm</strong>
      </div>)}
    </div>
    <div className="flex flex-wrap gap-x-4 tabular-nums">
      <span className={lengthOk?'text-slate-200':'text-red-300'}>
        {zh?'按深度允许的头下长度':'Length for depth limits'} · {lengthRange
          ? lengthRange.map(mm).join(' – ')+' mm'
          : zh?'无可行范围':'No feasible length'}
      </span>
      <span className={screw.reach<minReach-1e-9?'text-red-300':'text-slate-200'}>
        {zh?'手柄避障所需伸出':'Reach to clear handle'} ≥ {mm(minReach)} mm
      </span>
    </div>
    <p className="text-slate-400">{zh?'切换孔位查看竖直进刀路径。红色表示该孔存在冲突，手柄仅示意前段。':'Choose a hole to view vertical access. Red flags a conflict. Only the front of the handle is shown.'}</p>
  </section>;
}
