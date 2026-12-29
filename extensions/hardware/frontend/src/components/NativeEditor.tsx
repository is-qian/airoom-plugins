import {BoardOptimization,BoardResultsView,type BoardResults} from './BoardOptimization';
import {names} from '../boardOptimization';
import { useState } from 'react';
import { assemblyLabel, type AssemblyChange, type AssemblyFlag } from '../assembly';
import { escapePlan, localBatch, differentialPlan, placementPlan, tuningPlan, type HardwareTarget } from '../hardware';
import type { Lang } from '@airoom/sdk/i18n';
import { RoutingReview, type Escape, type Local, type Pair, type Routing, type Tuning, type Signal } from './RoutingReview';
import { Plot } from './HardwarePlot';

type Check = { errors: number; warnings: number; excluded: number; total: number; rows: string[][]; schematic_parity_checked: boolean };
type Change = { count: number; rows: string[][] };
type Delta = { added: Change; removed: Change };
type Findings = {
  counts: Record<string, number>; skipped?: string[]; sheets?: number; clean?: boolean; parts?: number; paper?: string;
  findings: {kind:string;advice?:boolean;fix?:string;items:{message:string;at?:unknown}[]}[];
  more?:number; blocks?:{title:string;boxMm:number[]}[];
};
type Placement = {boundary?:string[];engine?:string; dry_run?:boolean; moves:number; fixed:number; proximity_violations:number; strict_geometry_pass:boolean; proposed?:{ref:string;at:number[];rot:number}[]};
export type Preview = BoardResults & {
  status?:string;
  intent?:{matched:boolean;expected:number;total:number;issues:unknown[][]};
  local?:Local; routing?:Routing; escape?:Escape; pair?:Pair; tuning?:Tuning;
  pcb?:{signals?:Signal[];assemblyChanged:number;assemblyChanges:AssemblyChange[];layers:number;footprints:number;segments:number;arcs:number;vias:number;zones:number;filled:number;lengthMm:Record<string,number>;checks:number;total:number;issues:unknown[][];moves:unknown[][];moved:number};

  proposal?: string; project?: string; changed?: string[]; omitted?: string[];
  operations?: { planning?:Findings; audit?:Findings; board?:{results?:Placement[]} }; erc?: Check; drc?: Check; netlist?: Delta; bom?: Delta;
  partialViews?: boolean; views?: { before: boolean; name: string; board: boolean; svg: string }[];
};
type Props = {
  lang: Lang; path: string; revision?: string; available: boolean;
  initial?: HardwareTarget['native'];
  query: <T>(args: Record<string, unknown>) => Promise<T>;
  onSaved: (path: string) => void; canInsert: boolean; onInsert: (text: string) => void;
};
const btn = 'rounded border border-slate-700 hover:bg-slate-800 px-2 py-1.5 cursor-pointer disabled:opacity-50';
const pretty = (data: unknown) => JSON.stringify(data, null, 2);

function LocalForm({ zh, prepare }: { zh: boolean; prepare: (plan: object) => void }) {
  const [rows, set] = useState([['','','','','']]);
  const plan = localBatch(rows);
  const labels = zh ? ['移动位号','全部网络（逗号分隔）','半径 mm','步长 mm','焊盘筛选间距 mm']
    : ['Moving reference','All nets (comma separated)','Radius mm','Step mm','Pad screening gap mm'];
  return <details className="rounded border border-slate-700 p-2">
    <summary className="cursor-pointer text-teal-200">{zh?'局部布局优化与重布线':'Local placement and rerouting'}</summary>
    <p className="my-2 text-slate-400">{zh?'最多 16 个表贴器件、32 条网络。每件 1–8 条同层同线宽的独立双焊盘网络，器件之间不能共用网络。半径不超过 10 mm 和 16 步。排除差分对和调长线。请在计划中补回原有约束。':
      'Up to 16 SMD parts and 32 distinct nets. Each part needs 1–8 independent two-pad nets on one layer at one width. Limit radius to 10 mm and 16 steps. Exclude pairs and tuned nets. Restore design constraints in the plan.'}</p>
    {rows.map((v,row)=><div key={row} className="grid grid-cols-2 gap-2 border-t border-slate-700 py-2">
      {labels.map((label,i)=><label key={i} className="min-w-0">{label}
        <input className="block w-full rounded bg-slate-950 p-1.5" value={v[i]}
          onChange={e=>set(rows.map((r,n)=>n===row?v.map((x,j)=>i===j?e.target.value:x):r))}/>
      </label>)}
      {rows.length>1 && <button className={btn+' self-end'} onClick={()=>set(rows.filter((_,n)=>n!==row))}>{zh?'移除器件':'Remove part'}</button>}
    </div>)}
    <button className={btn+' mr-2'} disabled={rows.length===16}
      onClick={()=>set([...rows,['','',...rows[rows.length-1].slice(2)]])}>
      {zh?'添加移动器件':'Add moving part'}
    </button>
    <button className={btn+' mt-2'} disabled={!plan} onClick={()=>plan && prepare(plan)}>
      {zh?'填入局部优化计划':'Prepare local plan'}
    </button>
  </details>;
}

