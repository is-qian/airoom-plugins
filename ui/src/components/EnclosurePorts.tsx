import {useState} from 'react';
import {linkPort,portCandidates,suggestPort,type Plan,type Port,type Review} from '../enclosure';

const field='min-w-0 w-full rounded border border-slate-700 bg-slate-950 px-1.5 py-1 text-slate-100';
const button='rounded border border-slate-600 px-2 py-1 cursor-pointer hover:border-teal-400';
const mm=(v:number)=>Number(v.toFixed(3)).toString();

type Props = {
  board:Review['board']; plan:Plan; zh:boolean; links?:Review['links'];
  change:(patch:Partial<Plan>)=>void; faces:Record<Port['face'],string>;
};

export function EnclosurePorts({board,plan,zh,links,change,faces}:Props) {
  const [selected,select]=useState('');
  const candidates=portCandidates(board,plan);
  const part=candidates.find(p=>p.reference===selected)??candidates[0];
  const ports=plan.ports??[];
  const suggestion=part && suggestPort(board,part);
  const patch=part && linkPort(plan,part,suggestion);
  return <section className="rounded-lg border border-slate-700 bg-slate-900 p-2.5 space-y-2">
    <h4 className="text-teal-200 font-semibold">{zh?'PCB 接口联动':'PCB-linked openings'} · {ports.length}</h4>
    {part && ports.length<20 && <>
      <select aria-label={zh?'选择接口':'Choose port'} className={field} value={part.reference} onChange={e=>select(e.target.value)}>
        {candidates.map(p=><option key={p.reference} value={p.reference}>{p.reference} · {p.footprint}</option>)}
      </select>
      <div className="flex flex-wrap items-center gap-2">
        <button className={button} onClick={()=>change(patch)}>+ {zh?'关联开孔':'Link opening'} · {part.reference}</button>
        <span className="text-slate-300">{zh?'建议':'Suggested'} · {faces[suggestion.face]}</span>
      </div>
      {patch.openings.length<plan.openings.length && <p className="text-amber-200">{zh?'关联后将替换同尺寸、同位置的建议顶窗。':'Linking replaces the matching suggested lid window.'}</p>}
    </>}
    {ports.map((port,i)=>{
      const {reference,plug,face}=port;
      const p=board.parts.find(p=>p.reference===reference);
      const result=links?.ports.find(r=>r.reference===reference);
      const update=(patch:Partial<Port>)=>change({ports:ports.map((r,j)=>i===j?{...r,...patch}:r)});
      const horizontal=face==='north'||face==='south';
      return <div key={reference} className="space-y-2 border-t border-slate-700 pt-2">
        <div className="flex items-center gap-2">
          <strong className="text-teal-200 break-all">{reference}</strong>
          <span className="flex-1 truncate text-slate-400" title={p?.footprint}>{p?.footprint??(zh?'未找到位号':'Missing reference')}</span>
          <button className={button} onClick={()=>change({ports:ports.filter((_,j)=>i!==j)})}>{zh?'移除':'Remove'}</button>
        </div>
        <div className="grid grid-cols-2 gap-2">
          <label>{zh?'开孔方向':'Opening face'}
            <select className={field} value={face} onChange={e=>update({face:e.target.value as Port['face']})}>
              {Object.entries(faces).map(([key,label])=><option key={key} value={key} disabled={key==='top'?!!plug||p?.back:!!board.outline?.length}>{label}</option>)}
            </select>
          </label>
          <label>{zh?'单边余量':'Per-side allowance'} · mm
            <input type="number" min={0.2} max={10} step={0.1} className={field} value={port.clearance}
              onChange={e=>update({clearance:Number(e.target.value)})}/>
          </label>
        </div>
        {face!=='top' && p && <label className="flex gap-2 items-center">
          <input type="checkbox" checked={!!plug} onChange={e=>update({plug:e.target.checked?
            {width:p.rect[horizontal?2:3],height:plan.heights[reference]??p.height}:undefined})}/>
          {zh?'侧向插拔检查':'Side plug check'}
        </label>}
        {plug && <div className="grid grid-cols-3 gap-1">
          {(['width','height','projection'] as const).map((k,j)=><label key={k}>
            {(zh?['插头宽','插头高','伸出长度']:['Plug width','Plug height','Projection'])[j]} · mm
            <input className={field} type="number" min={0} step={0.1} value={plug[k]??''} placeholder={zh?'未核实':'Unknown'}
              onChange={e=>update({plug:{...plug,[k]:k==='projection'&&!e.target.value?undefined:Number(e.target.value)}})}/>
          </label>)}
        </div>}
        {result && <div className="bg-slate-950 rounded p-2 text-slate-300 space-y-1 tabular-nums">
          <p>{faces[result.face]} · {zh?'中心':'Centre'} ({result.rect.slice(0,2).map(mm).join(', ')}) · {result.rect.slice(2).map(mm).join(' × ')} mm</p>
          {result.reach!==undefined && <p>{zh?'外壁至接口':'Wall to port'} {mm(result.reach)} mm
            {plug && <span className={result.spare===undefined?'text-amber-200':result.spare< -1e-9?'text-red-300':'text-teal-200'}> · {zh?'长度余量':'Spare reach'} {result.spare===undefined?(zh?'未核实':'Unknown'):mm(result.spare)+' mm'}</span>}</p>}
          {result.clearancePerSide && <p className={Math.min(...result.clearancePerSide)<0.2-1e-9?'text-amber-200':'text-teal-200'}>
            {zh?'宽 / 高单边间隙':'Width / height per-side gap'} · {result.clearancePerSide.map(mm).join(' / ')} mm</p>}
        </div>}
      </div>;
    })}
    <p className="text-slate-400">{zh?'按位号跟随器件包络。请核实方向和器件高度。侧孔中心为沿边位置、Z。':'Follows the footprint by reference. Verify face and component height. Side centres use along-edge position and Z.'}</p>
    {ports.some(p=>p.plug) && <p className="text-amber-200">{zh?'橙色为直插路径。切换上盖前请关闭侧向检查。请按配对插头修改尺寸，伸出长度从肩部量至前端。仅检查到器件包络，未验证实际插合。':'Orange shows straight insertion. Uncheck side access before choosing the lid. Enter mating plug dimensions and shoulder-to-tip projection. Checks stop at the component envelope. Mating fit is unverified.'}</p>}
  </section>;
}
