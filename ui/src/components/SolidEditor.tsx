import {MassEditor,SystemReview} from './SystemMass';
import {removeCase,reviewCenter,type SystemMass} from '../systemMass';
import {CableEditor,CableReview} from './SolidCables';
import type {CableResult} from '../cables';
import {useState} from 'react';
import {Processes,ProcessReview,type Inspection} from './SolidProcesses';
import {Mates,SolidSketch} from './SolidSketch';
import {SolidHardware} from './SolidHardware';
import {Placement, MotionReview, RemovalPlan, RemovalReview} from './SolidMotion';
import {MassReview,SolidFeatures,type Mass} from './SolidFeatures';
import {SolidParameters,type ParameterReport} from './SolidParameters';
import type {PatternCheck} from '../section';
import {recordBuild,type Build} from '../buildHistory';
import {BuildComparison} from './BuildComparison';
import {SolidViewer} from './SolidViewer';
import {type Plan,type RemovalReport,type MotionReport,worstFrame,newSketch,solidPlan,solidRequest} from '../solid';

type Report={
  cables?:CableResult[];
  parameters?:ParameterReport;
  patterns?:PatternCheck[];
  massProperties?:Mass;
  systemMass?:SystemMass;
  motion?:MotionReport;
  removal?:RemovalReport;
  process?:Inspection[];
  drawings?:{file:string;part:string;dimensions:number;findings:{kind:string;count:number}[]}[];
  hardware?:{reference:string;size:string;length:number|null;occurrences:string[];quantity:number}[];
  enclosure?:string[]; fixedMeshes?:{name:string;mesh:string}[]; meshes?:string[]; views?:Record<string,string>; status:'clear'|'blocked'; proposal?:string; folder?:string;
  board?:{nominal:number;exported:number;margin:number};
  coverage?:{included:number;total:number;missing:string[]};
  parts:{name:string;file:string;volume:number;bounds:number[];pose:number[][];relative?:{at:number[];turn:number}}[];
  checks:{pair:string[];gap:number;minimum:number;overlap:number;contactArea?:number;fit?:{measured:number[];required:number[];margin:number;source:string;status:'clear'|'out_of_range'|'outside_limits'|'ambiguous_geometry'};status:'fit'|'no_contact'|'clear'|'overlap'|'gap'}[];
};
type Props={
  zh:boolean; path:string; revision?:string; available:boolean;
  query:<T>(req:Record<string,unknown>)=>Promise<T>; insert?:(value:string)=>void;
};
const button='border border-slate-700 rounded px-2 py-1.5 hover:border-teal-400 cursor-pointer disabled:opacity-50';
const field='w-full min-w-0 p-1 rounded border border-slate-700 bg-slate-950 text-slate-100';
const fmt=(v:number)=>v>0&&v<0.00001?v.toExponential(2):Number(v.toFixed(5)).toString();