function PairForm({ zh, prepare }: { zh: boolean; prepare: (plan: object) => void }) {
  const [values, set] = useState(['', '', '', '', '']);
  const [layer, side] = useState('F.Cu');
  const [search, enable] = useState(false);
  const [options, update] = useState<[string,string,string]>(['','','']);
  const [switching, allow] = useState(false);
  const [via, change] = useState<[string,string,string]>(['','','']);
  const plan = differentialPlan(values[0], values[1], layer, values[2], values[3], values[4], search ? options : undefined, search && switching ? via : undefined);
  const labels = zh ? ['正端网络', '负端网络', '线宽 mm', '边间距 mm', '最大长度差 mm']
    : ['Positive net', 'Negative net', 'Width mm', 'Edge gap mm', 'Max skew mm'];
  const input = 'block w-full bg-slate-950 p-1.5 rounded';
  return <details className="rounded border border-slate-700 p-2">
    <summary className="cursor-pointer text-teal-200">{zh?'差分对布线':'Route differential pair'}</summary>
    <p className="text-slate-400 my-2">{zh?'填写完整网络名。每网两个未布线焊盘。支持平行错位和垂直转向。可在计划中添加 guide 换层点和 tune 同步调长。':
      'Use exact net names. Use two unrouted pads per net in parallel or perpendicular rows. Edit guide and tune in the plan for vias and paired lengthening.'}</p>
    <div className="grid grid-cols-2 gap-2">
      {labels.map((label,i) => <label key={label} className="min-w-0">{label}
        <input className={input} value={values[i]} onChange={e=>set(values.map((v,k)=>i===k ? e.target.value : v))}/>
      </label>)}
      <label>{zh?'铜层':'Layer'}<select className={input} value={layer} onChange={e=>side(e.target.value)}>
        <option>F.Cu</option><option>B.Cu</option>
      </select></label>
    </div>
    <label className="block my-2"><input type="checkbox" checked={search} onChange={e=>enable(e.target.checked)}/>
      {zh?' 对齐焊盘自动避障':' Automatic detour for aligned pads'}
    </label>
    {search && <>
      <p className="text-slate-400">{zh?'步长至少为线宽加边间距。横向偏移限 1–32 步。请复查板边、禁布区、弧线和铜区。':
        'Step ≥ width + gap. Allow 1–32 steps to either side. Review edges, keepouts, arcs and pours.'}</p>
      <div className="grid grid-cols-2 gap-2">
        {(zh?['步长 mm','最大偏移 mm','障碍间距 mm']:['Step mm','Max offset mm','Obstacle clearance mm']).map((label,i)=>
          <label key={i} className="min-w-0">{label}
            <input className={input} value={options[i]} onChange={e=>{const next=options.slice() as typeof options;next[i]=e.target.value;update(next)}}/>
          </label>)}
      </div>
      <label className="block my-2"><input type="checkbox" checked={switching} onChange={e=>allow(e.target.checked)}/>
        {zh?' 允许成对通孔自动换层':' Allow automatic paired through vias'}
      </label>
      {switching && <div className="grid grid-cols-3 gap-2">
        {(zh?['备用铜层','孔盘直径 mm','钻孔 mm']:['Alternate layer','Via size mm','Drill mm']).map((label,i)=>
          <label key={i} className="min-w-0">{label}
            <input className={input} value={via[i]} onChange={e=>{const next=via.slice() as typeof via;next[i]=e.target.value;change(next)}}/>
          </label>)}
        <p className="col-span-3 text-slate-400">{zh?'步长至少为孔盘直径与障碍间距之和的一半。':'Step must be at least half the sum of via size and obstacle clearance.'}</p>
      </div>}
    </>}
    <button className={btn+' mt-2'} disabled={!plan} onClick={()=>plan && prepare(plan)}>
      {zh?'填入差分对计划':'Prepare pair plan'}
    </button>
  </details>;
}

