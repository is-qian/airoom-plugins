import {progress,type Joint,type Motion,type MotionReport,type Plan} from '../solid';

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
  const joint=m?.joint;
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
        {part:free[0].name,pivot:[0,0,0],axis:[0,0,1],angle:90,travel:[0,0,0],steps:12,adaptive:true}:undefined)}/>
      {zh?'检查运动干涉':'Check motion for collisions'}
    </label>
    {m && <>
      <label>{zh?'移动零件及其子件':'Moving part and descendants'}
        <select className={field} value={m.part} onChange={e=>update({...m,part:e.target.value})}>
          {free.map(p=><option key={p.name}>{p.name}</option>)}
        </select>
      </label>
      <label className="block">{zh?'运动约束':'Joint'}
        <select className={field} value={joint?.kind??''} onChange={e=>{
          const kind=e.target.value as Joint['kind']|'';
          const end=kind==='hinge'?m.angle:Math.hypot(...m.travel)*Math.sign(m.travel.reduce((sum,v,i)=>sum+v*m.axis[i],0));
          update({...m,joint:kind?{kind,limits:[Math.min(0,end),Math.max(0,end)]}:undefined});
        }}>
          <option value="">{zh?'自由运动':'Free motion'}</option>
          <option value="hinge">{zh?'铰链 / 旋转副':'Hinge / revolute'}</option>
          <option value="slider">{zh?'滑轨 / 移动副':'Slider / prismatic'}</option>
        </select>
      </label>
      {joint && <>
        <div className="flex gap-2">
          {joint.limits.map((v,i)=><Numeric key={i} label={(zh?['下限','上限']:['Lower limit','Upper limit'])[i]+(joint.kind==='hinge'?' °':' mm')} value={v} change={n=>{
            const limits:Joint['limits']=[...joint.limits];limits[i]=n;
            update({...m,joint:{...joint,limits}});
          }}/>)}
        </div>
        <p className="text-slate-400">{joint.kind==='hinge'?
          (zh?'绕轴旋转，平移必须为零。限位从初始角度 0° 起算。':'Rotate only. Set travel to zero. Limits are relative to the starting angle of 0°.'):
          (zh?'沿轴平移，转角必须为零。限位从初始位置起算，逆轴为负。':'Translate along the axis with zero rotation. Limits start at zero. Reverse travel is negative.')}</p>
      </>}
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
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={!!m.adaptive} onChange={e=>update({...m,adaptive:e.target.checked})}/>
        {zh?'自适应扫掠检查':'Adaptive sweep'}
      </label>
      <p className="text-slate-400">{m.adaptive?
        (zh?'在间隙不足以排除碰撞的区间加测。最多检查 240 对次，未核实区间会阻止另存。':'Refine uncertain intervals within 240 pair checks. Unresolved intervals block saving.'):
        (zh?'仅检查指定采样点，点间可能碰撞。':'Only sampled poses are checked. Collisions between samples are possible.')}</p>
      <p className="text-slate-400">{zh?'世界坐标系，按进度先转动再平移。需有固定件或联查 PCB。':'World coordinates. Rotate then translate in proportion to progress. Requires a fixed part or linked PCB.'}</p>
    </>}
  </details>;
}

export function MotionReview({motion:m,zh,index,choose}:{motion:MotionReport;zh:boolean;index:number;choose:(i:number)=>void}){
  const f=m.frames[index]??m.frames[0];
  const sweep=m.sweep;
  const percent=(t:number)=>+(100*t).toFixed(4)+'%';
  return <div className="rounded bg-slate-950 text-slate-100 p-2 space-y-1">
    <strong className={m.failed||sweep?.unresolved.length?'text-rose-300':'text-teal-300'}>{zh?'运动检查':'Motion check'} · {m.spec.part} · {m.failed}/{m.frames.length} {zh?'处异常':'failed poses'}</strong>
    {sweep && <div>
      <p>{zh?'自适应扫掠':'Adaptive sweep'} · {zh?'加测':'Added'} {sweep.added} · {zh?'实体对检查':'Pair checks'} {sweep.checks}/240</p>
      {sweep.marginBound!=null && <p className="text-teal-300">{zh?'全程间隙裕量下界':'Lower bound on clearance margin'} {sweep.marginBound.toFixed(5)} mm</p>}
      {!!sweep.unresolved.length && <details className="text-amber-300">
        <summary>{zh?'未核实区间':'Unresolved intervals'} · {sweep.unresolved.length}</summary>
        <div className="max-h-32 overflow-auto">{sweep.unresolved.map(r=><p key={r.start}>{percent(r.start)} – {percent(r.end)} · {r.reason==='budget'?(zh?'检查次数上限':'Check budget'):(zh?'细分深度上限':'Depth limit')}</p>)}</div>
      </details>}
    </div>}
    <div className="flex flex-wrap gap-0.5">{m.frames.map(row=><button key={row.step}
      className="flex-1 min-w-2 h-4 rounded-sm cursor-pointer border-0 p-0"
      style={{backgroundColor:row.violations?'#e34b65':'#117d78',outline:row===f?'2px solid white':undefined}}
      title={percent(progress(m,row.step))+' · '+Number(row.angle.toFixed(3))+'° · '+row.status}
      aria-label={(zh?'采样点 ':'Sample ')+row.step} aria-pressed={row===f} onClick={()=>choose(row.step)}/>)}</div>
    <input className="w-full accent-teal-400" type="range" aria-label={zh?'运动进度':'Motion progress'} min={0} max={m.frames.length-1}
      value={f.step} onChange={e=>choose(+e.target.value)}/>
    <p>{percent(progress(m,f.step))} · {+f.angle.toFixed(3)}° · {f.pair.join(' / ')} · {zh?'异常对数':'Failed pairs'} {f.violations}</p>
    <p className={f.violations?'text-rose-300':'text-teal-300'}>{zh?'间隙 / 下限':'Gap / min'} {+f.gap.toFixed(5)} / {+f.minimum.toFixed(5)} mm · {zh?'重叠':'Overlap'} {+f.overlap.toFixed(5)} mm³</p>
    <p className="text-amber-300">{!sweep && (zh?'采样间仍可能干涉。':'Collisions between samples remain possible. ')}{zh?'按采样序号查看每处最严重的一对。快照和另存文件保留初始位置。':'Slider follows sample indices. Each pose shows its worst pair. Snapshots and files keep the initial pose.'}</p>
  </div>;
}
