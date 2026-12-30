import { FirmwareReview } from './FirmwareReview';
import { PowerReview } from './PowerReview';
import type { MosfetReport } from '../mosfetReview';
import type { I2cReport } from '../i2cReview';
import { powerKey, type ReviewPlan, type PowerReport } from '../powerReview';
import { SolidEditor } from './SolidEditor';
import { lazy, Suspense, useEffect, useRef, useState, type ReactNode } from 'react';
import { BomEditor, PartTools } from './PartTools';
import { ComponentLibrary } from './ComponentLibrary';
import type { LibraryStats, PartsReport } from '../componentReport';
import { DesignIssues, IssueForm, useIssues } from './DesignIssues';
import { ProbeTools, type Destination } from './ProbeTools';
import { ReviewSummary, BatchSummary, label } from './ReviewSummary';
import { reviewReference, reviewRows, reviewChanged, type BatchAudit, type G431Screen, type UsbPort, type ReviewCounts } from '../designReview';
import { marker, regionMatches, uniqueHit, type DrawingView, type Issue, type Probe, type SaveIssue } from '../designReview';
import { Plot } from './HardwarePlot';
import { NativeEditor } from './NativeEditor';
import { factoryPlan, type Factory } from '../factory';
import { HardwareDelivery, FactorySummary } from './HardwareDelivery';
import type { Message } from '@airoom/sdk/types';
import { RefreshCw } from 'lucide-react';
import type { PluginSession } from '@airoom/sdk/workspace';
import { boardModel } from '../boardModel';
import { HardwareEnclosure } from './HardwareEnclosure';
import { BoardPreview } from './BoardPreview';
import { HardwareVersions, type Version } from './HardwareVersions';
import { simulationTemplate, compareFindings, inspectDesign, matchProject, hardwareTargets, type HardwareTarget, type Design } from '../hardware';
import { getT, type Lang } from '@airoom/sdk/i18n';

import {WavePlot,RouteEditor,type Wave} from './HardwareEngineering';
const HardwareGlb=lazy(()=>import('./HardwareGlb'));
type Props = {
  messages: Message[];
  target?: HardwareTarget;
  completed?: string;
  lang: Lang;
  session: PluginSession;
  workspaceId: string;
  roomId: string | null;
  canInsert: boolean;
  onInsert: (text: string) => void;
  renderMap: (design: Design, name: string, focus?:string, jump?:(ref:string)=>void) => ReactNode;
};
type Scan = { engines?:{native?:boolean;backplane:boolean; solidcraft:boolean; cad?:boolean; copper:boolean}; versions?: Version[]; projects: string[]; version: string | null; partial: boolean };
type Project = {
  native?:boolean;hasBatch?:boolean; batchRevision?:string; blueprint?: boolean; revision: string; board?: string; schematic?: string; issues: string[];
  pages: { path: string; name: string }[];
};
type Report = Partial<Omit<PartsReport, 'summary'>> & BatchAudit & {
  summary?: PartsReport['summary'] | ReviewCounts;
  g431?: G431Screen[];
  usbC?: UsbPort[];
  mosfet?: MosfetReport;
  firmwareRevision?: string;
  firmware?: import('../boardOptimization').FirmwareReport;
  mosfetRevision?: string;
  i2c?: I2cReport;
  i2cRevision?: string;
  power?: PowerReport;
  powerRevision?: string;
  factory?:Factory;
  indexStats?:LibraryStats;
  tables?:string[][];
  placementRotation?:boolean;
  waves?:Wave[]; scope?:string; ports?:string[];
  delta?: ReturnType<typeof compareFindings>;
  revision?:string;
  version?:string;
  rows: string[][]; columns?: string[]; components?: number; nets?: number;
  profile?:string;origin?:string;asOf?:string;glb?:string; included?:number; status?:string; checks?:[string,string,number?,number?,number?][]; checkedAt?:string;
  pads?:number; layers?:number; plated?:number; npth?:number; files?:Record<string,string>;
  skippedLibraries?:number; schematic_parity_checked?:boolean; ipcVersion?:string; ngspice?:string;
  bundledMatches?:number; partial?:boolean;
  errors?: number; warnings?: number; excluded?: number;
};
type Drawing = { svg: string; names: string[]; drawing:string; index:number; spot?:ReturnType<typeof marker>; selected?:string };
type View = { model: ReturnType<typeof boardModel> } | { design: Design; path: string } | Drawing | Report;
type Action = 'components' | 'electrical' | 'route' | 'batch' | 'production' | 'models' | 'review' | 'ipc' | 'simulate' | 'library' | 'fabrication' | 'evidence' | 'enclosure' | 'assembly' | 'versions' | 'source' | 'front' | 'back' | 'schematic' | 'bom' | 'netlist' | 'erc' | 'drc';
const button = 'inline-flex items-center justify-center gap-1 p-1.5 rounded border border-slate-700 hover:bg-slate-800 cursor-pointer';
const select = 'min-w-0 w-full rounded border border-slate-700 bg-slate-900 px-2 py-1.5';

