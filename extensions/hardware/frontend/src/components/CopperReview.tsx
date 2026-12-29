import type { RailInput, Rail, Triple } from '../powerReview';

const fields = [
  ['copperUm','铜厚 µm','Copper µm',1,500],
  ['platingUm','孔壁镀铜 µm','Via plating µm',1,200],
  ['tempC','铜温 °C','Copper °C',-60,200],
  ['maxDropMv','压降上限 mV','Drop limit mV',0.001,100000],
  ['traceAMm2','走线及铜面 A/mm²','Trace & plane A/mm²',0.001,10000],
  ['viaAMm2','孔壁 A/mm²','Via wall A/mm²',0.001,10000],
] as const;

export function CopperInputs({rail,i,saved,zh,input}:{rail:Rail;i:number;saved?:RailInput['copper'];zh:boolean;input:string}) {
  return <details open={!!saved} className="border-t border-slate-700 mt-2 pt-2 space-y-2">
    <summary className="text-sky-200 cursor-pointer">{zh?'PCB 压降与载流检查（选填）':'PCB drop and current density (optional)'}</summary>
    <p className="text-slate-400">{zh?'填入整组参数以启用，最多四条电源轨。按工艺确认铜厚、成品孔镀层与允许电流密度。其他负载非零时请指定其实际焊盘。':'Enter all limits to enable, up to four rails. Confirm copper, finished bore plating and density limits. Assign nonzero Other loads to a pad.'}</p>
    <div className="grid grid-cols-2 gap-2">
      {(['sourcePad','extraPad'] as const).map(k=><label key={k} className="min-w-0">
        {k==='sourcePad'?(zh?'供电焊盘':'Source pad'):(zh?'其他负载焊盘':'Other load pad')}
        <input className={input} name={i+'-'+k} defaultValue={saved?.[k]} maxLength={97}
          placeholder={k==='sourcePad' && rail.driverPads?.length===1 ? rail.driverPads[0] : 'REF.PIN'}/>
      </label>)}
      {fields.map(([k,cn,en,min,max])=><label key={k} className="min-w-0">{zh?cn:en}
        <input className={input} type="number" step="any" name={i+'-'+k} min={min} max={max} defaultValue={saved?.[k]}/>
      </label>)}
    </div>
  </details>;
}

const fmt=(n:number)=>Number(n.toFixed(5));
export function CopperResults({rail,zh,locate}:{rail:Rail;zh:boolean;locate?:(ref:string)=>void}) {
  const c=rail.copper;
  if (!c) return null;
  const grid='grid grid-cols-[1.3fr_1fr_1fr_1fr] gap-1 text-right items-center';
  const row=(title:string,values:Triple,limit?:number)=><div className={grid}>
    <span className="text-left">{title}</span>
    {values.map((v,i)=><span key={i} className={'break-all font-mono '+(limit!=null && v>limit+1e-8?'text-red-300':'text-teal-200')}>{fmt(v)}</span>)}
  </div>;
  const modes=zh?['待机','运行','峰值']:['Standby','Run','Peak'];
  return <div className="rounded bg-slate-950 p-3 mt-2 space-y-1 leading-5">
    <strong className="text-sky-200">{zh?'PCB 直流压降':'PCB DC drop'} · {c.sourcePad} · {c.viaCount} {zh?'个过孔':'vias'}</strong>
    {!!c.cells && <p className="text-slate-400">{c.planeLayer} · {c.pitchMm} mm · {c.cells} {zh?'个网格单元':'cells'}</p>}
    <div className={grid+' text-slate-400'}><span/>{modes.map(m=><span key={m}>{m}</span>)}</div>
    {row(zh?'最大压降 mV':'Max drop mV',c.maxDropMv,c.limitMv)}
    {c.minPadV && row(zh?'最低电压 V':'Min pad V',c.minPadV)}
    {row(zh?'铜损 mW':'Loss mW',c.lossMw)}
    <details>
      <summary className="cursor-pointer text-sky-200">{zh?'各焊盘压降 mV':'Pad drops in mV'} · {c.pads.length}</summary>
      {c.pads.map(p=><div className={grid} key={p.pad}>
        <button className="border-none bg-transparent text-left text-teal-300 break-all cursor-pointer" type="button" onClick={()=>locate?.(p.pad.slice(0,p.pad.lastIndexOf('.')))}>⌖ {p.pad}</button>
        {p.dropMv.map((v,i)=><span key={i} title={fmt(p.ma[i])+' mA'} className={'break-all font-mono '+(v>c.limitMv+1e-8?'text-red-300':'')}>{fmt(v)}</span>)}
      </div>)}
    </details>
    <p className="text-slate-400">{zh?'压降限值':'Drop limit'} {c.limitMv} mV · {zh?'电流按估算值 / 限值显示':'Current shown as estimate / limit'}</p>
    {['standby','run','peak'].map((mode,i)=><details key={mode} open={i===2}>
      <summary className="cursor-pointer text-sky-200">{modes[i]} · {zh?'各类最大电流密度':'Highest density by type'}</summary>
      {c.hotspots.filter(h=>h.mode===mode).map(h=><div key={h.kind} className={'flex justify-between flex-wrap gap-x-2 '+(h.currentMa>h.limitMa+1e-6?'text-red-300':'text-slate-300')}>
        <span>{h.kind==='via'&&zh?'过孔':h.location} · ({h.at.map(fmt).join(', ')}) mm</span>
        <span>{fmt(h.density)} A/mm² · {fmt(h.currentMa)} / {fmt(h.limitMa)} mA</span>
      </div>)}
    </details>)}
    <p className="text-slate-400">{zh?'多供电脚按同网均分。铜面显示单方向网格电流密度。仅估算供电侧，不含回流及温升。':'Equal split across same-rail pins. Plane density is per mesh axis. Supply side only, excluding return and self-heating.'}</p>
  </div>;
}
