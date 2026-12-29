import {useState} from 'react';
import type {Plan} from '../solid';
import type {MassInputs,SystemMass} from '../systemMass';

type Props={plan:Plan;write:(v:Plan)=>void;zh:boolean;linked:boolean;path:string;revision?:string;
  query:<T>(req:Record<string,unknown>)=>Promise<T>};

function Numeric({label,value,set}:{label:string;value?:number;set:(v?:number)=>void}){
  return <label className="min-w-0 break-all">{label}
    <input aria-label={label} type="number" step="any" className="block p-1.5 w-full min-w-0 rounded bg-slate-950 text-slate-100 border border-slate-700"
      key={String(value)} defaultValue={value??''} placeholder="—" onBlur={e=>{
        const el=e.target;
        if(!el.validity.badInput&&el.value===''){if(value!==undefined)set();return}
        if(!Number.isFinite(el.valueAsNumber)){el.value=String(value??'');return}
        if(value!==el.valueAsNumber)set(el.valueAsNumber);
      }}/>
  </label>;
}

export function MassEditor({plan,write,zh,linked,path,revision,query}:Props){
  const input=plan.systemMass;
  const [refs,list]=useState<string[]>([]);
  const [error,fail]=useState('');
  const update=(patch:MassInputs)=>write({...plan,systemMass:{...input,...patch}});
  async function read(){
    try{
      const r=await query<{revision:string;board:{parts:{reference:string}[]}}>({action:'mechanical',path,revision});
      if(r.revision!==revision)throw Error(zh?'请重新打开 PCB':'Reload the PCB');
      const names=r.board.parts.map(p=>p.reference);
      if(names.length>256||new Set(names).size!==names.length||names.some(n=>!n.trim()||n.includes('?')))
        throw Error(zh?'位号不唯一、缺失或超过 256 个，请改用整板实测值。':'Ambiguous or over 256 references. Use measured PCBA data.');
      list(names);fail('');
    }catch(e){fail(String(e))}
  }
  const weights=input?.componentG??{};
  const names=Array.from(new Set([...refs,...Object.keys(weights)]));
  const board=linked||input?.pcba||input?.boardDensityGcm3!=null||names.length>0;
  return <div className="space-y-2 border border-slate-700 rounded p-2">
    <label className="flex gap-2 items-center font-semibold">
      <input type="checkbox" checked={!!input} onChange={e=>write({...plan,systemMass:e.target.checked?{}:undefined})}/>
      {zh?'整机质量与重心检查':'System mass and center check'}
    </label>
    {input&&<>
      <p className="text-slate-300">{zh?'为每个零件和紧固件指定材料。数据缺失或超重将拦截另存。':'Assign materials to every part and fastener. Missing inputs or excess mass block saving.'}</p>
      <div className="grid grid-cols-2 gap-2">
        <Numeric label={zh?'质量上限 g（选填）':'Mass limit g (optional)'} value={input.limitG} set={limitG=>update({limitG})}/>
        {plan.enclosure&&<>
          <Numeric label={zh?'底壳密度 g/cm³':'Tray density g/cm³'} value={input.trayDensityGcm3} set={trayDensityGcm3=>update({trayDensityGcm3})}/>
          <Numeric label={zh?'上盖密度 g/cm³':'Lid density g/cm³'} value={input.lidDensityGcm3} set={lidDensityGcm3=>update({lidDensityGcm3})}/>
        </>}
        {plan.cables?.map((c,i)=><Numeric key={i} label={'Cable#'+(i+1)+' g/m'} value={c.gramsPerMeter}
          set={gramsPerMeter=>write({...plan,cables:plan.cables!.map((r,j)=>i===j?{...r,gramsPerMeter}:r)})}/>)}
      </div>
      {board&&<div className="space-y-2">
        {!linked&&<p className="text-amber-300">{zh?'含板卡数据，请勾选联查 PCB 或清除板卡数据。':'Link the PCB or clear board inputs.'}</p>}
        {!linked&&<button className="rounded border border-slate-700 p-1" onClick={()=>update({pcba:undefined,componentG:undefined,boardDensityGcm3:undefined})}>{zh?'清除板卡数据':'Clear board inputs'}</button>}
        <label className="flex gap-2"><input type="checkbox" checked={!!input.pcba}
          onChange={e=>update({pcba:e.target.checked?{}:undefined,componentG:undefined,boardDensityGcm3:undefined})}/>
          {zh?'使用 PCBA 整板实测值（切换会清除另一组输入）':'Measured PCBA (switching clears the other inputs)'}</label>
        {input.pcba?<div className="grid grid-cols-2 gap-2">
          {(['massG','x','y','z'] as const).map(k=><Numeric key={k} label={k==='massG'?(zh?'整板质量 g':'PCBA mass g'):(zh?'整板重心 ':'PCBA center ')+k.toUpperCase()+' mm'}
            value={input.pcba![k]} set={v=>update({pcba:{...input.pcba,[k]:v}})}/>)}
        </div>:<>
          <p className="text-slate-300">{zh?'按 STEP 板体体积估算。逐位号输入质量，器件重心取封装包络中心。':'Uses STEP board volume. Enter mass per reference. Component centers use envelope midpoints.'}</p>
          <div className="grid grid-cols-2 items-end gap-2">
            <Numeric label={zh?'板体有效密度 g/cm³':'Board density g/cm³'} value={input.boardDensityGcm3} set={boardDensityGcm3=>update({boardDensityGcm3})}/>
            <button className="border rounded border-slate-700 px-2 py-1.5 cursor-pointer" disabled={!linked} onClick={()=>void read()}>{zh?'读取 PCB 位号':'Read PCB references'}</button>
          </div>
          {error&&<p role="alert" className="text-rose-300">{error}</p>}
          {!!names.length&&<div className="grid grid-cols-3 gap-2 max-h-56 overflow-auto">
            {names.map(ref=><Numeric key={ref} label={ref+' (g)'} value={Object.prototype.hasOwnProperty.call(weights,ref)?weights[ref]:undefined}
              set={v=>{const componentG={...weights,[ref]:v??0};if(v===undefined)delete componentG[ref];update({componentG})}}/>)}
          </div>}
        </>}
      </div>}
    </>}
  </div>;
}

