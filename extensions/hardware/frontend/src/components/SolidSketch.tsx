import {useState, useId, type PointerEvent} from 'react';
import {corners,edgeAngle,setCorner,editVertex,movePoint,profile,setDimension,type Mate,type Piece,type Plan,type Profile,type XY} from '../solid';

const field='rounded border border-slate-700 bg-slate-950 text-slate-100 min-w-0 w-full p-1.5';
const btn='rounded border border-slate-700 px-2 py-1 hover:border-teal-400 disabled:opacity-40 cursor-pointer';
const fmt=(n:number)=>Number(n.toFixed(5));
type Props={plan:Plan; write:(v:Plan)=>void; zh:boolean};

function NumberField({value,label,change}:{value:number;label:string;change:(v:number)=>void}) {
  return <label className="min-w-0 flex-1 text-slate-300">{label}
    <input className={field} key={value} type="number" step="any" defaultValue={fmt(value)} onBlur={e=>{
      const n=e.target.valueAsNumber;
      if(Number.isFinite(n)&&n!==fmt(value))change(n);
      e.target.value=String(fmt(value));
    }}/></label>;
}

export function SolidSketch({plan,write,zh}:Props) {
  const [choice,choose]=useState('');
  const profiles=plan.parts.flatMap((part,p)=>part.features.flatMap((f,i)=>profile(f)&&!f.suppressed?
    [{id:p+'-'+i,part,f,i}]:[]));
  const active=profiles.find(x=>x.id===choice)??profiles[0];
  if(!active)return null;
  const linked=Object.keys(active.f.formulas??{}).some(k=>k.startsWith('points.'));
  return <div className="space-y-2 rounded-lg bg-slate-950 p-2 border border-slate-700">
    <div className="flex gap-2 items-center">
      <strong className="shrink-0 text-teal-300">{zh?'草图 · mm':'Sketch · mm'}</strong>
      <select aria-label={zh?'选择草图':'Select sketch'} className={field} value={active.id} onChange={e=>choose(e.target.value)}>
        {profiles.map(({id,part,f,i})=><option key={id} value={id}>{part.name} · #{i+1} · {f.kind==='extrude'?(zh?'拉伸 XY':'Extrude XY'):(zh?'旋转 RZ':'Revolve RZ')}</option>)}
      </select>
    </div>
    {linked&&<p className="text-teal-300">{zh?'顶点由公式控制，请在全局参数中修改。':'Edit formula-driven points under Parameters.'}</p>}
    <fieldset disabled={linked} className="space-y-2 border-0 p-0 min-w-0">
      <Canvas key={active.id+active.f.kind+linked} f={active.f} zh={zh} commit={f=>{active.part.features[active.i]=f;write(plan)}}/>
    </fieldset>
  </div>;
}

function Canvas({f,zh,commit}:{f:Profile; zh:boolean; commit:(v:Profile)=>void}) {
  const grid=useId().replace(/:/g,'');
  const [vertex,pick]=useState(0);
  const [step,snap]=useState(0.5);
  const [drag,draw]=useState<{index:number;draft?:Profile}>();
  const [error,warn]=useState(false);
  const lathe=f.kind==='revolve';
  const labels=lathe?['R','Z']:['X','Y'];
  const n=f.points.length;
  const i=Math.min(vertex,n-1),j=(i+1)%n;
  const [x,y]=f.points[i];
  const d=f.dimensions?.find(item=>item.edge===i+1);
  const xs=f.points.map(p=>p[0]),ys=f.points.map(p=>p[1]);
  const left=Math.min(...xs),right=Math.max(...xs),top=Math.max(...ys),bottom=Math.min(...ys);
  const scale=Math.min(318/Math.max(.1,right-left),158/Math.max(.1,top-bottom));
  const ox=200-(right+left)/2*scale,oy=113+(top+bottom)/2*scale;
  const screen=([x,y]:XY)=>[ox+x*scale,oy-y*scale];
  const draft=drag?.draft??f;
  const pts=draft.points.map(screen);
  const arcs=corners(draft);
  const outline=arcs && arcs.map(({start,end,radius,ccw},k)=>
    (k?'L':'M')+screen(start)+(radius?'A'+radius*scale+' '+radius*scale+' 0 0 '+(ccw?0:1)+' '+screen(end):'')).join(' ')+'Z';
  const angle=d?.angle??edgeAngle(f,i);
  const [u,v]=pts[i], [s,t]=pts[j];
  const pitch=step*scale*Math.max(1,Math.ceil(12/(step*scale)));
  function apply(next?:Profile){
    warn(!next);
    if(next)commit(next);
  }
  function pointer(e:PointerEvent<SVGSVGElement>,finish:boolean) {
    if(!drag)return;
    const matrix=e.currentTarget.getScreenCTM();
    if(!matrix)return;
    if(!finish) {
      const pt=new DOMPoint(e.clientX,e.clientY).matrixTransform(matrix.inverse());
      const round=(v:number)=>Number((Math.round(v/step)*step).toFixed(5));
      draw({index:drag.index,draft:movePoint(f,drag.index,[round((pt.x-ox)/scale),round((oy-pt.y)/scale)])});
    }else{
      if(drag.draft)apply(drag.draft);
      draw(undefined);
    }
  }
  function resize(add:boolean) {
    const next=editVertex(f,i,add);
    if(next)pick(add?i+1:Math.max(0,i-1));
    apply(next);
  }
  return <>
    <svg className="w-full select-none touch-none rounded" viewBox="0 0 400 226" aria-label={zh?'草图轮廓':'Sketch outline'}
      onPointerMove={e=>pointer(e,false)} onPointerUp={e=>pointer(e,true)} onPointerCancel={()=>draw(undefined)}>
      <defs><pattern id={grid} patternUnits="userSpaceOnUse" x={ox} y={oy} width={pitch} height={pitch}>
        <path d={'M'+pitch+' 0H0V'+pitch} stroke="#203145" fill="none"/></pattern></defs>
      <rect width="400" height="226" fill={'url(#'+grid+')'}/>
      <path d={'M0 '+oy+'H400M'+ox+' 0V226'} stroke="#526782" strokeDasharray="4 3"/>
      <polygon points={pts.join(' ')} fill="none" stroke={arcs?'#64748b':'#f43f5e'} strokeDasharray="3 3"/>
      {arcs && <>
        <path d={outline} fill="#14b8a626" stroke="#5eead4" strokeWidth="1.7"/>
        <path d={'M'+screen(arcs[i].end)+'L'+screen(arcs[j].start)} stroke="#fbbf24" strokeWidth="3"/>
        {arcs[i].radius>0 && [arcs[i].start,arcs[i].end].map((p,k)=>
          <circle key={k} cx={screen(p)[0]} cy={screen(p)[1]} r="3" fill="#fbbf24"/>)}
      </>}
      <g fill="#cbd5e1" fontSize="12" textAnchor="middle">
        <text x="200" y="15">{labels[0]} · {fmt(right-left)} mm</text>
        <text transform="translate(13 113) rotate(-90)">{labels[1]} · {fmt(top-bottom)} mm</text>
        <text x="200" y="221" fill="#fcd34d">P{i+1} → P{j+1} · {fmt(Math.hypot(s-u,t-v)/scale)} mm</text>
      </g>
      {pts.map(([a,b],idx)=><g key={idx}>
        <circle cx={a} cy={b} r={idx===i?6:4} fill={idx===i?'#fbbf24':'#0f172a'} stroke={idx===i?'#fef3c7':'#5eead4'} strokeWidth="2"/>
        <circle cx={a} cy={b} r="10" fill="transparent" className="cursor-grab" aria-label={'P'+(idx+1)}
          onPointerDown={e=>{
            if(!e.isPrimary||e.currentTarget.closest('fieldset:disabled'))return;
            e.currentTarget.setPointerCapture(e.pointerId);pick(idx);warn(false);draw({index:idx});
          }}/>
      </g>)}
    </svg>
    <div className="flex gap-2 items-end">
      <label className="w-16">{zh?'顶点':'Vertex'}<select aria-label={zh?'顶点':'Vertex'} className={field} value={i} onChange={e=>{pick(+e.target.value);warn(false)}}>
        {pts.map((_,k)=><option value={k} key={k}>P{k+1}</option>)}</select></label>
      <NumberField label={labels[0]} value={x} change={a=>apply(movePoint(f,i,[a,y]))}/>
      <NumberField label={labels[1]} value={y} change={b=>apply(movePoint(f,i,[x,b]))}/>
      <label className="w-16">{zh?'吸附':'Snap'}<select className={field} value={step} onChange={e=>snap(+e.target.value)}>
        {[.01,.1,.5,1,5].map(s=><option key={s}>{s}</option>)}</select></label>
    </div>
    <div className="flex flex-wrap items-center gap-1">
      <button className={btn} disabled={!editVertex(f,i,true)} onClick={()=>resize(true)}>{zh?'插入中点':'Insert midpoint'}</button>
      <button className={btn} disabled={!editVertex(f,i,false)} onClick={()=>resize(false)}>{zh?'删除顶点':'Delete point'}</button>
      <button className={btn} onClick={()=>apply(setDimension(f,i,'dy',0))}>{zh?'水平':'Horizontal'}</button>
      <button className={btn} onClick={()=>apply(setDimension(f,i,'dx',0))}>{zh?'垂直':'Vertical'}</button>
    </div>
    <div className="flex items-end gap-2">
      {(['dx','dy'] as const).map((key,k)=>{
        const delta=f.points[j][k]-f.points[i][k];
        return <div key={key} className="flex-1 min-w-0 flex items-end gap-1">
          <NumberField label={'Δ'+labels[k]} value={d?.[key]??delta} change={v=>apply(setDimension(f,i,key,v))}/>
          <button className={btn+' mb-0.5 '+(d?.[key]!==undefined?'text-teal-300 bg-teal-950':'')}
            aria-pressed={d?.[key]!==undefined} aria-label={'Δ'+labels[k]+' '+(zh?'锁定':'lock')}
            onClick={()=>apply(setDimension(f,i,key,d?.[key]===undefined?delta:undefined))}>
            {d?.[key]!==undefined?(zh?'解锁':'Free'):(zh?'锁定':'Lock')}</button>
        </div>})}
      {!lathe && !f.formulas?.height && Number.isFinite(f.height) && <NumberField label={zh?'拉伸高度':'Height'} value={f.height!} change={height=>apply({...f,height})}/>}
    </div>
    <div className="flex items-end gap-2">
      <NumberField label={zh?'相切半径 mm':'Tangent radius mm'} value={d?.radius??0} change={r=>apply(setCorner(f,i,'radius',r||undefined))}/>
      <NumberField label={zh?'边方向 °':'Edge angle °'} value={angle} change={a=>apply(setCorner(f,i,'angle',a))}/>
      <button className={btn+' mb-0.5'} aria-pressed={d?.angle!==undefined}
        onClick={()=>apply(setCorner(f,i,'angle',d?.angle===undefined?angle:undefined))}>
        {d?.angle===undefined?(zh?'锁定角度':'Lock angle'):(zh?'解除角度':'Free angle')}</button>
    </div>
    <p className="text-slate-400">{zh?'半径作用于选中顶点，填 0 取消。尺寸按未修剪的边计算。角度从水平正向逆时针计，锁定后拖动会平移整条边。':'Radius rounds this vertex. Set 0 to remove. Dimensions use untrimmed edges. Angles run CCW from the positive horizontal axis. Locked edges move together.'}</p>
    {!arcs && <p className="text-rose-300">{zh?'请检查圆角半径和边长':'Check radii and edge lengths'}</p>}
    <p className="text-slate-400">{zh?'拖动顶点或输入坐标。修改 Δ 会锁定从选中点到下一点的有向尺寸。增删前先解锁相邻边。':'Drag or type coordinates. Editing Δ locks the signed dimension to the next vertex. Unlock adjacent edges before altering them.'}</p>
    {error && <p role="alert" className="text-amber-300">{zh?'约束冲突或坐标越界，请解锁相关尺寸并检查半径。':'Conflicting dimension or out of range. Check locks and radii.'}</p>}
  </>;
}

function axes(p:Piece) {
  return p.features.flatMap((f,i)=>!f.suppressed&&['cylinder','revolve','fastener'].includes(f.kind)?[i+1]:[]);
}

export function Mates({plan,write,zh}:Props) {
  return <>{plan.parts.map((p,i)=>{
    const parent=plan.parts.slice(0,i).find(a=>a.name===p.parent);
    if(!parent)return null;
    const m=p.mate;
    const a=axes(parent),b=axes(p);
    const contactAllowed=m && ['above','below'].includes(m.plane) && m.distance===0 && !plan.clearance;
    const change=(mate?:Mate)=>{
      const {at,turn,tilt,mate:old,...base}=p;
      plan.parts[i]=mate?{...base,mate}:{...base,at:[0,0,0],turn:0};
      write(plan);
    };
    return <div className="rounded border border-slate-700 p-2 space-y-2" key={i}>
      <div className="flex gap-2 justify-between items-center">
        <strong className="break-all">{parent.name} → {p.name}</strong>
        <button className={btn} disabled={!!Object.keys(p.formulas??{}).length} onClick={()=>change(m?undefined:{plane:'bottom',angle:p.turn??0,distance:0,axes:a.length&&b.length?[a[0],b[0]]:undefined})}>
          {m?(zh?'解除并归零':'Detach and reset'):(zh?'改用装配约束':'Use mate')}</button>
      </div>
      {!!Object.keys(p.formulas??{}).length&&<p className="text-amber-300">{zh?'切换定位方式前，请先解除零件原点的尺寸关联。':'Unlink origin dimensions before changing placement mode.'}</p>}
      {m && <>
        <select className={field} aria-label={zh?'同轴基准':'Axis references'} value={m.axes?.join('/')??''}
          onChange={e=>change({...m,axes:e.target.value?e.target.value.split('/').map(Number) as [number,number]:undefined})}>
          <option disabled={!!m.fit} value="">{zh?'对齐局部原点 X / Y':'Align local X / Y origins'}</option>
          {a.flatMap(x=>b.map(y=><option key={x+'/'+y} value={x+'/'+y}>{zh?'同轴':'Coaxial'} · {parent.name} #{x} ↔ {p.name} #{y}</option>))}
        </select>
        <div className="flex gap-2 items-end">
          <label className="w-1/3">{zh?'Z 基准':'Z bounds'}<select aria-label={zh?'Z 基准':'Z bounds'} className={field} value={m.plane} onChange={e=>change({...m,plane:e.target.value as Mate['plane']})}>
            {['bottom','top','above','below'].map((v,k)=><option key={v} value={v}>{(zh?['底对底','顶对顶','放在上方','放在下方']:['Bottoms','Tops','Above','Below'])[k]}</option>)}
          </select></label>
          <NumberField label={zh?'Z 距离 mm':'Z offset mm'} value={m.distance} change={distance=>change({...m,distance})}/>
          <NumberField label={zh?'绕 Z 角度 °':'Z angle °'} value={m.angle} change={angle=>change({...m,angle})}/>
        </div>
        <label className="flex gap-2 items-center">
          <input type="checkbox" checked={!!m.contact} disabled={!contactAllowed&&!m.contact} onChange={e=>change({...m,contact:e.target.checked})}/>
          {zh?'要求平面贴合':'Require face contact'}
        </label>
        {m.axes && <label className="flex items-center gap-2">
          <input type="checkbox" checked={!!m.fit} onChange={e=>change({...m,fit:e.target.checked?{bore:[0,0],shaft:[0,0],required:[0,0],source:''}:undefined})}/>
          {zh?'检查孔轴直径间隙':'Check diametral clearance'}
        </label>}
        {m.fit && <div className="space-y-1 p-2 bg-slate-950 rounded">
          <p className="text-slate-400">{zh?'输入成品直径极限与允许间隙，单位 mm。示例数据仅供测试。':'Enter finished diameter limits and acceptable clearance in mm. Example limits are for testing only.'}</p>
          {(['bore','shaft','required'] as const).map((key,j)=>{
            const fit=m.fit!;
            const title=(zh?['孔径','轴径','允许间隙']:['Bore','Shaft','Clearance'])[j];
            return <div className="flex gap-2" key={key}>{fit[key].map((v,k)=>
              <NumberField key={k} label={title+' '+(k?'max':'min')} value={v} change={n=>{
                const pair:[number,number]=[...fit[key]];
                pair[k]=n;change({...m,fit:{...fit,[key]:pair}});
              }}/>)}</div>;
          })}
          <label>{zh?'公差依据':'Limit source'}<input className={field} key={m.fit.source} defaultValue={m.fit.source} onBlur={e=>{
            if(e.target.value!==m.fit!.source)change({...m,fit:{...m.fit!,source:e.target.value}});
          }}/></label>
        </div>}
        {!contactAllowed && <p className={m.contact?'text-amber-300':'text-slate-400'}>{zh?'贴合要求选择上方或下方，Z 距离和全局最小间隙均为 0。':'Contact requires above or below, zero Z offset and zero minimum gap.'}</p>}
        <p className="text-slate-400">{zh?'按 STEP 包围盒定位，距离沿父件 +Z 计。贴合需核对实际间隙。':'Uses STEP bounds and signed parent Z. Check the measured gap for contact.'}</p>
      </>}
    </div>;
  })}</>;
}