function Rows({ lang, report, insert, locate, save, budget }: { budget?:(plan?:ReviewPlan)=>void; save?:SaveIssue; locate?:(ref:string)=>void; lang: Lang; report: Report; insert?: (row: string) => void }) {
  const t = getT(lang);
  const zh=lang==='zh-CN';
  const status=(key:string)=>zh ? ({matched:'连接匹配',failed:'失败',skipped:'未执行',incomplete:'未完成',clear:'未发现问题',findings:'有待核对项'} as Record<string,string>)[key]??key : key;
  const [term, filter] = useState('');
  const [limit, setLimit] = useState(60);
  const [source, setSource] = useState('');
  const [severity, setSeverity] = useState('');
  const counts = report.summary && 'unverified' in report.summary ? report.summary : undefined;
  const rows = reviewRows(report.rows, term, source, severity);
  return <div className="space-y-2">
    {!!report.waves?.length && <WavePlot waves={report.waves} zh={zh}/>}
    {report.ngspice && <p className="text-amber-200">{report.scope?.startsWith('schematic')?(zh?'原理图网表 · 使用输入的器件模型':'Schematic connectivity · supplied device models'):(zh?'独立测试电路':'Standalone circuit')} {report.ports?.join(', ')}</p>}
    {report.glb && <>
      <Suspense fallback={t.hwWait}><HardwareGlb lang={lang} data={report.glb}/></Suspense>
      <p className="text-amber-200">{zh?'已载入 STEP 模型':'STEP models included'} · {report.included}
        {zh?'。未关联模型的器件在此视图中缺失。':' · Parts without models are omitted.'}</p>
    </>}
    {report.factory && <FactorySummary report={report.factory} zh={zh}/>}
    {report.checks && counts && <>
      <ReviewSummary {...{zh, counts, source, severity, locate, insert}} findings={report.rows} ports={report.usbC} devices={report.g431} checks={report.checks}
        select={(src, level) => { setSource(src); setSeverity(level); setLimit(60); if (!src && !level) filter(''); }}/>
      {budget && (report.power || report.i2c || report.mosfet) && <PowerReview mosfet={report.mosfet} i2c={report.i2c} zh={zh} report={report.power} findings={report.rows} run={budget} locate={locate}/>}
      <p className="text-slate-400">{report.revision?.slice(0,10)} · {report.checkedAt && new Date(report.checkedAt).toLocaleString(lang)} · {zh?'未完整执行':'Incomplete checks'} {counts.incomplete}</p>
      <p className="text-slate-400">{zh?'自动筛查。手册判断、人工批注、实物与装配验收需单独复核。':'Automated checks. Review datasheets, annotations, assembly and physical tests separately.'}</p>
    </>}
    {report.checks && !counts && <div className="bg-slate-900 p-2 space-y-1 rounded">
      {report.checks.map(([name,key,count,pads,nets])=><div key={name} className="flex justify-between">
        <strong>{name==='DFM'?(zh?'工程 DFM':'Project DFM'):name}</strong><span className={['matched','clear'].includes(key)?'text-teal-300':'text-amber-200'}>
          {status(key)} {pads ? pads+' pads · '+nets+' nets' : count || ''}</span></div>)}
      <p className="text-slate-400">{report.checkedAt && new Date(report.checkedAt).toLocaleString(lang)}</p></div>}
    {report.delta && <details className="text-slate-300">
      <summary className="cursor-pointer">{zh?'与上次完整 ERC / DRC 对比':'Since previous complete ERC / DRC'}</summary>
      <p>{zh?'新增':'New'} · {report.delta.added.length} {report.delta.added.join(', ')}</p>
      <p>{zh?'本次未再报告':'No longer reported'} · {report.delta.absent.length} {report.delta.absent.join(', ')}</p>
    </details>}
    {report.status && <div className="rounded border border-slate-700 p-2 space-y-1">
      <strong className={report.status==='matched'?'text-teal-300':'text-amber-200'}>{status(report.status)}</strong>
      {!!report.layers && <p>{report.layers} Cu · {report.pads} pads · {report.nets} nets · {report.plated} PTH · {report.npth} NPTH</p>}
      <details><summary className="cursor-pointer">SHA-256</summary>{Object.entries(report.files??{}).map(([name,hash])=>
        <p key={name} className="break-all font-mono">{name} · {hash}</p>)}</details>
    </div>}
    {report.profile && <div className="space-y-1 text-slate-400">
      <p className="break-all">{report.profile} · {report.origin ?? (zh?'未配置':'Not configured')} {report.asOf}</p>
      <p>{zh?'本地库存快照，按单板核对。检查线宽、孔径及直线段总长。贴装表需使用 KiCad 绝对坐标、毫米、Y 轴反向。':'Local stock for one board. Width, drill and straight trace totals. KiCad absolute placement in mm with inverted Y.'}</p>
      <p className={report.placementRotation?'':'text-amber-200'}>{report.placementRotation
        ? (zh?'已按 KiCad 的 Rot 列检查角度，贴片机角度约定与极性仍需复核。':'Checked KiCad Rot values. Confirm machine conventions and polarity separately.')
        : (zh?'没有贴装表或缺少 Rot 列，角度与极性未核对。':'Placement CSV or Rot column unavailable. Rotation and polarity unchecked.')}</p>
    </div>}
    {report.batchRevision && <BatchSummary zh={zh} batchRevision={report.batchRevision} drills={report.drills} gerbers={report.gerbers}/>}
    {!counts && !report.batchRevision && !report.profile && (report.status || report.checks) && <p className="text-slate-400">{zh?'按当前工程重新导出铜层和钻孔，与原理图网表比对。未验证已交付批次、装配或实物。':'Fresh export against schematic. Existing batches, assembly and physical boards unchecked.'}</p>}
    {report.ipcVersion && <p className="text-teal-200">Backplane KiCad {report.ipcVersion} {report.ngspice && '· ngspice '+report.ngspice}</p>}
    {report.partial && <p className="text-amber-200">{zh?'仅展示前 60 个标准库匹配项，请缩小范围。':'First 60 bundled matches only. Narrow the search.'}</p>}
    {report.errors !== undefined && <>
      <div className="flex flex-wrap gap-2 font-medium">
        <span className="text-red-300">{t.hwErrors} {report.errors}</span>
        <span className="text-amber-300">{t.hwWarnings} {report.warnings}</span>
        <span>{t.hwExcluded} {report.excluded}</span>
      </div>
      <p className="text-slate-400">{t.hwCheckScope} {report.schematic_parity_checked && '+ '+t.hwParity}</p>
      {!!report.skippedLibraries && <p className="text-amber-200">{zh?'跳过库':'Skipped libraries'} · {report.skippedLibraries}</p>}
    </>}
    {report.components !== undefined && <p>{t.hwSymbols} {report.components} · {t.hwNets} {report.nets}</p>}
    <input type="search" placeholder={t.hwRows} value={term} className={select}
      onChange={e => { filter(e.target.value); setLimit(60); }} />
    <div className="text-slate-400">{rows.length} {t.hwResults} {insert && ' · ' + t.hwInsert}</div>
    <div className="divide-y divide-slate-800">
      {rows.slice(0, limit).map((row, i) => {
        const fields = row.map((s, j) => report.columns ? report.columns[j] + ' ' + s : s).filter(Boolean);
        const ref = locate && (counts ? reviewReference(row) : row.join(' ').match(/(?:^|\s)([A-Z]{1,5}\d+)(?=\s|[.,:]|$)/)?.[1]);
        const visible = counts || report.drills ? fields.map((s,j)=> j < (counts ? 3 : 1) || (row[0]==='Evidence' && j===5) ? label(s,zh) : s) : fields;
        return <div key={JSON.stringify([i,row])}>{ref && <button type="button" className="text-teal-300 cursor-pointer mt-1" onClick={()=>locate?.(ref)}>⌖ {ref}</button>}
        {save && ref && <details className="my-1">
          <summary className="cursor-pointer text-slate-400">{zh?'跟踪问题':'Track issue'}</summary>
          <IssueForm zh={zh} anchor={{ref}} save={save} initial={fields.join(' · ')}/>
        </details>}
        <button className="w-full text-left py-2 enabled:hover:bg-slate-800 enabled:cursor-pointer break-all"
          disabled={!insert} title={insert ? t.hwInsert : undefined} onClick={() => insert?.(fields.join(' · '))}>
          <div className={'font-medium '+(row[1]==='error'?'text-red-300':row[1]==='warning'?'text-amber-200':'text-teal-200')}>{visible.slice(0, 2).join(' · ')}</div>
          {counts || report.drills ? <span className="flex flex-wrap gap-x-2 text-slate-300">
            {visible.slice(2).map((s,n)=><span key={n} className={String(s).startsWith('#')?'text-slate-400 font-mono':''}>{s}</span>)}
          </span> : visible.slice(2).join(' · ')}
        </button></div>;
      })}
    </div>
    {rows.length > limit && <button className={button} onClick={() => setLimit(limit + 60)}>+60</button>}
  </div>;
}