const fmt=(n:number)=>Number(n.toPrecision(6));
export function SystemReview({mass:m,zh}:{mass:SystemMass;zh:boolean}){
  const labels=zh?{part:'机械件',fastener:'紧固件',board:'板体',component:'器件',case:'外壳',cable:'线缆',pcba:'整板'}:
    {part:'Part',fastener:'Fastener',board:'Board',component:'Component',case:'Case',cable:'Cable',pcba:'PCBA'};
  return <section className="rounded border border-slate-700 p-3 bg-slate-950 space-y-2 tabular-nums">
    <div className={'font-semibold flex justify-between flex-wrap gap-1 '+(m.status==='clear'?'text-teal-300':'text-rose-300')}>
      <span>{zh?'整机估算 · 初始位姿':'System estimate · initial pose'}</span>
      <span>{m.massG==null?(zh?'已知小计 ':'Known subtotal '):''}{fmt(m.knownMassG)} g{m.limitG!=null&&' / '+fmt(m.limitG)+' g'}</span>
    </div>
    {m.status==='incomplete'&&<p className="text-rose-300">{zh?'数据不完整，无法计算整机质量和重心':'Incomplete inputs. System totals unavailable.'}</p>}
    {!!m.missing.length&&<p className="text-amber-300 break-all">{zh?'缺失或不唯一':'Missing or ambiguous'} · {m.missing.join(', ')}</p>}
    {!!m.unknownRefs.length&&<p className="text-amber-300 break-all">{zh?'请清除失效位号':'Remove stale references'} · {m.unknownRefs.join(', ')}</p>}
    {m.marginG!=null&&<p className={m.status==='over_limit'?'text-rose-300':'text-teal-300'}>
      {m.status==='over_limit'?(zh?'超出上限':'Over limit'):(zh?'质量余量':'Mass margin')} · {fmt(Math.abs(m.marginG))} g</p>}
    {m.centerMm&&<p className="text-amber-300">{zh?'整机重心':'System center'} XYZ · {m.centerMm.map(fmt).join(', ')} mm</p>}
    <div className="space-y-1 max-h-80 overflow-auto">
      {m.items.map((r,i)=><details key={i}>
        <summary className="cursor-pointer break-all"><span className="float-right ml-2">{fmt(r.massG)} g</span>
          {labels[r.kind]} · {r.name}</summary>
        <p className="pl-3 text-slate-300">XYZ · {r.centerMm.map(fmt).join(', ')} mm
          {r.densityGcm3!=null&&' · '+fmt(r.densityGcm3)+' g/cm³'}
          {r.volumeMm3!=null&&' · '+fmt(r.volumeMm3)+' mm³'}
          {r.lengthMm!=null&&' · '+fmt(r.lengthMm)+' mm · '+r.gramsPerMeter+' g/m'}</p>
      </details>)}
    </div>
    <p className="text-slate-400">{zh?'仅计列出的装机项。分项估算使用 STEP 板厚和器件包络中心，线缆不计预留段。':'Listed items only. Separate estimates use STEP board thickness and component envelope centers. Cable allowance excluded.'}</p>
  </section>;
}
