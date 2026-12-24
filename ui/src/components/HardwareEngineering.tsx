import {useState} from 'react';

const field='min-w-0 w-full rounded bg-slate-950 border border-slate-700 px-2 py-1.5';
const button='rounded bg-teal-800 p-1.5 enabled:hover:bg-teal-700 enabled:cursor-pointer disabled:opacity-50';
export type Wave={name:string;factor:number;time:number[];volts:number[]};

export function WavePlot({waves,zh}:{waves:Wave[];zh:boolean}){
  const [index,setIndex]=useState(Math.max(0,waves.findIndex(w=>w.name==="V(2)")));
  const [cursor,setCursor]=useState(0);
  const {time,volts}=waves[index]??waves[0];
  const min=Math.min(...volts),max=Math.max(...volts),end=time[time.length-1];
  const x=(i:number)=>14+292*time[i]/end;
  const y=(i:number)=>max===min?71:124-106*(volts[i]-min)/(max-min);
  const i=Math.min(cursor,time.length-1);
  return <div className="rounded-lg border border-slate-700 bg-slate-950 p-2 space-y-1">
    <select className={field} value={index} onChange={e=>setIndex(Number(e.target.value))}>
      {waves.map((w,i)=><option key={i} value={i}>{w.name} · ×{w.factor}</option>)}
    </select>
    <svg viewBox="0 0 320 144" className="w-full" role="img" aria-label={zh?'节点电压随时间变化':'Node voltage versus time'}>
      {[18,71,124].map(v=><path key={v} stroke="#334155" d={'M14 '+v+' H306'}/>)}
      <polyline points={time.map((_,i)=>x(i)+','+y(i)).join(' ')} fill="none" stroke="#2dd4bf" strokeWidth="1.7"/>
      <path stroke="#facc15" strokeDasharray="3 3" d={'M'+x(i)+' 16 V128'}/>
      <circle fill="#facc15" cx={x(i)} cy={y(i)} r="3"/>
      <g fill="#cbd5e1" fontSize="10">
        <text x="14" y="12">{max.toPrecision(4)} V</text>
        <text x="14" y="138">{min.toPrecision(4)} V</text>
        <text x="306" y="138" textAnchor="end">{(end*1e3).toPrecision(4)} ms</text>
      </g>
    </svg>
    <input className="w-full accent-teal-400" aria-label={zh?'采样点':'Sample'} type="range" min="0" max={time.length-1} value={i} onChange={e=>setCursor(Number(e.target.value))}/>
    <p className="font-mono text-teal-200">{(time[i]*1e3).toPrecision(5)} ms · {volts[i].toPrecision(6)} V</p>
  </div>
}

type RoutePreview={rows:string[][];ready:boolean;project?:string;proposal?:string};
export function RouteEditor({rows,zh,query,finish,onSave}:{
  rows:string[][];zh:boolean;query:(plan:object)=>Promise<RoutePreview>;finish:(id:string,approve:boolean)=>Promise<unknown>;onSave:(file:string)=>void
}){
  const [filter,search]=useState('');
  const [selected,choose]=useState('');
  const [width,resize]=useState('');
  const [extra,tune]=useState('0');
  const [bends,setBends]=useState(1);
  const [points,edit]=useState('[]');
  const [busy,wait]=useState(false);
  const [error,fail]=useState('');
  const [report,show]=useState<RoutePreview>();
  const matches=rows.filter(r=>r.join(' ').toLowerCase().includes(filter.toLowerCase()));
  const reset=()=>{if(report?.proposal)void finish(report.proposal,false).catch(()=>{});show(undefined);fail('')};
  async function run(save:boolean){
    wait(true);if(!save)reset();
    try{
      if(!width || !extra)throw Error(zh?'请填写线宽与增量':'Specify width and length change');
      if(save && report?.proposal && report.project){
        await finish(report.proposal,true);
        onSave(report.project);
      }else show(await query({uuid:selected,width:Number(width),extra:Number(extra),bends:Number(extra)?bends:1,viaPoints:JSON.parse(points)}));
    }catch(e){fail(String(e))}finally{wait(false)}
  }
  return <fieldset disabled={busy} className="space-y-2 min-w-0">
    <p className="text-slate-400">{zh?'选择一段走线，保留两端与铜层。水平或垂直线可用 45° 绕线增加长度，正负号决定绕行方向。':'Keep endpoints and layer. Use a signed detour length for a 45° bend on a horizontal or vertical trace.'}</p>
    <input type="search" className={field} value={filter} placeholder={zh?'搜索网络、图层或坐标':'Net, layer or coordinate'} onChange={e=>{search(e.target.value);choose('');reset()}}/>
    <select className={field} value={selected} onChange={e=>{choose(e.target.value);reset();resize(matches.find(r=>r[2]===e.target.value)?.[3]??'');tune('0');setBends(1);edit('[]')}}>
      <option value="">{zh?'选择线段':'Select trace'} · {matches.length}</option>
      {matches.slice(0,500).map(([net,layer,id,,a,b])=><option value={id} key={id}>{net} · {layer} · {a} → {b}</option>)}
    </select>
    {matches.length>500 && <p>{zh?'显示前 500 项，请缩小范围。':'Showing the first 500. Narrow the search.'}</p>}
    {selected && <>
      <div className="grid grid-cols-2 gap-2">
        <label>{zh?'线宽':'Width'} · mm<input className={field} value={width} type="number" step="0.01" onChange={e=>{resize(e.target.value);reset()}}/></label>
        <label>{zh?'绕线增量':'Detour'} · mm<input className={field} value={extra} type="number" step="0.1" onChange={e=>{tune(e.target.value);reset()}}/></label>
      </div>
      {Number(extra)!==0 && <label className="block">{zh?'蛇形绕线折数':'Meander bends'}
        <select className={field} value={bends} onChange={e=>{setBends(Number(e.target.value));reset()}}>
          {[1,2,3,4,5,6,7,8].map(n=><option key={n}>{n}</option>)}
        </select></label>}
      <label className="block">{zh?'自选拐点，增量需为 0':'Waypoints with zero detour'} · [[x,y], …]
        <input className={field} value={points} onChange={e=>{edit(e.target.value);reset()}}/></label>
      <button className={button} onClick={()=>run(false)}>{zh?'预检改线':'Check route'}</button>
      {report?.rows.map((row,i)=><p className={'break-all '+(i?'text-amber-300':'text-teal-200')} key={i}>{row.join(' · ')}</p>)}
      {report?.ready && report.proposal && <button className={button} onClick={()=>run(true)}>{zh?'DRC 已通过，批准另存 KiCad 10.99 草稿':'DRC clear · Approve KiCad 10.99 draft'}</button>}
    </>}
    {busy && <p>{zh?'正在检查…':'Checking…'}</p>}
    {error && <p role="alert" className="text-amber-300 break-words">{error}</p>}
  </fieldset>
}
