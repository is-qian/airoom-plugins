import type {Plan, Process} from '../solid';

const field='rounded border border-slate-700 bg-slate-950 text-slate-100 p-1.5 min-w-0 w-full';
const presets:Record<string,Process>={
  print:{kind:'print',angle:45},
  cnc:{kind:'cnc',radius:1.5,wall:1.5,ratio:5},
  sheet:{kind:'sheet',thickness:1.5},
};

export function Processes({plan,zh,write}:{plan:Plan;zh:boolean;write:(v:Plan)=>void}){
  const rows=plan.parts.filter(p=>p.features[0]?.kind!=='fastener');
  if(!rows.length)return null;
  const names:Record<string,string>=zh?
    {angle:'悬垂角 °',radius:'最小内圆角 mm',wall:'最小壁厚 mm',ratio:'最大深径比',thickness:'目标板厚 mm'}:
    {angle:'Overhang °',radius:'Inside R min mm',wall:'Min wall mm',ratio:'Max L/D',thickness:'Target thickness mm'};
  return <details className="rounded border border-slate-700 p-2">
    <summary className="cursor-pointer font-semibold">{zh?'加工预检':'Process review'} · {rows.filter(p=>p.process).length}</summary>
    <p className="text-slate-400 mt-2">{zh?'按零件局部 +Z 检查。起始值仅供试算，请按设备和材料修改。':'Uses local +Z. Adjust the example values for your process and material.'}</p>
    {rows.map(p=>{
      const proc=p.process;
      const update=(value?:Process)=>write({...plan,parts:plan.parts.map(x=>x===p?{...x,process:value}:x)});
      return <div className="space-y-1 mt-2" key={p.name}>
        <label className="flex items-center gap-2"><span className="break-all">{p.name}</span>
          <select aria-label={p.name+' process'} className={field} value={proc?.kind??''} onChange={e=>update(presets[e.target.value])}>
            <option value="">{zh?'不检查':'Skip'}</option>
            <option value="print">{zh?'3D 打印 · 悬垂':'3D print · Overhang'}</option>
            <option value="cnc">{zh?'CNC · 三轴':'CNC · 3-axis'}</option>
            <option value="sheet">{zh?'钣金 · 等厚与展开':'Sheet · Thickness and flat pattern'}</option>
          </select>
        </label>
        {proc&&<div className="grid grid-cols-2 gap-2">{Object.entries(proc).filter(([k])=>k in names).map(([k,value])=>
          <label key={k}>{names[k]}<input type="number" className={field} key={value} step="any" defaultValue={value}
            onBlur={e=>{const v=e.target.valueAsNumber;if(!Number.isFinite(v))e.target.value=String(value);else if(v!==value)update({...proc,[k]:v})}}/></label>
        )}</div>}
      </div>;
    })}
  </details>;
}

export type Inspection={part:string;limits:Process;status:'screened'|'review'|'unverified';
  area?:number;faces?:number;summary?:{total_issues:number};issues?:{kind:string}[];
  thickness?:number;blank?:number[];bends?:number;cutouts?:number};
export function ProcessReview({row,zh}:{row:Inspection;zh:boolean}){
  const {limits:p,status}=row;
  const label=zh?{screened:'未见超限',review:'需要复核',unverified:'未能核实'}:{screened:'No issues reported',review:'Review',unverified:'Unverified'};
  const name={print:zh?'打印':'Print',cnc:'CNC',sheet:zh?'钣金':'Sheet'};
  return <div className="rounded bg-slate-950 text-slate-100 p-2">
    <strong className={status==='screened'?'text-teal-300':'text-amber-300'}>{row.part} · {name[p.kind]} · {label[status]}</strong>
    {p.kind==='print'&&row.area!=null&&<p>{zh?'悬垂面积':'Overhang area'} (+Z, {p.angle}°) · {row.area.toFixed(3)} mm²</p>}
    {p.kind==='cnc'&&row.summary&&<p>{zh?'三轴问题数':'3-axis findings'} · {row.summary.total_issues} {row.issues?.map(i=>i.kind).join(', ')}</p>}
    {p.kind==='sheet'&&row.blank&&<p>{zh?'板厚 / 目标':'Thickness / target'} {row.thickness} / {p.thickness} mm · {zh?'展开':'Blank'} {row.blank.map(n=>Number(n.toFixed(4))).join(' × ')} mm · {zh?'开孔':'Cutouts'} {row.cutouts} · {zh?'折弯':'Bends'} {row.bends}</p>}
    <p className="text-slate-400">{zh?'仅作工艺复核参考。另存装配不代表可生产。':'Preliminary review only. Saving does not qualify production.'}</p>
  </div>;
}