function EscapeForm({ zh, prepare }: { zh: boolean; prepare: (plan: object) => void }) {
  const [v, set] = useState(['', '', '', '', '', '', '']);
  const plan = escapePlan(v[0],v[1],v[2],v[3],v[4],v[5],v[6]);
  const labels = zh ? ['BGA 位号', '焊球编号', '逃逸铜层', '线宽 mm', '铜间距 mm', '孔盘直径 mm', '钻孔直径 mm']
    : ['BGA reference', 'Ball IDs', 'Escape layer', 'Trace width mm', 'Copper clearance mm', 'Via diameter mm', 'Drill mm'];
  return <details className="rounded border border-slate-700 p-2">
    <summary className="cursor-pointer text-teal-200">{zh?'BGA 扇出与逃逸':'BGA fanout and escape'}</summary>
    <p className="text-slate-400 my-2">{zh?'选 1–16 个圆形焊球，每网两个未布线焊盘。选择与焊球不同的铜层，按板厂规则填写尺寸。':
      'Choose 1–16 circular balls, two unrouted pads per net. Use a different layer from the balls and supply fab dimensions.'}</p>
    <div className="grid grid-cols-2 gap-2">
      {labels.map((label,i)=><label key={i} className="min-w-0">{label}
        <input className="block w-full bg-slate-950 p-1.5 rounded" placeholder={['U1','C5, H6','In1.Cu'][i]}
          value={v[i]} onChange={e=>set(v.map((a,k)=>k===i?e.target.value:a))}/>
      </label>)}
    </div>
    <button className={btn+' mt-2'} disabled={!plan} onClick={()=>plan && prepare(plan)}>
      {zh?'填入扇出计划':'Prepare escape plan'}
    </button>
  </details>;
}

function TuningForm({ zh, prepare }: { zh: boolean; prepare: (plan: object) => void }) {
  const [fields, set] = useState(['', '', '1', '']);
  const plan = tuningPlan(fields[0], fields[1], fields[2], fields[3]);
  const labels = zh ? ['网络名（逗号分隔）', '目标 mm（留空取最长）', '弯折组数 1–8', '反向网络（可选）']
    : ['Nets (comma separated)', 'Target mm (blank for longest)', 'Bends 1–8', 'Reverse nets (optional)'];
  return <details className="rounded border border-slate-700 p-2">
    <summary className="cursor-pointer text-teal-200">{zh?'多网络蛇形等长':'Tune net lengths'}</summary>
    <p className="text-slate-400 my-2">{zh?'在已保存板上选择 2–8 条独立的双焊盘网络。只加长直线段。差分对请用同步调长。':
      'Use 2–8 independent two-pad nets on a saved board. Only extends straight segments. Use paired tuning for differential traces.'}</p>
    <div className="grid grid-cols-2 gap-2">
      {labels.map((label, i) => <label key={i} className="min-w-0">{label}
        <input className="block w-full bg-slate-950 p-1.5 rounded" value={fields[i]}
          onChange={e=>set(fields.map((v,k)=>i===k ? e.target.value : v))}/>
      </label>)}
    </div>
    <button className={btn+' mt-2'} disabled={!plan} onClick={()=>plan && prepare(plan)}>
      {zh?'填入等长计划':'Prepare tuning plan'}
    </button>
  </details>;
}