export function HardwareProject({ session, completed, target, messages, lang, workspaceId, roomId, canInsert, onInsert, renderMap }: Props) {
  const t = getT(lang);
  const zh=lang==='zh-CN';
  const [focus,setFocus]=useState('');
  const [search,setSearch]=useState('');
  const [profile,setProfile]=useState('{}');
  const [circuit,setCircuit]=useState('{"parts":[["V",1,0,5],["R",1,2,1000],["R",2,0,1000]],"sweep":[0.9,1,1.1]}');
  const [follow,setFollow]=useState(false);
  const [autoReview, setAutoReview]=useState(false);
  const reviewInputs = useRef<{key:string;plan:ReviewPlan} | null>(null);
  const previousReview=useRef<{key:string;report:Report} | null>(null);
  const [stale,outdated]=useState(false);
  const [scan, setScan] = useState<Scan>();
  const [path, choose] = useState('');
  const [preset, setPreset] = useState('');
  const [project, inspect] = useState<Project>();
  const [action, selectTab] = useState<Action>('source');
  const [index, selectPage] = useState(0);
  const [view, display] = useState<View>();
  const [busy, wait] = useState(false);
  const [error, fail] = useState('');
  const sequence = useRef(0);
  const query = <T,>(request: Record<string, unknown>) => session.request<T>('project', request);

  const issues=useIssues(JSON.stringify([workspaceId,roomId]),query,path,project?.revision);

  async function load(refresh: boolean, file: string, tab: Action = 'source', page?: number, explicit = false, ref='', run=false, hit?:string[], issue?:Issue, factory=preset) {
    const id = ++sequence.current;
    wait(true);
    setFocus(ref);
    outdated(false);
    fail('');
    display(undefined);
    selectTab(tab);
    let info = project;
    try {
      if (refresh) {
        inspect(undefined);
        setScan(undefined);
        const result = await query<Scan>({ action: 'discover' });
        if (sequence.current !== id) return;
        setScan(result);
        const matched = matchProject(result.projects, file);
        if (explicit && file && !matched) {
          setPreset('');
          choose('');
          fail(t.hwMissingDelivery + ' ' + file);
          return;
        }
        file = matched ?? (result.projects.length === 1 ? result.projects[0] : '');
        if (!matched) { tab = 'source'; page = undefined; }
      }
      if (refresh || path !== file || !info) {
        if (file!==path) {factory="";setPreset("");reviewInputs.current=null;}
        choose(file);
        inspect(undefined);
        if (!file) return;
        info = await query<Project>({ path: file, action: 'inspect' });
        if (sequence.current !== id) return;
        inspect(info);
      }
      if (((tab === 'assembly' || tab === 'enclosure') && !info.board) || (info.issues.length && tab !== 'assembly')) tab = 'source';
      selectTab(tab);
      const idx = page ?? (tab === 'source' && info.schematic || tab === 'versions' && !info.board ? 1 : 0);
      selectPage(idx);
      if((tab==='simulate'||tab==='electrical') && !run) return;
      if (reviewInputs.current && reviewInputs.current.key!==powerKey(workspaceId,roomId,file,info.revision)) reviewInputs.current=null;
      const budget = tab==='review' ? reviewInputs.current?.plan : undefined;
      const result = await query<Drawing | Report | { source: string; path: string }>({
        action: tab === 'enclosure' || tab === 'assembly' || tab === 'versions' ? 'source' : tab, path: file, revision: info.revision, index: idx,
        query: tab==='library'?search:tab==='schematic'?ref:'', plan: tab==='simulate'?JSON.parse(circuit):tab==='electrical'?JSON.parse(profile):tab==='production'?factoryPlan(factory):budget,
      });
      if (sequence.current !== id) return;
      if ('svg' in result) {
        selectPage(result.index);
        if(issue && !regionMatches(issue,info.revision,tab,result.index,result.names[result.index]??'',result.drawing))
          throw Error(zh?'图纸内容或页序已改变，请重新核对位置':'Drawing or page order changed. Check location again.');
        const spot=hit?marker(result.svg,hit):undefined;
        if(hit&&!spot)throw Error(zh?'无法确认图纸坐标':'Cannot verify drawing coordinates');
        display({...result,spot,selected:issue?.id});
      }
      else if (tab==='bom' && ref && 'rows' in result) {
        const rows=result.rows.filter(r=>r[0].split(/[,\s]+/).includes(ref));
        if(!rows.length)throw Error(zh?'BOM 中没有该位号':'Reference not found in BOM');
        display({...result, rows});
      }
      else if (tab==='components' && ref && 'rows' in result && !result.rows.some(r=>r[0]===ref)) {
        throw Error(zh?'在装器件清单中没有该位号':'Reference not found in fitted BOM');
      }
      else if ('source' in result && (tab === 'assembly' || tab === 'enclosure')) display({ model: boardModel(result.source,ref) });
      else if ('source' in result) {
        const design=inspectDesign(result.source);
        if(ref && design.parts.filter(p=>p.ref===ref).length!==1)throw Error(zh?'位号缺失或不唯一':'Reference missing or ambiguous');
        display({design,path:result.path});
      }
      else if (tab==='review' && 'rows' in result) {
        const key=JSON.stringify([workspaceId,roomId,file,result.version]);
        const previous=previousReview.current;
        const delta=previous?.key===key ? compareFindings(previous.report,result) : undefined;
        previousReview.current={key,report:result};
        display({...result,delta});
      } else display(result);
    } catch (e) {
      if (sequence.current === id) fail(String(e));
    } finally {
      if (sequence.current === id) wait(false);
    }
  }

  useEffect(() => {
    setPreset("");
    setAutoReview(false);
    previousReview.current=null;
    reviewInputs.current=null;
    const recent = messages.slice(-20).reverse().find(m => m.sender_kind === 'agent');
    const hint = recent && hardwareTargets(recent).find(item => item.file && !item.change);
    const requested = target?.file ?? hint?.file ?? '';
    void load(true, requested, target?.enclosure ? 'enclosure' : target?.change ? 'versions' : 'source',
      requested.endsWith('.kicad_pcb') ? 0 : undefined, !!target?.file);
    return () => { sequence.current++; };
  }, [workspaceId, roomId]);

  const lastCompleted = useRef(completed);
  useEffect(() => {
    if (!completed || lastCompleted.current === completed || busy) return;
    const timer = window.setTimeout(async () => {
      lastCompleted.current = completed;
      const message = messages.find(m => m.id === completed);
      const delivered = message && hardwareTargets(message).find(item => item.file);
      const id = sequence.current;
      try {
        const next = await query<Scan>({ action: 'discover' });
        if (id !== sequence.current) return;
        setScan(next);
        const added = next.projects.filter(p => !scan?.projects.includes(p));
        const match = delivered && matchProject(next.projects, delivered.file);
        const selected = match ?? (added.length === 1 ? added[0] : path);
        if (!selected) return;
        if (selected !== path || !next.projects.includes(path)) {
          if (action !== 'versions' && action !== 'enclosure') void load(true, selected);
          return;
        }
        const info = await query<Project>({ action: 'inspect', path });
        if (id === sequence.current && project?.revision !== info.revision) {
          if (action === 'versions' || action === 'enclosure') fail(t.hwOutdated);
          else void load(true, path, action, index);
        }
      } catch (e) {
        if (id === sequence.current) fail(String(e));
      }
    }, 450);
    return () => window.clearTimeout(timer);
  }, [completed, busy, path, action, index]);

  const batchRevision=view && 'rows' in view ? view.batchRevision:undefined;
  useEffect(()=>{
    if(!project || busy || stale || !path) return;
    let active=true, checking=false;
    const timer=window.setInterval(async ()=>{
      if(document.hidden || checking)return;
      checking=true;
      try{
        const info=await query<Project>({action:'inspect',path,index:typeof batchRevision==='string'?1:0});
        if(active && (info.revision!==project.revision || reviewChanged(batchRevision,info.batchRevision))) {
          if(follow && ['source','front','back','schematic','assembly'].includes(action) && !info.issues.length) void load(true,path,action,index);
          else if(autoReview && action==='review' && !info.issues.length) void load(true,path,'review');
          else outdated(true);
        }
      }catch{if(active)outdated(true)}
      finally{checking=false}
    },5000);
    return ()=>{active=false;window.clearInterval(timer)};
  },[path,project,busy,stale,workspaceId,roomId,batchRevision,action,autoReview,follow]);

  async function fromSchematic(){
    if(!project || stale)return;
    const id=++sequence.current;
    wait(true);fail('');display(undefined);
    try{
      const result=await query<Report>({action:'netlist',path,revision:project.revision});
      if(sequence.current===id)setCircuit(JSON.stringify(simulationTemplate(result.rows),null,1));
    }catch(e){if(sequence.current===id)fail(String(e))}
    finally{if(sequence.current===id)wait(false)}
  }

  async function searchStandard(){
    const id=++sequence.current;
    wait(true);fail('');display(undefined);selectTab('library');outdated(false);
    try {
      const result=await query<Report>({action:'library',query:search});
      if(id===sequence.current)display(result);
    } catch(e){if(id===sequence.current)fail(String(e))}
    finally{if(id===sequence.current)wait(false)}
  }

  function locate(ref:string,board:boolean) {
    return probe(ref,board&&project?.board?'pcb':'source');
  }

  async function probe(ref:string,dest:Destination) {
    if(!project || stale || !ref)return;
    if(dest==='bom'||dest==='components')return load(false,path,dest,0,false,ref);
    const id=++sequence.current;
    wait(true);
    fail('');
    try {
      const result=await query<Probe>({action:'cross_probe',path,revision:project.revision,plan:{ref}});
      if(sequence.current!==id)return;
      const hit=uniqueHit(result,dest!=='source'&&dest!=='plot');
      if(!hit)throw Error(zh?'该视图位号缺失、重复或引用共享图页':'Missing or ambiguous reference, or shared sheet');
      if(dest==='assembly')return load(false,path,'assembly',0,false,ref);
      if(dest==='plot'||dest==='copper'){
        const side=hit[7]==='B.Cu'?'back':'front';
        return load(false,path,dest==='plot'?'schematic':side,0,false,ref,false,hit);
      }
      return load(false,path,'source',Number(hit[2]),false,ref);
    }catch(e){if(sequence.current===id)fail(String(e))}
    finally{if(sequence.current===id)wait(false)}
  }

  function openIssue(item:Issue) {
    if(stale || item.revision!==project?.revision)return;
    const a=item.anchor;
    if('ref' in a)void locate(a.ref,!project.schematic && !!project.board);
    else void load(false,path,a.view,a.index,false,'',false,undefined,item);
  }

  const tabs: [Action, string, boolean][] = [
    ['source', t.hwMap, true], ['schematic', t.hwSchematic, !!project?.schematic],
    ['front', t.hwFront, !!project?.board], ['back', t.hwBack, !!project?.board],
    ['assembly', 'PCBA 3D', !!project?.board], ['enclosure', t.hwEnclosure, !!project?.board && !project.issues.length], ['versions', t.hwVersions, !project?.issues.length],
    ['bom', 'BOM', !!project?.schematic], ['netlist', t.hwNets, !!project?.schematic],
    ['components',zh?'器件资料':'Part data',!!project?.schematic], ['library',zh?'器件库':'Libraries',true], ['evidence',zh?'器件核对':'Pin audit',!!project?.schematic],
    ['route',zh?'局部改线':'Route',!!project?.board && !!project?.schematic],
    ['electrical',zh?'电气估算':'Electrical',!!project?.board],
    ['production',zh?'工艺与物料':'Process & parts',!!project?.board],
    ['models','GLB',!!project?.board && !!scan?.engines?.backplane],
    ['ipc','IPC',!!project?.board && !!scan?.engines?.backplane],
    ['simulate',zh?'仿真':'Simulation',!!project?.schematic && !!scan?.engines?.backplane],
    ['fabrication',zh?'制造':'Fabrication',!!project?.schematic && !!project.board && !!scan?.engines?.copper],
    ['batch',zh?'已存批次':'Saved batch',!!project?.hasBatch && !!project?.schematic && !!project?.board && !!scan?.engines?.copper],
    ['review',zh?'综合检查':'Review',true],
    ['erc', 'ERC', !!project?.schematic], ['drc', 'DRC', !!project?.board],
  ];
  const title = tabs.find(([key]) => key === action)![1];
  return <div className="space-y-2.5 text-slate-300">
    <div className="flex items-center gap-1">
      <select className={select} value={path} aria-label={t.hwChoose} onChange={e => void load(false, e.target.value)}>
        <option value="">{scan && !scan.projects.length ? t.hwNoDesign : t.hwChoose}</option>
        {scan?.projects.map(p => <option key={p} value={p}>{p}</option>)}
      </select>
      <button title={t.hwRefresh} className={button} onClick={() => void load(true, path)}><RefreshCw size={14} /></button>
    </div>
    {scan?.partial && <p className="text-amber-300">{t.hwPartial}</p>}
    {scan && <div className="text-[11px] text-slate-400 flex justify-between">
      {project?.native ? 'Backplane KiCad 10.99' : scan.version ? 'KiCad CLI ' + scan.version : t.hwNoCli}
      <code>{project?.revision.slice(0, 10)}</code>
    </div>}
    {scan && !stale && (!path || project) && <PartTools key={path+project?.revision} {...{lang,path,query}} revision={project?.revision} onSaved={file=>void load(true,file)}/>}
    {scan && <SolidEditor key={JSON.stringify([workspaceId,roomId,path,project?.revision,stale])} {...{zh,path,query}} available={!!scan.engines?.solidcraft && !!scan.engines?.cad}
      revision={project?.board && !stale && !project.issues.length ? project.revision : undefined} insert={canInsert?onInsert:undefined}/>}
    {scan && <NativeEditor
      key={JSON.stringify([path,project?.revision])} {...{lang,query,path,canInsert,onInsert}}
      initial={target?.native && (!target.file || matchProject(scan.projects,target.file) === path) ? target.native : undefined}
      revision={project?.revision} available={!!scan.engines?.native}
      onSaved={file => void load(true, file)} />}
    {scan && <HardwareDelivery key={JSON.stringify([path,project?.revision,target?.proposal?.text])} {...{path,zh,query}} revision={project?.revision}
      preset={preset} setPreset={project?.board && !project.issues.length && !stale ? next=>{
        setPreset(next);
        void load(false,path,'production',undefined,false,'',false,undefined,undefined,next);
      }:undefined}
      archive={target?.proposal?.text} blueprint={project?.blueprint} insert={canInsert ? onInsert : undefined}
      enabled={!!(project?.board && project.schematic && !project.issues.length && !stale)} />}
    {!path && scan?.engines?.backplane && <form className="flex gap-1" onSubmit={e=>{e.preventDefault();void searchStandard()}}>
      <input value={search} onChange={e=>setSearch(e.target.value)} className={select} disabled={busy}
        placeholder={zh?'标准器件库，如 R_0805':'Standard libraries, e.g. R_0805'}/>
      <button className={button} disabled={busy || search.trim().length<2}>{zh?'检索':'Search'}</button>
    </form>}
    {project && <>
      {project.issues.length > 0 && <p className="text-amber-300 break-all">{t.hwIncomplete} {project.issues.join(' · ')}</p>}
      <div className="flex flex-wrap gap-1">
        {tabs.filter(([key,,available]) => available && (key === 'source' || key === 'assembly' || key === 'enclosure' || key === 'versions' || (!project.issues.length && ['library','evidence','ipc','simulate','models','production','electrical'].includes(key)) || ((scan?.version || project.native) && !project.issues.length))).map(([key, label]) =>
          <button key={key} aria-pressed={action === key} className={button + (action === key ? ' bg-teal-900 text-teal-100' : '')}
            onClick={() => void load(false, path, key)}>{label}</button>)}
      </div>
      {!project.issues.length && <ProbeTools key={JSON.stringify([path,focus,action])} zh={zh} focus={focus}
        board={!!project.board} schematic={!!project.schematic} disabled={busy||stale}
        plots={!!(scan?.version||project.native)} go={(ref,dest)=>void probe(ref,dest)}/>}
      <DesignIssues key={path+project.revision} {...{issues,path,zh}} revision={project.revision}
        open={openIssue} insert={canInsert?onInsert:undefined} disabled={stale||busy}/>
      {stale && <button type="button" className="text-amber-200 text-left cursor-pointer" onClick={()=>load(true,path,action,index)}>
        {t.hwOutdated} · {t.hwRefresh}</button>}
      {['source','front','back','schematic','assembly'].includes(action) && <label className="flex items-center gap-1.5 cursor-pointer">
        <input type="checkbox" checked={follow} onChange={e=>setFollow(e.target.checked)}/>
        {zh?'跟随已保存的图纸变更（每 5 秒）':'Follow saved design changes every 5 s'}</label>}
      {action==='review' && <label className="flex items-center gap-1.5 cursor-pointer">
        <input type="checkbox" checked={autoReview} onChange={e=>setAutoReview(e.target.checked)}/>
        {zh?'停留在此页时，设计变更后自动复查':'Recheck changes while this tab is open'}
      </label>}
      {action==='library' && <form className="flex gap-1" onSubmit={e=>{e.preventDefault();void load(false,path,'library')}}>
        <input value={search} onChange={e=>setSearch(e.target.value)} className={select} placeholder={zh?'工程库或标准库，如 R_0805':'Project or bundled e.g. R_0805'}/>
        <button className={button} disabled={busy}>{zh?'检索':'Search'}</button>
      </form>}
      {action==='evidence' && <p className="text-slate-400">{zh?'对照图纸引脚与 PCB 焊盘。手册内容、复用单元和重复子图需独立核实。':'Pin and pad evidence only. Verify datasheets, multi-unit and shared sheets independently.'}</p>}
      {action==='electrical' && <div className="space-y-2">
        <p className="text-slate-400">{zh?'空参数只统计直线段。示例中的介质厚度、介电常数、铜厚、电流和热参数须按实板更正。仅作估算，回流检查按 0.25 mm 采样已填充的铜区。':'Empty profile lists segments. Replace the example stack, loads and thermal inputs. Estimates only. Samples saved plane fills every 0.25 mm.'}</p>
        <button disabled={busy} className={button} onClick={()=>{display(undefined);setProfile(JSON.stringify({microstrip:[0.18,4.2],copperUm:35,currentA:{'/V5_IN':0.3},thermal:{Q1:[30,0.2,80,125]},pairs:[['/R_IN','/G_IN',1]],reference:['/GND','B.Cu']},null,1))}}>{zh?'填入假设参数':'Example assumptions'}</button>
        <textarea rows={6} className={select+' font-mono'} value={profile} disabled={busy} onChange={e=>{setProfile(e.target.value);display(undefined)}}/>
        <button disabled={busy || stale} className={button} onClick={()=>load(false,path,'electrical',0,false,'',true)}>{zh?'计算走线与热估算':'Estimate traces and temperature'}</button>
      </div>}
      {action==='simulate' && <div className="space-y-2">
        <p className="text-slate-400">{zh?'测试电路按类型、两端节点、SI 数值填写。工程模式需逐个指定模型或端口，使用实际网络名。示例会替换输入。':'Test elements use kind, nodes and SI value. For schematic mode map each reference to a model or port. Examples replace the input.'}</p>
        <div className="flex gap-1 flex-wrap">
          {[
            [zh?'分压调参':'Tune DC',{parts:[['V',1,0,5],['R',1,2,1000],['R',2,0,1000]],vary:2,sweep:[0.8,1,1.2],target:['V(2)',2.5]}],
            [zh?'RC 瞬态':'RC transient',{parts:[['V',1,0,5],['R',1,2,1000],['C',2,0,1e-6]],pulse:1,tran:[0.00005,0.01]}],
            [zh?'工程网表模板':'Schematic template',{models:{J1:'port',R1:['R',['1','2'],1000],R2:['R',['1','2'],1000]},ground:'GND',sources:[['V','VIN','GND',5]]}]
          ].map(([label,data])=><button disabled={busy} key={String(label)} className={button} onClick={()=>{setCircuit(JSON.stringify(data));display(undefined)}}>{String(label)}</button>)}
        </div>
        <button className={button} disabled={busy||stale} onClick={fromSchematic}>{zh?'从本工程生成模型表':'Populate from schematic'}</button>
        {circuit.includes('"models"') && <p className="text-amber-300">{zh?'核对 R/L/C 推断值，补齐 ?、引脚顺序、激励和端口。计算采用所填参数。':'Check inferred R/L/C values. Resolve every ?, pin order, source and port. Results depend on supplied models.'}</p>}
        <textarea rows={circuit.includes('"models"')?9:5} className={select+' font-mono'} value={circuit} disabled={busy} onChange={e=>{setCircuit(e.target.value);display(undefined)}}/>
        <button disabled={busy||stale} className={button} onClick={()=>load(false,path,'simulate',0,false,'',true)}>{circuit.includes('"tran"')?(zh?'运行瞬态仿真':'Run transient'):(zh?'运行工作点扫描':'Run operating points')}</button>
      </div>}
      {action === 'source' && <>
        <select className={select} aria-label={t.hwMap} value={index} onChange={e => void load(false, path, action, Number(e.target.value))}>
          {project.pages.map((p, i) => <option key={i} value={i + 1}>{p.name || t.hwSchematic} · {p.path}</option>)}
          {project.board && <option value={0}>PCB · {project.board}</option>}
        </select>
        {project.pages.length > 1 && <p className="text-slate-400">{t.hwMapNote}</p>}
      </>}
    </>}
    {busy && <p role="status" className="text-teal-300">{t.hwWait}</p>}
    {error && <div role="alert" className="break-words text-amber-300">{error}</div>}
    {view && 'model' in view && action === 'enclosure' && project && <HardwareEnclosure
      key={path + project.revision} {...{ lang, path, query }} revision={project.revision} blocks={view.model.blocks}
      proposal={target?.file && matchProject(scan?.projects ?? [], target.file) === path ? target.enclosure : undefined}
      insert={canInsert ? onInsert : undefined} />}
    {view && 'model' in view && action === 'assembly' && <>
      {focus&&<p className="text-rose-300">{focus} · {view.model.highlighted?(zh?'已高亮估算实体':'Estimated body highlighted'):(zh?'没有可显示的实体':'No body to highlight')}</p>}
      <BoardPreview lang={lang} model={view.model} /></>}
    {view && 'design' in view && action === 'source' && renderMap(view.design, view.path,focus,project?.board && project.schematic && !stale ? ref=>void locate(ref,!view.design.board):undefined)}
    {view && 'design' in view && action === 'versions' && project && <HardwareVersions
      key={path + project.revision} lang={lang} path={path} revision={project.revision} parts={view.design.parts}
      versions={scan?.versions ?? []} insert={canInsert ? onInsert : undefined}
      change={target?.file && matchProject(scan?.projects ?? [],target.file) === path ? target.change : undefined}
      open={file => void load(true, file, 'versions', undefined, true)}
      query={query} />}
    {view && 'svg' in view && <>
      {view.names.length > 1 && <select className={select} value={index} aria-label={t.hwSchematic}
        onChange={e => void load(false, path, action, Number(e.target.value))}>
        {view.names.map((name, i) => <option value={i} key={i}>{name}</option>)}
      </select>}
      <Plot key={path+action+index+project?.revision} spot={view.spot}
        tracking={project&&!stale?{
          target:{view:action as DrawingView,index,page:view.names[index]??'',drawing:view.drawing},
          save:issues.save,
          boxes:issues.items.flatMap(item=>
            'box' in item.anchor && (!item.resolved||item.id===view.selected) &&
            regionMatches(item,project.revision,action,index,view.names[index]??'',view.drawing)?
            [{box:item.anchor.box,text:item.text,active:item.id===view.selected}]:[])
        }:undefined} annotate={canInsert && !stale ? region=>onInsert(
        [path,project?.revision,title,view.names[index],region].filter(Boolean).join(' · ')):undefined} board={action !== 'schematic'} lang={lang} svg={view.svg} title={title} />
    </>}
    {action==='route' && project?.blueprint && <p className="text-amber-200">{zh?'另存为独立 KiCad 版本，不携带旧生成稿。同层有铺铜时需在 KiCad 中处理。':'New native KiCad copy without the old generator plan. Layers with pours require a separate refill in KiCad.'}</p>}
    {!stale && action==='route' && view && 'rows' in view && project && <RouteEditor key={path+project.revision} rows={view.rows} zh={zh}
      query={plan=>query({action:"route",plan,path,revision:project.revision})} finish={(proposal,approve)=>query({action:approve?"publish":"discard",proposal})}
      onSave={file=>void load(true,file,'front',undefined,true)}/>}
    {action==='library' && view && 'rows' in view && !!view.tables?.length && <details open className="rounded border border-slate-700 p-2">
      <summary className="cursor-pointer">{zh?'工程库注册表':'Project library tables'}</summary>
      {view.tables.map(([kind,name,file,status],i)=><p key={i} className="break-all">{kind} · {name} · {status==='project'?file:zh?'已跳过':'Skipped'}</p>)}
    </details>}
    {view && 'rows' in view && view.indexStats && <p className="text-slate-400">
      {view.indexStats.persistent?'SQLite':zh?'内存索引':'In-memory'} · {zh?'符号':'Symbols'} {view.indexStats.symbol} · {zh?'封装':'Footprints'} {view.indexStats.footprint} · STEP {view.indexStats.step}
    </p>}
    {!stale && action==='bom' && project && view && 'rows' in view && scan?.engines?.native && <BomEditor key={path+project.revision} {...{lang,path,query}} rows={view.rows} revision={project.revision} onSaved={file=>void load(true,file,'bom')}/>}
    {!stale && action==='components' && view && 'rows' in view && view.summary && project &&
      <ComponentLibrary focus={focus} save={issues.save} key={path+project.revision+focus} report={view as PartsReport} {...{zh,path,query}} revision={project.revision}
        locate={r=>void locate(r,!!project.board)} insert={canInsert?line=>onInsert([path,project.revision,title,line].join(' · ')):undefined}/>}
    {!stale && action==='review' && project && view && 'rows' in view && <FirmwareReview
      key={path+project.revision+(view.firmwareRevision??'')} zh={zh} report={view.firmware} digest={view.firmwareRevision}
      input={reviewInputs.current?.plan.firmware} locate={r=>void locate(r,!!project.board)}
      submit={firmware=>{
        const plan={...reviewInputs.current?.plan,firmware};
        reviewInputs.current={key:powerKey(workspaceId,roomId,path,project.revision),plan};
        void load(false,path,'review');
      }}/>}
    {!stale && action!=='route' && action!=='components' && view && 'rows' in view && <Rows lang={lang} report={view}
      budget={action==='review' && project ? plan=>{
        const firmware=reviewInputs.current?.plan.firmware;
        reviewInputs.current=plan || firmware ? {key:powerKey(workspaceId,roomId,path,project.revision),plan:{...plan,firmware}} : null;
        void load(false,path,'review');
      } : undefined} save={['review','erc','drc'].includes(action)?issues.save:undefined} locate={!stale && ['netlist','bom','evidence','erc','drc','review'].includes(action)?r=>void locate(r,!!project?.board && action!=='erc'):undefined} insert={canInsert && !stale ?
      row => onInsert([path, action==='review' ? project?.revision : project?.revision.slice(0,10), ...(view.batchRevision ? ['fab '+view.batchRevision] : []), ...(view.firmwareRevision ? ['CubeMX '+view.firmwareRevision] : []), ...(view.mosfetRevision ? ['mosfet '+view.mosfetRevision] : []), ...(view.i2cRevision ? ['i2c '+view.i2cRevision] : []), ...(view.powerRevision ? ['power '+view.powerRevision] : []), title, row].join(' · ')) : undefined} />}
    {!path && !busy && !view && <p className="text-slate-400">{scan?.projects.length ? t.hwSearchHint : t.hwHint}</p>}
  </div>;
}
