import {useState} from 'react';
import {addSearch,names} from '../boardOptimization';

type Point=[number,number];
export type BoardResults={
  placementGuide?:{routed:boolean; links:{pad:string;anchor:string;kind:'power'|'decap'|'clock';mm:number;net:string;opposite:boolean}[];plan?:object};
  stitch?:{verified:boolean;added:number;rows:{net:string;signal:Point;at?:Point;distance?:number;added:boolean}[]};
  search?:{winner?:number;viaCostMm:number;planned:number;trials:{variant?:{radii?:number[];order?:string[];maxOffset?:number;vias?:boolean};id:number;status:string;reason?:string;scoreMm?:number;lengthMm?:Record<string,number>;vias?:number;erc?:number;drc?:number;constraints?:number;failure?:{hint:string;net:string}}[]};
};
const btn='rounded border border-slate-700 hover:bg-slate-800 px-2 py-1.5 cursor-pointer disabled:opacity-50';
const field='block bg-slate-950 min-w-0 rounded p-1.5 w-full';
export function BoardOptimization({zh,text,prepare}:{zh:boolean;text:string;prepare:(plan:object)=>void}) {
  const [cost,set]=useState('');
  const [error,fail]=useState('');
  const [data,change]=useState(['','','','','','','']);
  const t=(a:string,b:string)=>zh?a:b;
  const [nets,reference,planes,...values]=data;
  const [size,drill,clearance,radius]=values.map(Number);
  const valid=names(nets).length && reference.trim() && new Set(names(planes)).size>=2 && size>drill && values.every(v=>Number(v)>0);
  const labels=zh?['信号网络','参考网络','同网参考层（至少两层）','外径 mm','钻径 mm','间距 mm','搜索半径 mm']:
    ['Signal nets','Reference net','Reference layers (2+)','Size mm','Drill mm','Clearance mm','Radius mm'];
  return <details className="rounded border border-slate-700 p-2">
    <summary className="cursor-pointer text-teal-200">{t('多方案布线与回流过孔','Routing alternatives and return vias')}</summary>
    <div className="mt-2 space-y-2">
      <p>{t('先填入局部优化、差分避障或原子布线计划。按整板直线总长加过孔代价选择通过检查的方案。','Prepare a local, pair detour or atomic route plan. Rank eligible boards by straight length plus via cost.')}</p>
      <label>{t('每个过孔折算线长 mm','Cost per via in mm')}<input className={field} value={cost} onChange={e=>set(e.target.value)}/></label>
      <button className={btn} onClick={()=>{try{fail('');prepare(addSearch(text,cost,zh))}catch(e){fail(String(e))}}}>{t('为当前计划加入多方案搜索','Add search to current plan')}</button>
      {error && <p role="alert" className="text-rose-300">{error}</p>}
      <p className="border-t pt-2 border-slate-700">{t('独立补孔计划。使用已填充的同网参考层，多个名称以逗号分隔。请补回原有约束。','Separate stitching plan. Use filled planes on the same net. Separate names with commas and restore all constraints.')}</p>
      <div className="grid grid-cols-2 gap-2">{labels.map((label,i)=><label key={i} className={i===2?'col-span-2':''}>{label}
        <input className={field} placeholder={['/SWDIO,PWM2','GND','In1.Cu,B.Cu'][i]} value={data[i]} onChange={e=>change(data.map((v,j)=>j===i?e.target.value:v))}/>
      </label>)}</div>
      <button className={btn} disabled={!valid} onClick={()=>prepare({stitch:{nets:names(nets),reference:reference.trim(),planes:names(planes),size,drill,clearance,radius}})}>{t('填入回流补孔计划','Prepare stitching plan')}</button>
    </div>
  </details>;
}

export function BoardResultsView({zh,result,prepare}:{zh:boolean;result:BoardResults;prepare?:(plan:object)=>void}) {
  const {placementGuide:g,stitch,search}=result;
  const t=(a:string,b:string)=>zh?a:b;
  const fmt=(v?:number)=>v==null?'—':+v.toFixed(3);
  const xy=(p:Point)=>p.map(fmt).join(', ');
  if(!g && !stitch && !search)return null;
  return <section className="space-y-2 rounded border border-slate-700 bg-slate-900 p-2 break-words">
    {g && <>
      <strong className="text-teal-200">{t('优先布局建议','Placement priorities')} · {g.links.length}</strong>
      <p className="text-slate-400">{t('按同网、同面优先和焊盘距离配对。请核实器件用途与目标距离。','Matches by net, side and pad distance. Confirm component roles and targets.')}</p>
      {g.links.map(l=><p key={l.pad}>{zh?{decap:'去耦',clock:'时钟',power:'电源'}[l.kind]:l.kind} · {l.pad} → {l.anchor} · {l.net} · {fmt(l.mm)} mm {l.opposite && t('异面','opposite side')}</p>)}
      {g.routed && <p className="text-amber-200">{t('已有走线、过孔或铜区，仅显示关联。','Tracks, vias or zones present. Suggestions only.')}</p>}
      {g.plan && prepare && <button className={btn} onClick={()=>prepare(g.plan!)}>{t('载入优先布局预演','Load priority placement dry run')}</button>}
    </>}
    {stitch && <>
      <strong>{t('回流过孔','Return vias')} · {t('新增','Added')} {stitch.added} · {stitch.verified?t('回读与规则检查通过','Readback and checks clean'):t('本次未通过完整复验','Full verification pending')}</strong>
      {stitch.rows.map((s,i)=><p key={i} className={s.at?'':'text-rose-300'}>{s.net} ({xy(s.signal)}) → {s.at?'('+xy(s.at)+') · '+fmt(s.distance)+' mm · '+(s.added?t('候选','candidate'):t('复用','reuse')):t('无可用位置','no location')}</p>)}
    </>}
    {search && <>
      <strong>{t('布线方案对比','Routing comparison')} · {search.trials.length}/{search.planned}</strong>
      <p className="text-slate-400">{t('评分为直线总长加每孔','Score uses trace length plus')} {search.viaCostMm} mm{t('，未通过的方案不评分。',' per via. Ineligible plans have no score.')}</p>
      {search.trials.map(r=><div key={r.id} className={'rounded border p-2 '+(r.id===search.winner?'border-teal-500 text-teal-200':'border-slate-700')}>
        <strong>#{r.id} · {fmt(r.scoreMm)} {r.scoreMm!=null?'mm':r.status} {r.id===search.winner && t(' · 首选',' · Best')}</strong>
        {r.variant && <p className="text-slate-300">
          {r.variant.radii && <>{t('移动半径','Move radius')} {r.variant.radii.map(fmt).join(', ')} mm</>}
          {r.variant.maxOffset!=null && <>{t('最大偏移','Max offset')} {fmt(r.variant.maxOffset)} mm</>}
          {r.variant.order?.join(' → ')}
          {r.variant.vias!=null && (r.variant.vias?t(' · 允许换层',' · Vias allowed'):t(' · 不新增过孔',' · No new vias'))}
        </p>}
        {r.lengthMm && <p>{Object.entries(r.lengthMm).map(([k,v])=>k+' '+fmt(v)+' mm').join(' · ')} · {t('过孔','Vias')} {r.vias} · ERC {r.erc} · DRC {r.drc} · {t('约束异常','Constraint issues')} {r.constraints}</p>}
        {r.failure && <p>{r.failure.net} · {r.failure.hint}</p>}{r.reason && <p>{r.reason}</p>}
      </div>)}
    </>}
  </section>;
}