export function NativeEditor({lang, path, revision, initial, available, query, onSaved, canInsert, onInsert}: Props) {
  const zh = lang === 'zh-CN';
  const [text, edit] = useState(pretty(initial?.plan ?? (path ? {board:[{find:{kind:'footprint',limit:10}}]} : {create:{name:'Board',size:[60,40]}})));
  const [fixed, setFixed] = useState('');
  const [moving, setMoving] = useState('');
  const [anchor, setAnchor] = useState('');
  const [distance, setDistance] = useState('2');
  const placement=placementPlan(fixed,moving.trim(),anchor.trim(),Number(distance),true);
  const layoutFields: [string,string,(s:string)=>void,string][]=[
    [zh?'固定位号':'Fixed parts',fixed,setFixed,'U1, J1'],
    [zh?'目标距离 mm':'Target mm',distance,setDistance,'2'],
    [zh?'移动端焊盘':'Moving pad',moving,setMoving,'C1.1'],
    [zh?'锚点同网焊盘':'Anchor on same net',anchor,setAnchor,'U1.4'],
  ];
  const [help, setHelp] = useState<object>();
  const [busy, wait] = useState(false);
  const [error, fail] = useState('');
  const [preview, show] = useState<Preview>();
  const [note, setNote] = useState("");
  const [useInitial, keep] = useState(!!initial);
  const stale = useInitial && initial?.revision && initial.revision !== revision;
  async function run(task: () => Promise<void>) {
    wait(true);
    fail('');
    try { await task(); } catch(e) { fail(String(e)); } finally { wait(false); }
  }
  function reset() {
    if (preview?.proposal) void query({action:'discard',proposal:preview.proposal}).catch(()=>{});
    show(undefined);
    fail('');
  }
  function inspect(preflight=false) {
    void run(async () => {
      const current = JSON.parse(text);
      if(preflight && !current.plan_apply && !current.plan_check) throw new Error(zh?'请先载入分块示例或填写 plan_apply。':'Load the block example or supply plan_apply first.');
      const plan = preflight ? {plan_check:current.plan_apply??current.plan_check,expect:current.expect} : current;
      const base = plan.create || plan.describe || plan.pins || plan.plan_check ? {} : { path, revision };
      const data = await query<Preview>({action:'native', ...base, plan, note});
      show(data);
    });
  }
  function save() {
    if (!preview?.proposal || !preview.project) return;
    const project = preview.project;
    void run(async () => {
      try { await query({action:'publish',proposal:preview.proposal}); }
      finally { show(undefined); }
      onSaved(project);
    });
  }
  return <details open={initial ? true : undefined} className="rounded-lg border border-slate-700 bg-slate-900/50 p-2">
    <summary className="cursor-pointer text-teal-200 font-medium">{zh?'原生 KiCad 编辑':'Native KiCad editor'}{initial && (zh?' · 员工提案':' · Proposal')}</summary>
    {!available ? <p>{zh?'缺少原生编辑引擎':'Native engine unavailable'}</p> :
      <fieldset className="mt-2 space-y-2 min-w-0" disabled={busy}>
        <p className="text-amber-200">{zh?'只在副本执行。批准后另存 KiCad 10.99 草稿，旧版可能无法打开。生产文件需重新生成。':'Edits run on a copy. Approval saves a KiCad 10.99 draft. Older readers may fail. Regenerate manufacturing outputs.'}</p>
        {stale && <p className="text-red-300">{zh?'员工提案版本已过期，请重新提交。':'Stale proposal. Request a new plan.'}</p>}
        {!preview && <>
          <div className="flex gap-1 flex-wrap">
            <button className={btn} onClick={()=>{edit(pretty({create:{name:'Board',size:[60,40],layers:2}}));keep(false)}}>{zh?'新建工程':'New project'}</button>
            {path && <button className={btn} onClick={()=>{edit(pretty({board:[{find:{kind:'footprint',limit:10}}]}));keep(false)}}>{zh?'编辑当前工程':'Edit current project'}</button>}
            <button className={btn} onClick={()=>void run(async()=>{
              edit(pretty(await query({action:'native_example'}))); keep(false);
            })}>{zh?'新建四层示例':'New four-layer example'}</button>
            <button className={btn} onClick={()=>void run(async()=>{
              edit(pretty(await query({action:'native_example',index:1}))); keep(false);
            })}>{zh?'六层分块示例':'Six-layer block example'}</button>
            <button className={btn} onClick={()=>void run(async()=>{
              edit(pretty(await query({action:'native_example',index:2}))); keep(false);
            })}>{zh?'安装孔与选装件示例':'Mounting holes and DNP example'}</button>
            <button className={btn} onClick={()=>void run(async()=>{
              edit(pretty(await query({action:'native_example',index:3}))); keep(false);
            })}>{zh?'差分对测试板':'Differential pair coupon'}</button>
            <button className={btn} onClick={()=>void run(async()=>{
              edit(pretty(await query({action:'native_example',index:4}))); keep(false);
            })}>{zh?'换层与调长测试板':'Via and tuning coupon'}</button>
            <button className={btn} onClick={()=>void run(async()=>{
              edit(pretty(await query({action:'native_example',index:5}))); keep(false);
            })}>{zh?'BGA 逃逸测试板':'BGA escape coupon'}</button>
            <button className={btn} onClick={()=>void run(async()=>{
              edit(pretty(await query({action:'native_example',index:6}))); keep(false);
            })}>{zh?'差分避障测试板':'Pair detour coupon'}</button>
            {[7,8].map(index=><button key={index} className={btn} onClick={()=>void run(async()=>{
              edit(pretty(await query({action:'native_example',index}))); keep(false);
            })}>{index===7 ? (zh?'局部优化测试板':'Local placement coupon') : (zh?'自动换层测试板':'Automatic layer coupon')}</button>)}
            {path && <button className={btn} onClick={()=>{edit(pretty({audit:true})); keep(false)}}>{zh?'审查当前图纸':'Audit current design'}</button>}
            {path && <button className={btn} onClick={()=>{
              edit(pretty({board:[{import_netlist:{dry_run:true,match_mode:'uuid'}}]})); keep(false);
            }}>{zh?'预演同步 PCB':'Simulate PCB update'}</button>}
            {path && <button className={btn} onClick={()=>{
              edit(pretty({board:[{import_netlist:{dry_run:true,match_mode:'reference'}}]})); keep(false);
            }}>{zh?'按位号预演同步':'Preview sync by reference'}</button>}
          </div>
          {path && <details className="rounded border border-slate-700 p-2">
            <summary className="cursor-pointer text-teal-200">{zh?'整板自动布局':'Guided PCB placement'}</summary>
            <p className="text-slate-400 my-2">{zh?'适用于未布线、未铺铜的 PCB。先保存锚点位置。求解器可移动所有未固定器件，请核对每一处变动。':'Use a saved board before routing or pours. Position anchors first. Review all moves of unfixed parts.'}</p>
            <div className="grid grid-cols-2 gap-2">
              {layoutFields.map(([label,value,set,placeholder])=>
                <label className="min-w-0" key={label}>{label}<input className="block w-full bg-slate-950 p-1.5 rounded" value={value} placeholder={placeholder} onChange={e=>set(e.target.value)} /></label>)}
            </div>
            <button className={btn+' mt-2 mr-2'} onClick={()=>{edit(pretty({priorityPlacement:{fixed:names(fixed)}}));keep(false)}}>{zh?'识别去耦、时钟与电源关联':'Identify decoupling, clock and supply links'}</button>
            <button className={btn+' mt-2'} disabled={!placement} onClick={()=>{edit(pretty(placement));keep(false)}}>{zh?'填入布局预演计划':'Prepare placement dry run'}</button>
          </details>}
          {path && <BoardOptimization zh={zh} text={text} prepare={p=>{edit(pretty(p));keep(false)}}/>}
          {path && <LocalForm zh={zh} prepare={plan=>{edit(pretty(plan));keep(false)}}/>}
          {path && <EscapeForm zh={zh} prepare={plan=>{edit(pretty(plan));keep(false)}}/>}
          {path && <TuningForm zh={zh} prepare={plan=>{edit(pretty(plan));keep(false)}}/>}
          {path && <PairForm zh={zh} prepare={plan=>{edit(pretty(plan));keep(false)}}/>}
          {path && <p className="text-slate-400">{zh?'默认按 UUID 匹配。旧工程标识不一致时，先核对位号唯一性。预演后确认对应关系，再将 dry_run 改为 false 生成修改提案。':'Default matching uses UUIDs. Verify unique references before using them for legacy files. Review the dry run before setting dry_run to false to stage edits.'}</p>}
          <details>
            <summary className="cursor-pointer text-slate-400">{zh?'操作格式与示例':'Operations and examples'}</summary>
            <p className="my-1">{zh?'新建用 create，已有工程按 schematic、board 数组顺序执行。普通操作用毫米，分块图用 1.27 mm 网格。':'Use create for a new project. Supply schematic and board arrays in order. Ordinary operations use mm, blocks use a 1.27 mm grid.'}</p>
            {['pins','plan_check','plan_apply','audit','expect','constraints','add','find','set','delete','move','flip','import_netlist','place_board','priorityPlacement','search','stitch','place','place_footprint','check','corridor','route','routePair','escapeBga','tuneGroup','optimizeLocal','optimize','stackup','netclass','rule','refill','page_settings','title_block','lib_items','lib_item'].map(op=>
              <button className={btn+' text-xs mr-1 mt-1'} key={op} onClick={()=>void run(async()=>setHelp(await query<object>({action:'native',plan:{describe:op}})))}>{op}</button>)}
            {help && <pre className="text-xs max-h-64 overflow-auto whitespace-pre-wrap break-all">{pretty(help)}</pre>}
          </details>
          {/"plan_(apply|check)"\s*:/.test(text) && <p className="text-slate-300">{zh?'分块坐标以 1.27 mm 为一格，PCB 用 mm。示例料号仅用于演示。':'Block coordinates use 1.27 mm grid units. PCB uses mm. Example MPNs are placeholders.'}</p>}
          <textarea aria-label="KiCad JSON" rows={10} spellCheck={false} className="w-full bg-slate-950 border border-slate-700 rounded p-2 font-mono text-xs" value={text} readOnly={!!stale} onChange={e=>edit(e.target.value)} />
          <input value={note} maxLength={240} placeholder={zh?'版本说明（可选）':'Version note (optional)'} onChange={e=>setNote(e.target.value)} className="w-full rounded border border-slate-700 p-1.5 bg-slate-950"/>
          {canInsert && <button className={btn} disabled={!!stale} onClick={()=>{
            void run(async()=>{
              const plan=JSON.parse(text);
              onInsert((zh?'请核实下列参考计划，使用 Backplane 原生 KiCad 编辑并以 hardware-edit 代码块提交完整请求，等待审核。':'Check this reference plan. Use native KiCad and submit the full request in a hardware-edit fence for review.')+'\n'+pretty({action:'native',...(plan.create?{}:{path,revision}),plan}));
            });
          }}>{zh?'请员工设计':'Request design'}</button>}
          {/"plan_(apply|check)"\s*:/.test(text) && <button className={btn} disabled={!!stale} onClick={()=>inspect(true)}>{zh?'仅预检原理图':'Check blocks only'}</button>}
          <button className={btn+' text-teal-200'} disabled={!!stale} onClick={()=>inspect()}>{zh?'执行并预览':'Run and preview'}</button>
        </>}
        {busy && <p role="status">{zh?'正在处理…':'Working…'}</p>}
        {error && <p role="alert" className="text-red-300 break-all">{error}</p>}
        {preview && <NativeReview {...{lang,preview,reset,save}} prepare={p=>{reset();edit(pretty(p));keep(false)}} applyLayout={()=>{const p=JSON.parse(text);p.board[0].dry_run=false;reset();edit(pretty(p))}} onInsert={canInsert?onInsert:undefined}/>}
      </fieldset>}
  </details>;
}