export function SolidEditor({zh,path,revision,available,query,insert}:Props){
  const [text,setText]=useState('');
  const [past,remember]=useState<string[]>([]);
  const [future,redo]=useState<string[]>([]);
  const [linked,link]=useState(false);
  const [history,record]=useState<Build[]>([]);
  const [baseline,compare]=useState(0);
  const scope=JSON.stringify([path,revision,linked]);
  const builds=history[0]?.scope===scope?history:[];
  const previous=builds.slice(1).find(b=>b.id===baseline)??builds[1];
  const [index,seek]=useState(0);
  const [stage,setStage]=useState(-1);
  const [view,select]=useState('iso');
  const [busy,wait]=useState(false);
  const [report,show]=useState<Report>();
  const [error,fail]=useState('');
  const [saved,save]=useState('');
  const active=stage<0?report?.motion:report?.removal?.steps[stage];
  function inspectMotion(r:Report,i:number){
    const m=i<0?r.motion:r.removal?.steps[i];
    setStage(i);
    seek(m?.failed?worstFrame(m):0);
    if((m||r.fixedMeshes||r.patterns?.some(p=>p.missing.length))&&r.meshes)select('orbit');
  }
  const plan=solidPlan(text);
  const req=solidRequest(text,linked,path,revision);
  const update=(v:string)=>{setText(v);fail('');save('');show(undefined)};
  const write=(v:unknown)=>{
    if(text.length<=131072)remember([...past.slice(-29),text]);
    redo([]);update(JSON.stringify(v,null,2));
  };
  const travel=(back:boolean)=>{
    const stack=back?past:future;
    if(!stack.length)return;
    (back?redo:remember)([...(back?future:past),text]);
    (back?remember:redo)(stack.slice(0,-1));
    update(stack[stack.length-1]);
  };
  async function attachCase() {
    if(!plan||!linked||!revision)return;
    wait(true);fail('');
    try{
      const r=await query<{plan:Plan['enclosure'];revision:string}>({action:'mechanical',path,revision});
      if(!r.plan||r.revision!==revision)throw Error(zh?'请重新打开工程':'Reload the PCB');
      write({...plan,enclosure:r.plan});
    }catch(e){fail(String(e))}
    finally{wait(false)}
  }
  async function run(action:'solid_example'|'solid'|'publish'|'discard',index=0){
    fail('');wait(true);save('');select('iso');
    try{
      if(action==='solid_example')write(await query({action,index}));
      else if(action==='solid' && req){
        const {plan,...context}=req;
        if(plan.parameters||plan.cables?.some(c=>c.formulas)||plan.enclosure?.formulas||plan.parts.some(p=>p.formulas||p.features.some(f=>f.formulas))){
          const fresh=await query<{plan:Plan}>({...context,action:'solid_resolve',plan});
          if(JSON.stringify(plan)!==JSON.stringify(fresh.plan))write(fresh.plan);
          req.plan=fresh.plan;
        }
        const r=await query<Report>(req);
        record(h=>recordBuild(h,scope,req.plan,r));
        compare(0);
        const blocked=r.removal?.steps.findIndex(s=>s.sweep?.status!=='clear')??-1;
        inspectMotion(r,blocked>=0?blocked:r.motion||!r.removal?-1:0);
        show(r);
      }
      else if(report?.proposal){
        const result=await query<{folder:string;published:boolean}>({action,proposal:report.proposal});
        if(result.published)save(result.folder);
      }
    }catch(e){fail(String(e))}
    finally{if(action==='publish'||action==='discard')show(undefined);wait(false)}
  }
  const views=Object.keys(report?.views??{});
  if(report?.meshes)views.push('orbit');
  if(report&&previous)views.push('compare');
  const current=views.includes(view)?view:views[0];
  const angles:Record<string,string>=zh?{compare:'版本对比',orbit:'交互 3D',iso:'轴测',front:'正视',bottom:'底视'}:{compare:'Compare builds',orbit:'Orbit 3D',iso:'Isometric',front:'Front',bottom:'Bottom'};
  const fitLabels=zh?{clear:'符合',out_of_range:'间隙超限',outside_limits:'实体直径超限',ambiguous_geometry:'无唯一配合面'}:{clear:'Clear',out_of_range:'Outside clearance range',outside_limits:'Diameter outside limits',ambiguous_geometry:'No unique mating surfaces'};
  const labels=zh?{fit:'配合异常',no_contact:'未贴合',gap:'间隙不足',overlap:'实体干涉',clear:'符合'}:{fit:'Fit issue',no_contact:'No contact',gap:'Low gap',overlap:'Overlap',clear:'Clear'};
  return <details className="rounded-lg border border-slate-700 px-3 py-2 bg-slate-900 text-xs text-slate-200">
    <summary className="cursor-pointer font-semibold">{zh?'SolidCraft · 零件与装配':'SolidCraft · Parts and assembly'}</summary>
    <fieldset disabled={busy} className="space-y-3 min-w-0 mt-3 border-0 p-0">
      {!available && <p className="text-amber-300">{zh?'需要 SolidCraft 和 CAD 运行时':'Requires SolidCraft and the CAD runtime'}</p>}
      {!!builds.length&&!report?.proposal&&<details className="space-y-1">
        <summary className="cursor-pointer text-teal-300">{zh?'重建历史':'Build history'} · {builds.length}</summary>
        <p className="text-slate-400">{zh?'仅保留当前面板最近 4 份不同方案。恢复后需重新检查。':'Last four distinct plans in this panel. Rebuild after restoring.'}</p>
        {builds.map(b=><div key={b.id} className="flex gap-2 items-center">
          <span className="flex-1 break-all">#{b.id} · {b.parts.map(p=>p.name).join(' / ')} · {b.blocked?(zh?'已拦截':'Blocked'):(zh?'检查通过':'Clear')}</span>
          <button className={button} onClick={()=>write(JSON.parse(b.source))}>{zh?'恢复参数':'Restore plan'} #{b.id}</button>
        </div>)}
        <button className={button} onClick={()=>record([])}>{zh?'清空重建历史':'Clear build history'}</button>
      </details>}
      {!report?.proposal && <>
        <div className="flex flex-wrap gap-2 items-center">
          <button className={button} onClick={()=>void run('solid_example')}>{zh?'载入底板与阶梯销示例':'Load plate and pin example'}</button>
          <button className={button} onClick={()=>void run('solid_example',6)}>{zh?'参数化定位板示例':'Parametric plate example'}</button>
          <button className={button} onClick={()=>void run('solid_example',7)}>{zh?'散热托盘示例':'Vented tray example'}</button>
          <button className={button} onClick={()=>void run('solid_example',8)}>{zh?'放样与扫掠示例':'Loft and sweep example'}</button>
          <button className={button} onClick={()=>void run('solid_example',3)}>{zh?'载入摆臂干涉示例':'Load arm collision example'}</button>
          <button className={button} onClick={()=>void run('solid_example',4)}>{zh?'齿轮比联动示例':'Geared arms example'}</button>
          <button className={button} onClick={()=>void run('solid_example',5)}>{zh?'曲柄滑块示例':'Slider-crank example'}</button>
          <button className={button} onClick={()=>void run('solid_example',9)}>{zh?'线缆与滑块示例':'Cable and slide example'}</button>
          {!text.trim() && <>
            <button className={button} onClick={()=>write(newSketch('extrude'))}>{zh?'新建拉伸草图':'New extruded sketch'}</button>
            <button className={button} onClick={()=>write(newSketch('revolve'))}>{zh?'新建旋转草图':'New revolved sketch'}</button>
          </>}
          {(past.length>0||future.length>0) && <>
            <button className={button} disabled={!past.length} onClick={()=>travel(true)}>{zh?'撤销':'Undo'}</button>
            <button className={button} disabled={!future.length} onClick={()=>travel(false)}>{zh?'重做':'Redo'}</button>
          </>}
          {insert && <button className={button} onClick={()=>insert((zh?'请用 hardware_query 的 solid_example 和 solid 设计并复核装配，返回可粘贴的完整 plan JSON 和未核实项。':'Use hardware_query solid_example and solid to design and check an assembly. Return pasteable plan JSON and list unknowns.')+'\n'+JSON.stringify(req??(linked?{path,revision}:{})))}>{zh?'请员工设计':'Ask for a design'}</button>}
        </div>
        {(plan||!text.trim())&&<SolidHardware {...{plan,zh,write}} load={i=>void run('solid_example',i)}/>}
        {plan && <label className="flex gap-2 items-center">
          <input type="checkbox" checked={!!plan.drawings} onChange={e=>write({...plan,drawings:e.target.checked})}/>
          {zh?'自制件生成四视图和模型尺寸 · PDF 草稿':'Draft PDFs with four views and model dimensions for custom parts'}
        </label>}
        <label className="flex gap-2 items-center">
          <input type="checkbox" checked={linked} disabled={!revision} onChange={e=>{link(e.target.checked);update(text)}}/>
          {zh?'联查当前 PCB 与已加载器件':'Include PCB and loaded components'}
        </label>
        {plan && (linked||plan.enclosure) && <div className="space-y-1">
          {plan.enclosure?<button className={button} onClick={()=>write(removeCase(plan))}>{zh?'移除联查外壳':'Remove enclosure'}</button>:
            <button className={button} onClick={()=>void attachCase()}>{zh?'加入建议外壳':'Add suggested enclosure'}</button>}
          {plan.enclosure && <p className="text-slate-300">{zh?'固定底壳和上盖。可在 JSON 的 enclosure 中调整参数。外壳与 PCB 只参与联查，三者之间允许接触。':'Fixed tray and lid. Edit enclosure in JSON. Case and PCB are references only and may touch each other.'}</p>}
          {!linked && <p className="text-amber-300">{zh?'请勾选联查当前 PCB 或移除外壳。':'Include the PCB or remove the enclosure.'}</p>}
        </div>}
        {linked && <p className="break-all text-slate-400">{path} · {revision?.slice(0,10)}<br/>{zh?'板框左上角底面为原点，向右 +X、向下 −Y、向上 +Z。':'Origin at bottom of top-left corner. Right +X, down −Y, up +Z.'}</p>}
        {plan && <div className="space-y-2">
          <SolidParameters {...{plan,zh,write,query}} path={linked?path:undefined} revision={linked?revision:undefined}/>
          <label className="flex items-center gap-2">{zh?'最小间隙 (mm)':'Minimum gap (mm)'}
            <input className={field+' max-w-20'} type="number" defaultValue={plan.clearance??0} key={plan.clearance} step="any" min="0" max="20"
              onBlur={e=>{if(!Number.isFinite(e.target.valueAsNumber)){e.target.value=String(plan.clearance??0);return}if(e.target.valueAsNumber!==(plan.clearance??0))write({...plan,clearance:e.target.valueAsNumber})}}/>
          </label>
          <div className="grid grid-cols-[1.5fr_repeat(4,1fr)] gap-1 items-center">
            {[zh?'相对位置':'Relative pose','X','Y','Z','Z°'].map(k=><span className="text-slate-400" key={k}>{k}</span>)}
            {plan.parts.map((p,i)=><div className="contents" key={i}>
              <strong className="break-all">{p.name}{p.parent && <small className="block text-slate-400">↳ {p.parent}</small>}</strong>
              {p.mate?<span className="col-span-4 text-teal-300">{zh?'由约束定位':'Positioned by mate'}</span>:[...p.at,p.turn??0].map((v,j)=><input className={field} type="number" step="any" disabled={!!p.formulas?.['at.'+j]} title={p.formulas?.['at.'+j]} aria-label={p.name+' '+['X','Y','Z','Z°'][j]} key={j+'-'+v} defaultValue={v}
                onBlur={e=>{const n=e.target.valueAsNumber;if(!Number.isFinite(n)){e.target.value=String(v);return}if(n===v)return;
                  if(j===3)p.turn=n;else p.at[j]=n;write(plan)}}/>)}
            </div>)}
          </div>
          <SolidFeatures {...{plan,zh,write,query}} path={linked?path:undefined} revision={linked?revision:undefined}/>
          <CableEditor {...{plan,write,zh}}/>
          <MassEditor key={scope} {...{plan,write,zh,linked,path,revision,query}}/>
          <Placement {...{plan,write,zh}}/>
          <RemovalPlan {...{plan,write,zh}}/>
          <Processes {...{plan,write,zh}}/>
          <Mates {...{plan,write,zh}}/>
          <SolidSketch {...{plan,write,zh}}/>
        </div>}
      </>}
      <details open={!plan||undefined}>
        <summary className="text-slate-300 cursor-pointer">{zh?'特征与装配参数 · JSON':'Features and placement · JSON'}</summary>
        <textarea className={field+' mt-2 h-48 font-mono'} placeholder={zh?'粘贴 plan JSON 或载入示例':'Paste plan JSON or load example'} aria-label="SolidCraft JSON"
          value={text} readOnly={!!report?.proposal} onChange={e=>{remember([]);redo([]);update(e.target.value)}} spellCheck={false}/>
      </details>
      {!report?.proposal && <button disabled={!req||!available} className={button+' w-full bg-teal-950 text-teal-100'} onClick={()=>void run('solid')}>{zh?'重建并检查装配':'Build and check assembly'}</button>}
      {busy && <p role="status">{zh?'正在处理…':'Working…'}</p>}
      {error && <p role="alert" className="break-all text-rose-300">{error}</p>}
      {report && <>
        <div className="flex justify-between font-semibold">
          <span>STEP · {report.parts.length} {zh?'个零件':'parts'}{report.board?' + PCBA':''}{report.enclosure?(zh?' + 外壳':' + case'):''}</span>
          <span className={report.proposal?'text-teal-300':'text-rose-300'}>{report.proposal?(zh?'可另存':'Ready to save'):(zh?'装配检查未通过':'Assembly blocked')}</span>
        </div>
        {views.length>1 && <div className="flex flex-wrap gap-1">{views.map(k=>
          <button key={k} aria-pressed={k===current} className={button+(k===current?' bg-teal-900 text-teal-100':'')} onClick={()=>select(k)}>{angles[k]}</button>)}</div>}
        {current==='compare'&&previous?<div className="space-y-2">
          <label>{zh?'对比基准':'Baseline'}
            <select className={field} value={previous.id} onChange={e=>compare(+e.target.value)}>
              {builds.slice(1).map(b=><option key={b.id} value={b.id}>#{b.id} · {b.parts.map(p=>p.name).join(' / ')} · {b.blocked?(zh?'已拦截':'Blocked'):(zh?'检查通过':'Clear')}</option>)}
            </select>
          </label>
          <BuildComparison before={previous} after={builds[0]} fixedMeshes={report.fixedMeshes} zh={zh}/>
        </div>:current==='orbit' && report.meshes?<SolidViewer key={stage} checks={report.checks} patterns={report.patterns} system={!!report.systemMass} massCenter={active?.removed?.length?undefined:reviewCenter(report)} fixedMeshes={report.fixedMeshes} motion={active} index={index} zh={zh} meshes={report.meshes} parts={report.parts}/>:report.views?.[current]?<img className="bg-slate-950 w-full rounded-lg max-h-64 object-contain" src={'data:image/png;base64,'+report.views[current]} alt="SolidCraft STEP"/>:<p>{zh?'未生成快照':'Snapshot unavailable'}</p>}
        {current==='orbit' && (report.board||report.cables) && !report.fixedMeshes && <p className="text-amber-300">{zh?'未载入联查网格，请切换到 STEP 快照。':'Linked meshes unavailable. Check a STEP snapshot.'}</p>}
        {report.systemMass&&<SystemReview mass={report.systemMass} zh={zh}/>}
        {report.removal && <RemovalReview report={report.removal} selected={stage} select={i=>inspectMotion(report,i)} zh={zh} hasMotion={!!report.motion}/>}
        {active && <MotionReview motion={active} zh={zh} index={index} choose={n=>{seek(n);if(report.meshes)select('orbit')}}/>}
        {report.parts.map((p,i)=><div key={p.file} className="flex justify-between flex-wrap gap-1">
          <span>{p.name} · {p.file}.sc</span>
          <span>{p.bounds.slice(3).map((v,i)=>fmt(v-p.bounds[i])).join(' × ')} mm · {fmt(p.volume)} mm³</span>
          {plan?.parts[i]?.mate && p.relative && <span className="w-full text-teal-300">{zh?'相对位置':'Relative pose'} · {p.relative.at.map(fmt).join(', ')} mm · {fmt(p.relative.turn)}°</span>}
        </div>)}
        {report.patterns&&<div className="rounded bg-slate-950 p-2 space-y-1">
          <strong>{zh?'STEP 圆柱面核对 · 零件局部坐标':'STEP cylinder checks · part coordinates'}</strong>
          {report.patterns.map(r=><div key={r.part+'/'+r.feature} className={r.missing.length?'text-rose-300':'text-teal-300'}>
            {r.part} #{r.feature} · {zh?'源特征':'Seed'} #{r.seed} · Ø{fmt(r.diameter)} mm · {r.verified}/{r.expected}
            {!!r.missing.length&&<p className="break-words">{zh?'未核实 XY (mm)':'Unverified XY (mm)'} · {r.missing.map(xy=>'('+xy.map(fmt).join(', ')+')').join(' ')}</p>}
          </div>)}
        </div>}
        {report.parameters&&<div className="rounded bg-slate-950 p-2">
          <strong className="text-teal-300">{zh?'重建参数':'Build parameters'}</strong>
          <p className="break-all">{Object.entries(report.parameters.values).map(([k,v])=>k+' = '+fmt(v)).join(' · ')}</p>
          {!!report.parameters.suppressed.length&&<p className="text-amber-300">{zh?'已抑制':'Suppressed'} · {report.parameters.suppressed.join(', ')}</p>}
        </div>}
        {report.cables&&<CableReview routes={report.cables} zh={zh}/>}
        {report.massProperties&&<MassReview zh={zh} mass={report.massProperties}/>}
        {report.hardware && <div className="rounded border border-slate-700 p-2">
          <strong>{zh?'紧固件清单':'Fastener BOM'}</strong>
          {report.hardware.map(h=><div key={h.occurrences[0]} className="flex justify-between gap-2 py-1">
            <span>{h.reference} · {h.size}{h.length?' × '+h.length+' mm':''}</span>
            <span className="break-all">{h.occurrences.join(', ')} · {h.quantity} {zh?'件':'pcs'}</span></div>)}
          <p className="text-amber-300">{zh?'简化模型，需核实螺纹、有效啮合长度和工具空间。':'Simplified parts. Verify threads, engagement and tool access.'}</p>
        </div>}
        {report.process?.map(row=><ProcessReview key={row.part} {...{row,zh}}/>)}
        {report.drawings?.map(d=><div key={d.file} className="rounded bg-slate-950 p-2">
          <strong>{d.part} · {d.file} · {d.dimensions} {zh?'处尺寸':'dimensions'}</strong>
          <p className="text-slate-400">{zh?'工程图草稿，复核孔位、标注及标题栏。':'Draft only. Review hole locations, annotations and title block.'}</p>
          {d.findings.map(f=><span key={f.kind} className="text-amber-300 mr-2">{f.kind==='overridden'?(zh?'标题栏覆盖':'Field overrides'):f.kind} × {f.count}</span>)}
        </div>)}
        {report.checks.map(c=>c.fit&&<div key={c.pair.join('/')} className="rounded bg-slate-950 p-2 space-y-1">
          <strong className={c.fit.status==='clear'?'text-teal-300':'text-rose-300'}>{c.pair.join(' / ')} · {fitLabels[c.fit.status]}</strong>
          <p>{zh?'直径间隙':'Diametral clearance'} {c.fit.measured.join(' … ')} mm · {zh?'要求':'Required'} {c.fit.required.join(' … ')} mm</p>
          <p className="text-slate-400 break-all">{zh?'最小裕量':'Worst margin'} {c.fit.margin} mm · {c.fit.source}</p>
        </div>)}
        {report.board && report.coverage && <div className="text-slate-300">
          <p>PCBA · {report.coverage.included}/{report.coverage.total} STEP · {zh?'标称 / 导出板厚':'Nominal / exported'} {fmt(report.board.nominal)} / {fmt(report.board.exported)} mm</p>
          <p>{zh?'板厚差加到机械零件与 PCB 的间隙下限':'Extra clearance between parts and PCB'} +{fmt(report.board.margin)} mm</p>
          {!!report.coverage.missing.length && <p className="text-rose-300">{zh?'缺模型':'Missing models'} · {report.coverage.missing.join(', ')}</p>}
        </div>}
        {!!report.checks.length && <table className="w-full text-xs text-right">
          <thead className="text-slate-400"><tr><th className="text-left">{active?(zh?'初始位置':'Initial pose'):(zh?'检查对象':'Pair')}</th><th>{zh?'间隙 / 下限 mm':'Gap / min mm'}</th><th>{zh?'重叠 mm³':'Overlap mm³'}</th><th>{zh?'结果':'Result'}</th></tr></thead>
          <tbody>{report.checks.map(c=><tr className="border-t border-slate-700" key={c.pair.join('/')}>
            <td className="text-left py-1.5 break-all">{c.pair.join(' / ')}
              {c.contactArea!==undefined && <small className="block">{zh?'贴合面积':'Contact'} · {fmt(c.contactArea)} mm²</small>}</td><td>{fmt(c.gap)} / {fmt(c.minimum)}</td><td>{fmt(c.overlap)}</td>
            <td className={c.status==='clear'?'text-teal-300':'text-rose-300'}>{labels[c.status]}</td>
          </tr>)}</tbody>
        </table>}
        <p className="text-slate-400">{zh?'静态检查数据对应初始位置。装配 STEP 仅含机械零件，未指定公差和实物配合待验证。':'Static checks use the initial pose. Assembly STEP contains mechanical parts only. Verify unspecified tolerances, motion and physical fit.'}</p>
        {report.proposal && <div className="flex gap-2">
          <button className={button} onClick={()=>void run('discard')}>{zh?'返回修改':'Back to edit'}</button>
          <button className={button+' bg-teal-900 flex-1'} onClick={()=>void run('publish')}>{zh?'批准另存装配':'Approve and save assembly'}</button>
        </div>}
      </>}
      {saved && <p className="text-teal-300 break-all" role="status">{zh?'已另存':'Saved'} · {saved}</p>}
    </fieldset>
  </details>
}
