import type {Motion,MotionReport,Plan} from '../solid';

const field='rounded border border-slate-700 bg-slate-950 text-slate-100 p-1 min-w-0 w-full';
type Props={plan:Plan;write:(p:Plan)=>void;zh:boolean};
function Numeric({label,value,change}:{label:string;value:number;change:(n:number)=>void}){
  return <label className="min-w-0 flex-1">{label}
    <input type="number" step="any" className={field} key={value} defaultValue={value}
      onBlur={e=>{
        const n=e.target.valueAsNumber;
        if(Number.isFinite(n)&&n!==value)change(n);
        else e.target.value=String(value);
      }}/>
  </label>;
}

export function Placement({plan,zh,write}:Props){
  const free=plan.parts.filter(p=>!p.mate);
  const m=plan.motion;
  const update=(motion?:Motion)=>write({...plan,motion});
  return <details className="rounded border border-slate-700 p-2 space-y-2">
    <summary className="cursor-pointer font-semibold">{zh?'多轴定位与运动检查':'Orientation and motion'}{m?' · '+m.part:''}</summary>
    <p className="text-slate-400">{zh?'相对父件，先绕 X，再绕 Y，最后绕 Z。子件跟随。':'Relative to parent. Rotate about X, then Y, then Z. Children follow.'}</p>
    {free.map(p=><div key={p.name} className="flex items-end gap-2">
      <span className="w-1/3 break-all">{p.name}</span>
      {(['X','Y'] as const).map((axis,i)=><Numeric key={axis} label={axis+' °'} value={p.tilt?.[i]??0} change={v=>{
        const tilt:[number,number]=[...(p.tilt??[0,0])];
        tilt[i]=v;
        p.tilt=tilt;write(plan);
      }}/>)}
    </div>)}
    <label className="flex items-center gap-2">
      <input type="checkbox" checked={!!m} disabled={!free.length} onChange={e=>update(e.target.checked?
        {part:free[0].name,pivot:[0,0,0],axis:[0,0,1],angle:90,travel:[0,0,0],steps:12}:undefined)}/>
      {zh?'采样检查运动干涉':'Sample motion for collisions'}
    </label>
    {m && <>
      <label>{zh?'移动零件及其子件':'Moving part and descendants'}
        <select className={field} value={m.part} onChange={e=>update({...m,part:e.target.value})}>
          {free.map(p=><option key={p.name}>{p.name}</option>)}
        </select>
      </label>
      {(['pivot','axis','travel'] as const).map((key,k)=><div key={key} className="flex items-end gap-2">
        <span className="w-1/4">{(zh?['轴上点 mm','轴向量','平移 mm']:['Pivot mm','Axis','Travel mm'])[k]}</span>
        {m[key].map((v,i)=><Numeric key={i} label={'XYZ'[i]} value={v} change={n=>{
          const vec=[...m[key]];vec[i]=n;update({...m,[key]:vec});
        }}/>)}
      </div>)}
      <div className="flex gap-2">
        <Numeric label={zh?'总转角 °':'Sweep °'} value={m.angle} change={angle=>update({...m,angle})}/>
        <Numeric label={zh?'分段数 2–48':'Intervals 2–48'} value={m.steps} change={steps=>update({...m,steps})}/>
      </div>
      <p className="text-slate-400">{zh?'世界坐标系，按进度先转动再平移。需有固定件或联查 PCB。':'World coordinates. Rotate then translate in proportion to progress. Requires a fixed part or linked PCB.'}</p>
    </>}
  </details>;
}

export function MotionReview({motion:m,zh,index,choose}:{motion:MotionReport;zh:boolean;index:number;choose:(i:number)=>void}){
  const f=m.frames[index]??m.frames[0];
  return <div className="rounded bg-slate-950 text-slate-100 p-2 space-y-1">
    <strong className={m.failed?'text-rose-300':'text-teal-300'}>{zh?'运动检查':'Motion check'} · {m.spec.part} · {m.failed}/{m.frames.length} {zh?'处异常':'failed poses'}</strong>
    <div className="flex gap-0.5">{m.frames.map(row=><button key={row.step}
      className="flex-1 min-w-0 h-4 rounded-sm cursor-pointer border-0 p-0"
      style={{backgroundColor:row.violations?'#e34b65':'#117d78',outline:row===f?'2px solid white':undefined}}
      title={row.step+' · '+Number(row.angle.toFixed(3))+'° · '+row.status}
      aria-label={(zh?'采样点 ':'Sample ')+row.step} aria-pressed={row===f} onClick={()=>choose(row.step)}/>)}</div>
    <input className="w-full accent-teal-400" type="range" aria-label={zh?'运动进度':'Motion progress'} min={0} max={m.spec.steps}
      value={f.step} onChange={e=>choose(+e.target.value)}/>
    <p>{f.step}/{m.spec.steps} · {+f.angle.toFixed(3)}° · {f.pair.join(' / ')} · {zh?'异常对数':'Failed pairs'} {f.violations}</p>
    <p className={f.violations?'text-rose-300':'text-teal-300'}>{zh?'间隙 / 下限':'Gap / min'} {+f.gap.toFixed(5)} / {+f.minimum.toFixed(5)} mm · {zh?'重叠':'Overlap'} {+f.overlap.toFixed(5)} mm³</p>
    <p className="text-amber-300">{zh?'仅检查采样位置，显示每处最严重的一对。采样间仍可能干涉。交互 3D 随进度变化，快照和另存文件保留初始位置。':'Worst pair at each sample. Collisions between samples remain possible. Orbit 3D follows the slider. Snapshots and files keep the initial pose.'}</p>
  </div>;
}