export function NativeReview({lang,preview,reset,save,onInsert,applyLayout,prepare}: {
  prepare?:(plan:object)=>void;
  lang:Lang; preview:Preview; reset:()=>void; save:()=>void; applyLayout?:()=>void; onInsert?:(text:string)=>void;
}){
  const zh=lang==='zh-CN';
  const flags = (keys: AssemblyFlag[] | null) => keys?.map(k => assemblyLabel(k, zh)).join(' · ') || '—';
  const [index,select]=useState(()=>Math.max(0,preview.views?.findIndex(v=>!v.before && v.board)??0));
  const view=preview.views?.[index];
  const summary={...preview,views:undefined,proposal:undefined};
  const {operations,pcb,intent}=preview;
  const layout=operations?.board?.results?.find(r=>r?.engine==='bp-placement');
  const detail=(row:unknown[])=>row.map(v=>v===null?(zh?'无法核实':'unknown'):typeof v==='number'?+v.toFixed(4):Array.isArray(v)?JSON.stringify(v):String(v)).join(' · ');
  return <>
          {preview.status==='blocked' && <p role="alert" className="text-rose-300">{zh?'预检、布线或约束未通过，未生成可批准的版本。':'Preflight, routing or constraints failed. Nothing staged.'}</p>}
          <BoardResultsView zh={zh} result={preview} prepare={prepare}/>
          <RoutingReview zh={zh} local={preview.local} escape={preview.escape} pair={preview.pair} tuning={preview.tuning} routing={preview.routing} signals={pcb?.signals}/>
          {([['planning',operations?.planning],['audit',operations?.audit]] as const).map(([key,c])=>{
            if(!c || (key==='audit' && !c.sheets && !c.skipped?.length)) return null;
            const n=Object.values(c.counts).reduce((a,b)=>a+b,0);
            return <details key={key} open={n>0 || key==='planning' || !!c.skipped?.length}>
              <summary className="cursor-pointer">{key==='planning'?(zh?'分块预检':'Block checks'):(zh?'图纸几何审查':'Drawing audit')} · {key==='planning'?c.paper:c.sheets+(zh?' 张图':' sheets')} · {n} {zh?'项发现':'findings'}</summary>
              {c.blocks && <p className="text-teal-300">{c.blocks.map(b=>b.title).join(' · ')} · {c.parts} {zh?'个器件':'parts'}</p>}
              {!!c.skipped?.length && <p className="text-amber-300 break-all">{zh?'未检查':'Skipped'} · {c.skipped.join(', ')}</p>}
              {c.findings.map((group,i)=><div key={i} className="my-1 break-words">
                <p className={group.advice?'text-slate-300':'text-amber-300'}>{group.kind}</p>
                {group.items.map((item,j)=><p key={j}>{item.message}</p>)}
                {group.fix && <p className="text-slate-400">{group.fix}</p>}
              </div>)}
              {c.more && <p>+{c.more}</p>}
            </details>;
          })}
          {intent && <div className={intent.matched?'text-teal-300':'text-rose-300'}>
            <p>{zh?'预期网表':'Expected nets'} · {intent.expected} · {intent.matched?(zh?'匹配':'matched'):(zh?'差异':'differences')+' '+intent.total}</p>
            {intent.issues.map((r,i)=><p key={i}>{detail(r)}</p>)}
          </div>}
          {layout && <div className="space-y-1">
            <p>{zh?'整板布局':'Placement'} · {layout.fixed} {zh?'固定':'fixed'} · {layout.moves} {zh?'移动':'moves'}</p>
            <p>{zh?'几何检查':'Geometry'} · {layout.strict_geometry_pass?'✓':'⚠'} · {zh?'距离未满足':'Proximity violations'} {layout.proximity_violations}</p>
            {!!layout.boundary?.length && <p className="text-amber-200">{zh?'板边待核实':'Check boundary'} · {layout.boundary.join(', ')}</p>}
            {layout.proposed?.map(p=><p key={p.ref}>{detail([p.ref,...p.at,p.rot+'°'])}</p>)}
            {applyLayout && layout.dry_run && layout.moves>0 && <button className={btn} onClick={applyLayout}>{zh?'转为布局修改计划':'Prepare placement edit'}</button>}
          </div>}
          {pcb && !layout?.dry_run && <details open={pcb.total>0 || pcb.moved>0}>
            <summary className="cursor-pointer">PCB · {pcb.layers} {zh?'层':'layers'} · {pcb.vias} {zh?'过孔':'vias'} · {pcb.filled}/{pcb.zones} {zh?'已填充铜区':'filled zones'}</summary>
            <p>{pcb.footprints} {zh?'封装':'footprints'} · {pcb.segments} {zh?'直线':'segments'} · {pcb.arcs} {zh?'圆弧':'arcs'}</p>
            <p>{zh?'各层线段总长（仅直线）':'Segments only'} · {Object.entries(pcb.lengthMm).map(([l,n])=>l+' '+n.toFixed(2)+' mm').join(' · ')}</p>
            <p>{zh?'位置变化或移除':'Moves or removals'} · {pcb.moved}</p>
            {pcb.moves.map((r,i)=><p key={i}>{detail(r)}</p>)}
          </details>}
          {!!pcb?.assemblyChanged && !layout?.dry_run && <details open className="text-amber-200">
            <summary className="cursor-pointer">{zh?'装配标记变化':'Assembly flag changes'} · {pcb.assemblyChanged}</summary>
            {pcb.assemblyChanges.map(([ref,from,to])=><p key={ref} className="break-words">{ref} · {flags(from)} → {flags(to)}</p>)}
            {pcb.assemblyChanged > pcb.assemblyChanges.length && <p>{zh?'仅显示前 40 项':'Showing first 40 changes'}</p>}
          </details>}
          {!!pcb?.checks && !layout?.dry_run && <div className={pcb.total?'text-rose-300':'text-teal-300'}>
            <p>{zh?'布局布线约束':'PCB constraints'} · {pcb.checks-pcb.total}/{pcb.checks}</p>
            {pcb.issues.map((r,i)=><p key={i}>{detail(r)}</p>)}
          </div>}
          {layout?.dry_run && <p className="text-slate-400">{zh?'预演未落图。下方 ERC、DRC 如有显示，针对原工程。转为修改计划后重新执行以检查新布局。':'Dry run only. Any ERC or DRC below covers the saved board. Run the edit plan to check the proposed positions.'}</p>}
          {view && <>
            <select className="w-full bg-slate-950 p-1.5 rounded" value={index} onChange={e=>select(Number(e.target.value))}>
              {preview.views?.map((v,i)=><option key={i} value={i}>{v.before?(zh?'修改前':'Before'):(zh?'提案':'Proposal')} · {v.name}</option>)}
            </select>
            <Plot lang={lang} key={index} title={view.name} board={view.board} svg={view.svg}/>
            {preview.partialViews && <p>{zh?'仅显示部分图页':'Some views omitted'}</p>}
          </>}
          {preview.project && <p className="break-all text-slate-400">{preview.project}</p>}
          {!!preview.omitted?.length && <p className="text-amber-300 break-all">{zh?'不再沿用':'Not carried over'} · {preview.omitted.join(', ')}</p>}
          {(['erc','drc'] as const).map(k=>{
            const c=preview[k];
            return c && <details key={k}>
              <summary className={'cursor-pointer '+(c.errors?'text-red-300':'text-slate-200')}>{k.toUpperCase()} {c.schematic_parity_checked && (zh?'+ 一致性':'+ parity')} · {c.errors} {zh?'错误':'errors'} · {c.warnings} {zh?'警告':'warnings'} · {c.excluded} {zh?'排除':'excluded'}</summary>
              {c.rows.map((r,i)=><p key={i} className="break-words">{r.join(' ')}</p>)}
              {c.total>c.rows.length && <p>{c.rows.length} / {c.total}</p>}
            </details>;
          })}
          {(['netlist','bom'] as const).map(k=>{
            const delta=preview[k];
            return delta && <details key={k}>
              <summary className="cursor-pointer">{k==='bom'?'BOM':zh?'器件与网络':'Parts and nets'} · +{delta.added.count} / −{delta.removed.count}</summary>
              {(['removed','added'] as const).map(side=>delta[side].rows.map((r,i)=>
                <p key={side+i} className={'break-all '+(side==='added'?'text-teal-300':'text-rose-300')}>{side==='added'?'+ ':'− '}{r.join(' ')}</p>))}
            </details>;
          })}
          <details open={!preview.proposal && !operations?.planning && !pcb && !layout}><summary className="cursor-pointer">{zh?'操作与回读结果':'Operations and results'}</summary>
            <pre className="text-xs overflow-auto max-h-72 whitespace-pre-wrap break-all">{pretty(summary)}</pre>
          </details>
          <div className="flex flex-wrap gap-1">
            <button className={btn} onClick={reset}>{preview.proposal?(zh?'拒绝并返回':'Reject and return'):(zh?'返回编辑':'Back to editor')}</button>
            {onInsert && <button className={btn} onClick={()=>onInsert(pretty({status:preview.status,search:preview.search,stitch:preview.stitch,placementGuide:preview.placementGuide,routing:preview.routing,local:preview.local,pair:preview.pair,intent,pcb,planning:operations?.planning,audit:operations?.audit,layout,erc:preview.erc,drc:preview.drc,operations:!pcb&&!operations?.planning?operations:undefined}).slice(0,6000))}>{zh?'插入报告摘要':'Insert report excerpt'}</button>}
            {preview.proposal && <button className={btn+' bg-teal-900 text-teal-100'} onClick={save}>{zh?'批准并另存草稿':'Approve and save draft'}</button>}
          </div>
  </>;
}
