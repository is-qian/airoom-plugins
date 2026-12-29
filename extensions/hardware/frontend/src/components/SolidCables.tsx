import {extendRoute,removePoint,type Cable,type CableResult} from '../cables';
import type {Plan} from '../solid';

const field='rounded border border-slate-700 bg-slate-950 text-slate-100 p-1.5 min-w-0 w-full disabled:text-teal-300';
const button='rounded border border-slate-700 px-2 py-1 cursor-pointer hover:border-teal-400 disabled:opacity-40';
const fmt=(v:number)=>Number(v.toFixed(4));

export function CableEditor({plan,zh,write}:{plan:Plan;zh:boolean;write:(p:Plan)=>void}){
  const routes=plan.cables??[];
  const update=(list:Cable[])=>write({...plan,cables:list.length?list:undefined});
  const labels=zh?['外径','弯曲半径','最小半径','两端总预留','可用长度']:['Diameter','Bend radius','Min radius','Total allowance','Stock length'];
  return <details className="rounded border border-slate-700 p-2 space-y-2">
    <summary className="cursor-pointer font-semibold">{zh?'固定线缆布置':'Fixed cable routing'} · {routes.length}/4</summary>
    <p className="text-slate-300">{zh?'装配坐标，单位 mm。按顺序输入起点、折点和终点。弯曲半径按中心线计，请核对线材规格。':'Assembly coordinates in mm. Enter endpoints and corners in order. Check centerline bend limits against the cable specification.'}</p>
    {routes.map((c,i)=>{
      const name='Cable#'+(i+1);
      const set=(next:Cable)=>update(routes.map((prev,j)=>j===i?next:prev));
      function input(key:string,label:string,v:number|undefined,change:(n:number)=>void){
        const formula=c.formulas?.[key];
        return <input type="number" step="any" className={field} aria-label={name+' '+label}
          key={key+'-'+v} defaultValue={v??''} disabled={formula!==undefined} title={formula}
          placeholder={zh?'选填':'Optional'} onBlur={e=>{
            const n=e.target.valueAsNumber;
            if(key==='available'&&e.target.value===''&&!e.target.validity.badInput){if(v!==undefined)set({...c,available:undefined});return}
            if(Number.isFinite(n)&&v!==n)change(n);
            else e.target.value=String(v??'');
          }}/>;
      }
      return <div key={i} className="rounded bg-slate-950 p-2 space-y-2">
        <div className="flex items-center justify-between"><strong className="text-amber-300">{name}</strong>
          <button className={button} onClick={()=>update(routes.filter((_,j)=>j!==i))}>{zh?'移除线缆':'Remove cable'}</button></div>
        <div className="grid grid-cols-3 gap-2">
          {(['diameter','radius','minRadius','allowance','available'] as const).map((k,j)=>
            <label key={k}>{labels[j]}{input(k,labels[j],c[k],n=>set({...c,[k]:n}))}</label>)}
        </div>
        <div className="grid grid-cols-[auto_repeat(3,minmax(0,1fr))_auto] gap-1 items-center">
          <span/>{['X','Y','Z'].map(a=><span key={a}>{a}</span>)}<span/>
          {c.points.map((pt,j)=><div key={j} className="contents">
            <span>P{j+1}</span>
            {pt.map((v,k)=>input('points.'+j+'.'+k,'P'+(j+1)+' '+'XYZ'[k],v,n=>{
              const points=structuredClone(c.points);points[j][k]=n;set({...c,points});
            }))}
            <button className={button} aria-label={name+(zh?' 删除点 ':' Delete point ')+(j+1)} disabled={c.points.length<=2}
              onClick={()=>set(removePoint(c,j))}>×</button>
          </div>)}
        </div>
        <button className={button} disabled={c.points.length>=12} onClick={()=>set(extendRoute(c))}>{zh?'+ 路径点':'+ Waypoint'}</button>
      </div>;
    })}
    <button className={button} disabled={routes.length>=4} onClick={()=>update([...routes,{
      diameter:3,radius:6,minRadius:5,allowance:0,points:[[0,0,10+5*routes.length],[30,0,10+5*routes.length]]
    }])}>{zh?'+ 添加线缆':'+ Add cable'}</button>
    <p className="text-amber-300">{zh?'新线缆使用示例尺寸。固定路径参与运动和拆卸检查，预留线长不生成实体。':'New cables use example dimensions. Routes stay fixed during motion and removal. Allowance adds length only.'}</p>
  </details>;
}

export function CableReview({routes,zh}:{routes:CableResult[];zh:boolean}){
  return <section className="rounded border border-slate-700 bg-slate-950 p-2 space-y-2 tabular-nums">
    <strong>{zh?'固定线缆 · 下料长度 (mm)':'Fixed cables · cut lengths (mm)'}</strong>
    {routes.map(r=><div key={r.name} className="space-y-1">
      <div className="flex justify-between flex-wrap">
        <strong className="text-amber-300">{r.name} · Ø{fmt(r.diameter)}</strong>
        <strong>{zh?'所需':'Required'} {fmt(r.required)} mm</strong>
      </div>
      <p>{zh?'直段':'Straight'} {fmt(r.straight)} + {zh?'弧段':'Arcs'} {fmt(r.arcLength)} = {fmt(r.length)} · {zh?'另加预留':'Plus allowance'} {fmt(r.allowance)}</p>
      {!!r.bends.length&&<p className={r.issues.includes('bend_radius')?'text-rose-300':''}>
        {zh?'弯曲半径 / 下限':'Bend radius / min'} {fmt(r.radius)} / {fmt(r.minRadius)}
        {r.issues.includes('bend_radius')&&(zh?' · 半径不足':' · Bend too tight')}
        {' · '}{r.bends.map(b=>'P'+b.point+' '+fmt(b.angle)+'°').join(' · ')}
      </p>}
      {r.spare==null?<p className="text-amber-300">{zh?'未提供可用长度，未核实余量':'No stock length supplied. Surplus unknown.'}</p>:
        <p className={r.issues.includes('short_stock')?'text-rose-300':'text-teal-300'}>
          {zh?'可用':'Stock'} {fmt(r.available!)} · {r.issues.includes('short_stock')?(zh?'缺少':'Short by'):(zh?'剩余':'Spare')} {fmt(Math.abs(r.spare))} mm
        </p>}
    </div>)}
    <p className="text-slate-400">{zh?'线缆 STEP 单独导出。整机质量仅计装机段，预留部分、动态弯折和端子未建模。':'Separate cable STEP files. System mass uses installed lengths only. Excludes flex, terminals and spare length.'}</p>
  </section>;
}
