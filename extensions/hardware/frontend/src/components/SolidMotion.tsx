import {progress,type RemovalReport,type Drive,type Joint,type Motion,type MotionReport,type Plan} from '../solid';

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

function Drives({plan,zh,update,m}:{plan:Plan;zh:boolean;update:(m:Motion)=>void;m:Motion}){
  const drives=m.drives??[];
  if(m.joint?.kind!=='hinge'&&!drives.length)return null;
  const used=[m.part,...drives.flatMap(d=>d.kind==='gear'?[d.part]:[d.rod,d.slider])];
  const free=plan.parts.filter(p=>!p.mate&&!used.includes(p.name));
  const set=(next:Drive[])=>update({...m,drives:next.length?next:undefined});
  const add='rounded px-2 py-1 bg-slate-700 disabled:opacity-40';
  return <section className="space-y-2 rounded bg-slate-900 p-2">
    <strong>{zh?'从动机构':'Driven mechanisms'}</strong>
    {drives.map((d,i)=>{
      const edit=(next:Drive)=>set(drives.map((old,j)=>j===i?next:old));
      const selector=(label:string,value:string,change:(name:string)=>void)=>
        <label className="flex-1">{label}<select className={field} value={value} onChange={e=>change(e.target.value)}>
          <option>{value}</option>{free.map(p=><option key={p.name}>{p.name}</option>)}
        </select></label>;
      const gear=d.kind==='gear';
      const vector=gear?d.pivot:d.direction;
      return <div className="space-y-1 border-l-2 border-teal-600 pl-2" key={i}>
        <div className="flex justify-between items-center">
          <strong>{gear?(zh?'外啮合齿轮比':'External gear ratio'):(zh?'对心曲柄滑块':'Inline slider-crank')}</strong>
          <button className={add} onClick={()=>set(drives.filter((_,j)=>j!==i))}>{zh?'移除联动':'Remove drive'}</button>
        </div>
        {gear?<>{selector(zh?'从动件':'Follower',d.part,part=>edit({...d,part}))}
          <div className="flex gap-2">{d.teeth.map((t,j)=><Numeric key={j} label={(zh?['主动齿数','从动齿数']:['Driver teeth','Follower teeth'])[j]} value={t}
            change={v=>{const teeth:Drive['limits']=[...d.teeth];teeth[j]=v;edit({...d,teeth})}}/>)}</div>
          {d.teeth.every(n=>n>0)&&<p className="text-teal-300">{zh?'从动总转角':'Driven sweep'} {+(-m.angle*d.teeth[0]/d.teeth[1]).toFixed(4)}°</p>}
        </>:<>
          <div className="flex gap-2">{selector(zh?'连杆':'Rod',d.rod,rod=>edit({...d,rod}))}
            {selector(zh?'滑块':'Slider',d.slider,slider=>edit({...d,slider}))}</div>
          <div className="flex gap-2">
            <Numeric label={zh?'曲柄半径 mm':'Crank radius mm'} value={d.radius} change={radius=>edit({...d,radius})}/>
            <Numeric label={zh?'连杆孔距 mm':'Rod length mm'} value={d.length} change={length=>edit({...d,length})}/>
          </div>
          <p className="text-slate-300">{zh?'从完全伸出位置起算，导向垂直于转轴。回缩为负。':'Start fully extended, slide perpendicular to the axis. Retraction is negative.'}</p>
        </>}
        <div className="flex gap-2 items-end">
          <span className="w-1/4">{gear?(zh?'从动轴上点 mm':'Driven pivot mm'):(zh?'伸出方向':'Slide direction')}</span>
          {vector.map((v,j)=><Numeric key={j} label={'XYZ'[j]} value={v} change={n=>{
            const next:Motion['axis']=[...vector];next[j]=n;
            edit(gear?{...d,pivot:next}:{...d,direction:next});
          }}/>)}
        </div>
        <div className="flex gap-2">{d.limits.map((v,j)=><Numeric key={j} label={(zh?['从动下限','从动上限']:['Driven min','Driven max'])[j]+(gear?' °':' mm')} value={v}
          change={n=>{const limits:Drive['limits']=[...d.limits];limits[j]=n;edit({...d,limits})}}/>)}</div>
      </div>;
    })}
    <div className="flex gap-2">
      <button className={add} disabled={!free.length} onClick={()=>set([...drives,{kind:'gear',part:free[0].name,
        pivot:free[0].parent?[0,0,0]:[...free[0].at!] as Motion['pivot'],teeth:[20,40],limits:[-180,180]}])}>{zh?'+ 齿轮比':'+ Gear ratio'}</button>
      <button className={add} disabled={free.length<2} onClick={()=>set([...drives,{kind:'crank',rod:free[0].name,slider:free[1].name,
        radius:10,length:24,direction:[1,0,0],limits:[-20,0]}])}>{zh?'+ 曲柄滑块':'+ Slider-crank'}</button>
    </div>
    {!!drives.length&&<p className="text-amber-300">{zh?'使用独立零件组，按给定参数运动。请核对初始孔位、转轴和限位。更改参数不会修改实体尺寸或验证啮合。':'Use independent groups. Check initial holes, axes and limits. Drive parameters control motion only. Verify geometry and tooth engagement separately.'}</p>}
  </section>;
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
        <select disabled={!!m.drives?.length} className={field} value={joint?.kind??''} onChange={e=>{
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
      <Drives {...{plan,m,update,zh}}/>
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={!!m.adaptive} onChange={e=>update({...m,adaptive:e.target.checked})}/>
        {zh?'自适应扫掠检查':'Adaptive sweep'}
      </label>
      <p className="text-slate-400">{m.adaptive?
        (zh?'在间隙不足以排除碰撞的区间加测。最多检查 240 对次，未核实区间会阻止另存。':'Refine uncertain intervals within 240 pair checks. Unresolved intervals block saving.'):
        (zh?'仅检查指定采样点，点间可能碰撞。':'Only sampled poses are checked. Collisions between samples are possible.')}</p>
      <p className="text-slate-400">{zh?'世界坐标系，按进度先转动再平移。需有另一运动组、固定件、线缆或联查 PCB。':'World coordinates. Rotate then translate in proportion to progress. Include another group, a fixed part, cable or PCB.'}</p>
    </>}
  </details>;
}

export function RemovalPlan({plan,zh,write}:Props){
  const steps=plan.removal??[];
  const next=plan.parts.find(p=>!steps.some(s=>s.part===p.name));
  const set=(removal:typeof steps)=>write({...plan,removal:removal.length?removal:undefined});
  const button='rounded px-2 py-1 bg-slate-700 disabled:opacity-40';
  return <details className="rounded border border-slate-700 p-2 space-y-2">
    <summary className="cursor-pointer font-semibold">{zh?'拆卸顺序与装配路径':'Removal and insertion paths'} · {steps.length}</summary>
    <p className="text-slate-300">{zh?'从初始位姿沿世界坐标轴逐件移出，子件留在原位。保留一个固定件、线缆或联查 PCB。遇到阻挡或无法确认的区间即停止。':'Extract one part at a time from the initial pose along a world axis. Children stay put. Keep a base, fixed cable or linked PCB. Stop on blocked or unresolved paths.'}</p>
    {steps.map((step,i)=><div key={i} className="flex items-center gap-2">
      {i+1}
      <select className={field} aria-label={(zh?'移出零件 ':'Remove part ')+(i+1)} value={step.part} onChange={e=>set(steps.map((s,j)=>i===j?{...s,part:e.target.value}:s))}>
        <option>{step.part}</option>{plan.parts.filter(p=>!steps.some(s=>s.part===p.name)).map(p=><option key={p.name}>{p.name}</option>)}
      </select>
      <select className={field+' max-w-20'} aria-label={(zh?'移出方向 ':'Direction ')+(i+1)} value={step.direction} onChange={e=>set(steps.map((s,j)=>i===j?{...s,direction:e.target.value}:s))}>
        {['+X','-X','+Y','-Y','+Z','-Z'].map(d=><option key={d}>{d}</option>)}
      </select>
      <button className={button} disabled={!i} aria-label={(zh?'上移 ':'Move up ')+step.part} onClick={()=>{
        const order=[...steps];[order[i-1],order[i]]=[order[i],order[i-1]];set(order);
      }}>↑</button>
      <button className={button} aria-label={(zh?'删除步骤 ':'Delete step ')+(i+1)} onClick={()=>set(steps.filter((_,j)=>i!==j))}>×</button>
    </div>)}
    <button className={button} disabled={!next} onClick={()=>next&&set([...steps,{part:next.name,direction:'+Z'}])}>{zh?'+ 拆卸步骤':'+ Removal step'}</button>
  </details>;
}

export function RemovalReview({report,selected,select,zh,hasMotion}:{report:RemovalReport;selected:number;select:(i:number)=>void;zh:boolean;hasMotion:boolean}){
  const button='rounded border border-slate-700 px-2 py-1 aria-pressed:bg-teal-900';
  return <div className="space-y-1 rounded bg-slate-950 text-slate-100 p-2">
    <strong>{zh?'拆卸路径':'Removal paths'} · {report.checks}/240 {zh?'对次':'pair checks'}</strong>
    <div className="flex gap-1 flex-wrap">
      {hasMotion&&<button className={button} aria-pressed={selected<0} onClick={()=>select(-1)}>{zh?'工作运动':'Operating motion'}</button>}
      {report.steps.map((s,i)=><button key={i} className={button+(s.sweep?.status==='clear'?' text-teal-200':' text-rose-300')}
        aria-pressed={selected===i} onClick={()=>select(i)}>{i+1} · {s.spec.part} {s.direction} {+s.distance.toFixed(3)} mm · {s.sweep?.status==='clear'?(zh?'通过':'Clear'):s.sweep?.status==='blocked'?(zh?'阻挡':'Blocked'):(zh?'未核实':'Unresolved')}</button>)}
    </div>
    {report.insertion.length>0?<p>{zh?'逆向装入顺序':'Reverse insertion order'} · {report.insertion.join(' → ')}</p>:
      <p className="text-rose-300">{zh?'未完成拆卸，后续跳过':'Incomplete removal. Skipped steps'} · {report.skipped}</p>}
    <p className="text-slate-400">{zh?'仅检查直线移出空间。请另行核对紧固件、工具和线缆。':'Straight paths only. Check fasteners, tools and cables separately.'}</p>
  </div>;
}

export function MotionReview({motion:m,zh,index,choose}:{motion:MotionReport;zh:boolean;index:number;choose:(i:number)=>void}){
  const f=m.frames[index]??m.frames[0];
  const sweep=m.sweep;
  const displacement=(i:number)=>!m.spec.angle
    ? +(Math.hypot(...m.spec.travel)*progress(m,i)).toFixed(3)+' mm'
    : +m.frames[i].angle.toFixed(3)+'°';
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
      title={percent(progress(m,row.step))+' · '+displacement(row.step)+' · '+row.status}
      aria-label={(zh?'采样点 ':'Sample ')+row.step} aria-pressed={row===f} onClick={()=>choose(row.step)}/>)}</div>
    <input className="w-full accent-teal-400" type="range" aria-label={zh?'运动进度':'Motion progress'} min={0} max={m.frames.length-1}
      value={f.step} onChange={e=>choose(+e.target.value)}/>
    <p>{percent(progress(m,f.step))} · {displacement(f.step)} · {f.pair.join(' / ')} · {zh?'异常对数':'Failed pairs'} {f.violations}</p>
    {f.outputs?.map(o=><div key={o.part} className="flex justify-between gap-2 flex-wrap text-teal-200">
      <strong>{o.part} · {+o.angle.toFixed(3)}°</strong>
      <span>ΔXYZ [{o.travel.map(v=>+v.toFixed(3)).join(', ')}] mm</span>
    </div>)}
    <p className={f.violations?'text-rose-300':'text-teal-300'}>{zh?'间隙 / 下限':'Gap / min'} {+f.gap.toFixed(5)} / {+f.minimum.toFixed(5)} mm · {zh?'重叠':'Overlap'} {+f.overlap.toFixed(5)} mm³</p>
    {m.removed && m.removed.length>0 && <p>{zh?'已移出':'Already removed'} · {m.removed.join(', ')}</p>}
    <p className="text-amber-300">{!sweep && (zh?'采样间仍可能干涉。':'Collisions between samples remain possible. ')}{zh?'按采样序号查看每处最严重的一对。快照和另存文件保留初始位置。':'Slider follows sample indices. Each pose shows its worst pair. Snapshots and files keep the initial pose.'}</p>
  </div>;
}
