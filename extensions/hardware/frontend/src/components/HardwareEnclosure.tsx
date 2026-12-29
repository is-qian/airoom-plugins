import { lazy, Suspense, useEffect, useMemo, useState } from 'react';
import { getT, type Lang } from '@airoom/sdk/i18n';
import type { HardwareTarget } from '../hardware';
import type { Block } from './HardwareAssembly';
import { ScrewReport, ScrewSettings } from './EnclosureScrews';
import { EnclosurePorts } from './EnclosurePorts';
import { screwBlocks, enclosureBlocks, enclosureIssue, toggleMount, type Plan, type Rect, type Review, type Side, type EnclosureVersion } from '../enclosure';

const Assembly = lazy(() => import('./HardwareAssembly'));
const field = 'min-w-0 w-full rounded border border-slate-700 bg-slate-950 px-1.5 py-1 text-slate-100';
const button = 'rounded px-2 py-1.5 border border-slate-700 enabled:hover:bg-slate-800 enabled:cursor-pointer disabled:opacity-50';
const section = 'rounded-lg bg-slate-900 border border-slate-800 p-2.5 space-y-2';
const summary = 'cursor-pointer font-medium text-slate-200';
type Props = {
  path: string; revision: string; lang: Lang; blocks: Block[];
  proposal?: HardwareTarget['enclosure'];
  query: <T>(request: Record<string, unknown>) => Promise<T>;
  insert?: (text: string) => void;
};

function WindowRow({ value, update, remove, title }: {
  value: Rect; update: (r: Rect) => void; remove: () => void; title: string;
}) {
  return <div className="flex gap-1 items-center">
    {value.map((n,i) => <input key={i} type="number" step="0.1" aria-label={title + ' ' + (i+1)}
      className={field} value={n} onChange={e => {
        const r: Rect = [...value]; r[i] = Number(e.target.value); update(r);
      }} />)}
    <button className="p-1 cursor-pointer text-slate-400 hover:text-red-300" aria-label={'− ' + title} onClick={remove}>×</button>
  </div>;
}

export function HardwareEnclosure({ lang, path, revision, query, insert, proposal, blocks }: Props) {
  const t = getT(lang);
  const [base, setBase] = useState<Review>();
  const [review, show] = useState<Review>();
  const [plan, edit] = useState<Plan>();
  const [history, versions] = useState<EnclosureVersion[]>([]);
  const [saved, record] = useState<EnclosureVersion>();
  const [busy, wait] = useState(true);
  const [error, fail] = useState('');
  const [label, source] = useState('');
  const [dirty, mark] = useState(false);
  const [hole, selectHole] = useState<number>();
  const shell = useMemo(() => review && enclosureBlocks(review, blocks), [review,blocks]);
  const model = useMemo(() => review && shell && !dirty && review.plan.screw
    ? [...shell,...screwBlocks(review,hole)] : shell, [shell,review,hole,dirty]);
  const inspect = (plan?: object) => query<Review>({action:'mechanical',path,revision,plan});
  function load(r: Review, name: string) {
    selectHole(undefined); show(r); edit(r.plan); record(undefined); source(name); mark(false); fail('');
  }
  useEffect(() => {
    let active = true;
    void (async () => {
      try {
        const defaults = await inspect();
        if (!active) return;
        setBase(defaults); versions(defaults.history ?? []);
        if (proposal && proposal.revision !== revision) { fail(t.hwOutdated); return; }
        const current = defaults.history?.find(v => v.revision === revision);
        const proposed = proposal?.plan ?? current?.plan;
        const r = proposed ? await inspect(proposed) : defaults;
        if (active) load(r, proposal ? t.hwFromChat : current?.folder ?? t.hwCaseDefault);
      } catch(e) { if (active) fail(String(e)); }
      finally { if (active) wait(false); }
    })();
    return () => { active = false; };
  }, [path,revision,proposal]);

  function change(patch: Partial<Plan>) {
    edit({ ...plan!, ...patch }); mark(true); record(undefined); fail('');
  }
  async function check(next: Plan, name: string) {
    wait(true); fail('');
    try { load(await inspect(next), name); }
    catch (e) { edit(next); source(name); record(undefined); fail(String(e)); mark(true); }
    finally { wait(false); }
  }
  async function save() {
    if (dirty || !review || review.issues.length || busy) return;
    wait(true); fail('');
    try {
      const v = await query<EnclosureVersion>({ action:'save_enclosure',path,revision,plan:review.plan,cad:review.cad });
      record(v); versions(h => [v,...h]); source(v.folder);
    } catch(e) { fail(String(e)); }
    finally { wait(false); }
  }
  const zh=lang==='zh-CN';
  const sizes = {wall:t.hwWall,gap:t.hwGap,bottom:t.hwBottom,headroom:t.hwHeadroom,postDiameter:t.hwPost,bore:t.hwBore};
  const faces = { north:t.hwNorth, south:t.hwSouth, west:t.hwWest, east:t.hwEast };
  const [w,h,thickness] = base?.board.size ?? [0,0,0];
  const problems = error && <p className="break-words text-amber-300" role="alert">{error}</p>;
  const reset = base && <button disabled={busy} className={button} onClick={() => load(base,t.hwCaseDefault)}>{t.hwCaseDefault}</button>;
  if (!base || !plan || !review || !model) return <div className="space-y-2">{busy && t.hwWait}{problems}{reset}</div>;
  const mountCount = plan.mounts.length + (plan.mountRefs?.length??0);
  const issues = review.issues.map(message=>enclosureIssue(message,base.board,zh));
  const canSave = !dirty && !review.issues.length && !saved && !busy;
  const request = () => insert?.(t.hwAskCase + '\n' + JSON.stringify({path,revision,plan}) +
    '\n' + JSON.stringify({size:base.board.size,holes:base.board.holes,holeRefs:base.board.holeRefs,parts:base.board.parts.slice(0,40),totalParts:base.board.parts.length,
      issues: dirty ? [t.hwRecheck] : review.issues}));
  return <div className="space-y-2.5">
    <div className="flex items-center justify-between gap-1">
      <strong className="text-teal-200">{w} × {h} × {thickness} mm</strong>
      <span className="truncate text-slate-400" title={label}>{label}</span>
    </div>
    <Suspense fallback={t.hwWait}><Assembly blocks={model} lang={lang} /></Suspense>
    <div className="flex flex-wrap items-center gap-1">
      {insert && <button disabled={busy} className={button} onClick={request}>{t.hwRequest}</button>}
      {reset}
      <button className={button + ' text-teal-200'} disabled={busy} onClick={() => check(plan,label)}>{t.hwCheckCase}</button>
    </div>
    {dirty ? <p className="text-amber-300">{t.hwRecheck}</p> : <>
      <p className="text-slate-300">{t.hwOutside} · {[w+2*(plan.wall+plan.gap)+(plan.snaps?3:0),h+2*(plan.wall+plan.gap),2*plan.wall+plan.bottom+thickness+plan.headroom].map(n => n.toFixed(2)).join(' × ')} mm</p>
      <ScrewReport zh={zh} review={review} index={hole} select={selectHole}/>
      {review.coverage && <div className="rounded border border-slate-700 bg-slate-950 p-2">
        <p className="text-teal-200">{zh?'STEP 器件覆盖':'STEP component coverage'} · {review.coverage.included}/{review.coverage.total}</p>
        {!!review.coverage.missing.length && <p className="text-amber-300">{zh?'未参与实体检查':'Outside solid check'} · {review.coverage.missing.join(', ')}</p>}
        <details>
          <summary className={summary}>{zh?'STEP 重叠体积':'STEP overlap'} · {Object.keys(review.interference?.checks??{}).length}</summary>
          {Object.entries(review.interference?.checks??{}).map(([pair,overlap])=><p key={pair} className={overlap>1e-6?'text-red-300':''}>{enclosureIssue(pair,base.board,false)} · {overlap.toPrecision(4)} mm³</p>)}
        </details>
      </div>}
      <div className={review.issues.length ? 'text-red-300' : 'text-teal-200'}>{t.hwConflicts} · {review.issues.length}
        {issues.map(s => <p className="break-words" key={s}>{s}</p>)}
      </div>
    </>}
    <p className="text-amber-200/90">{t.hwVerifyCase} {!mountCount && t.hwNoPosts}</p>
    {history.length > 0 && <div className="space-y-1">
      <select className={field} aria-label={t.hwHistory} disabled={busy} value="" onChange={e => {
        const v = history[Number(e.target.value)];
        if (v && e.target.value) void check(v.plan,v.folder);
      }}>
        <option value="">{t.hwHistory} · {history.length}</option>
        {history.map((v,i) => <option key={v.folder} value={i}>
          {v.revision !== revision ? '⚠ ' : ''}{new Date(v.created).toLocaleString(lang)} · {v.folder}
        </option>)}
      </select>
      {history.some(v => v.revision !== revision) && <p className="text-amber-300">{t.hwCaseStale}</p>}
    </div>}
    <fieldset disabled={busy} className="space-y-2 min-w-0">
      <EnclosurePorts zh={zh} board={base.board} plan={plan} links={dirty?undefined:review.links}
        change={change} faces={{top:zh?'上盖':'Lid',...faces}}/>
      <div className={section}>
        <div className="grid grid-cols-2 gap-2">
          {(Object.keys(sizes) as Array<keyof typeof sizes>).map(key => <label key={key} className="space-y-1 text-slate-400">
            <span>{sizes[key]} · mm</span>
            <input type="number" className={field} value={plan[key]} step="0.1" onChange={e => change({[key]:Number(e.target.value)})} />
          </label>)}
        </div>
        <label className="flex items-center gap-2">{lang==='zh-CN'?'外圆角半径':'Outside radius'} · mm
          <input type="number" className={field+' max-w-24'} min={0} max={plan.wall} step="0.1" value={plan.radius??0} onChange={e=>change({radius:Number(e.target.value)})}/></label>
        <label className="flex gap-2"><input type="checkbox" checked={!!plan.lidScrews} onChange={e=>change({lidScrews:e.target.checked})}/>
          {lang==='zh-CN'?'上盖通孔及压柱，与 PCB 共用螺钉':'Through lid and PCB with shared screws'}</label>
        <label className="flex gap-2"><input type="checkbox" checked={!!plan.ribs} onChange={e=>change({ribs:e.target.checked})}/>
          {lang==='zh-CN'?'底部螺丝柱加强筋':'Tray post ribs'}</label>
        <label className="flex gap-2"><input type="checkbox" checked={!!plan.snaps} onChange={e=>change({snaps:e.target.checked})}/>
          {zh?'左右外置卡扣，需验证弹性和装配':'Side clips · verify flex and assembly'}</label>
        <label className="flex gap-2"><input type="checkbox" checked={!!plan.timeline} onChange={e=>change({timeline:e.target.checked})}/>
          {zh?'导出 SolidCraft 特征历史（直角矩形）':'Export SolidCraft history (square corners)'}</label>
        <label className="flex gap-2"><input type="checkbox" disabled={!!plan.motion} checked={!!plan.solidCheck||!!plan.motion} onChange={e=>change({solidCheck:e.target.checked})}/>
          {zh?'PCBA 与壳体 STEP 求交':'STEP collision check with PCBA'}</label>
        <label className="flex gap-2"><input type="checkbox" checked={!!plan.motion} onChange={e=>change({motion:e.target.checked?{from:[w/2,-h/2,thickness+plan.headroom+plan.wall+8],to:[w/2,-h/2,thickness+3],size:[2,2,2]}:undefined})}/>
          {zh?'任意方向直线插入检查':'Linear insertion in any direction'}</label>
        {plan.motion && <div className="space-y-1">
          <p className="text-amber-200">{zh?'矩形探头中心，单位 mm。板框左上角板底为原点，右、下、上方分别为 +X、−Y、+Z。图示为采样位置，计算使用连续扫掠。':'Probe centre in mm. Origin at top left, board underside. Right +X, down −Y, up +Z. Preview samples a continuous sweep.'}</p>
          {(['from','to','size'] as const).map(k=><div className="flex items-center gap-1" key={k}>
            <span className="shrink-0">{zh?{from:'起点',to:'终点',size:'尺寸'}[k]:k}</span>
            {plan.motion![k].map((n,i)=><input key={i} type="number" step="0.1" aria-label={k+' '+'XYZ'[i]} className={field} value={n}
              onChange={e=>{const motion=plan.motion!;const v=motion[k].slice();v[i]=Number(e.target.value);change({motion:{...motion,[k]:v}})}}/>)}
          </div>)}
        </div>}
        <div className="text-slate-400">{t.hwMounts} · {mountCount}/{base.board.holes.length}</div>
        <div className="flex flex-wrap gap-1">
          {base.board.holes.map(([x,y,d],i) => <label key={i} className="flex items-center gap-1 p-1 cursor-pointer">
            <input type="checkbox" checked={plan.mounts.includes(i+1)||!!plan.mountRefs?.some(r=>r===base.board.holeRefs?.[i])}
              onChange={e => change(toggleMount(plan,base.board,i,e.target.checked))} />
            {base.board.holeRefs?.[i]} #{i+1} ({x}, {y}) Ø{d}
          </label>)}
        </div>
        {!!plan.mountRefs?.length && <p className="text-teal-200">{zh?'支柱跟随位号':'Posts linked by reference'} · {plan.mountRefs.join(', ')}</p>}
        {plan.mountRefs?.filter(r=>!base.board.holeRefs?.includes(r)).map(r=><button className={button} key={r}
          onClick={()=>change({mountRefs:plan.mountRefs?.filter(v=>v!==r)})}>{zh?'移除失效关联':'Remove missing link'} · {r}</button>)}
        {plan.mounts.filter(n=>n>base.board.holes.length).map(n=><button className={button} key={n}
          onClick={()=>change({mounts:plan.mounts.filter(v=>v!==n)})}>{zh?'移除缺失孔位':'Remove missing hole'} #{n}</button>)}
        {!!plan.mounts.length && <p className="text-amber-200">{zh?'以下支柱按序号定位。换板后请核实，重新勾选可关联唯一位号。':'Check these numbered posts after PCB changes. Reselect to link unique references.'} {plan.mounts.map(n=>'#'+n).join(', ')}</p>}
      </div>
      <ScrewSettings plan={plan} zh={zh} change={change} count={mountCount}/>
      <div className={section}>
        <label className="block space-y-1">
          <span>{zh?'顶部直插检查':'Vertical plug check'}</span>
          <select className={field} value={plan.plug?.reference??''} onChange={e=>{
            const part=base.board.parts.find(p=>p.reference===e.target.value);
            change({plug:part ? {reference:part.reference,width:part.rect[2],depth:part.rect[3],stop:0} : undefined});
          }}>
            <option value="">{zh?'关闭检查':'Off'}</option>
            {base.board.parts.filter(p=>!p.back && p.reference).map((p,i)=>
              <option value={p.reference} key={i}>{p.reference} · {p.footprint}</option>)}
          </select>
        </label>
        {plan.plug && <>
          <div className="grid grid-cols-3 gap-1">
            {(['width','depth','stop'] as const).map((k,i)=><label key={k}>
              {(zh?['宽','深','底面离板']:['Width','Depth','Stop gap'])[i]} · mm
              <input className={field} type="number" min={0} step="0.1" value={plan.plug![k]}
                onChange={e=>change({plug:{...plan.plug!,[k]:Number(e.target.value)}})}/>
            </label>)}
          </div>
          <p className="text-amber-200">{zh?'橙色表示插头直线经过的空间。初值取自板端器件包络，请按配对插头更正尺寸及插到底时距板顶的高度。不检查插头与目标器件的配合。':'Orange shows the straight insertion path. Replace the footprint estimates with mating plug dimensions and its final height above the board. Mating fit is excluded.'}</p>
        </>}
      </div>
      <details className={section}>
        <summary className={summary}>{t.hwWindows} · {plan.openings.length}</summary>
        <p className="text-slate-400">{t.hwWindowCoords}</p>
        {plan.openings.map((rect,i) => <WindowRow key={i} title={t.hwWindows+' '+(i+1)} value={rect}
          update={r => change({openings:plan.openings.map((o,j) => i===j?r:o)})}
          remove={() => change({openings:plan.openings.filter((_,j) => i!==j)})} />)}
        <button className={button} disabled={plan.openings.length>=12} onClick={() => change({openings:[...plan.openings,[w/2,h/2,4,4]]})}>+ {t.hwWindows}</button>
      </details>
      <details className={section}>
        <summary className={summary}>{t.hwSides} · {plan.sides.length}</summary>
        <p className="text-slate-400">{t.hwSideCoords}</p>
        {plan.sides.map((s,i) => {
          const update = (patch: Partial<Side>) => change({sides:plan.sides.map((o,j) => i===j?{...s,...patch}:o)});
          return <div className="space-y-1" key={i}>
            <select className={field} aria-label={t.hwSides+' '+(i+1)} value={s.face} onChange={e => update({face:e.target.value as Side['face']})}>
              {Object.entries(faces).map(([k,name]) => <option key={k} value={k}>{name}</option>)}
            </select>
            <WindowRow value={s.rect} title={t.hwSides+' '+(i+1)} update={rect => update({rect})}
              remove={() => change({sides:plan.sides.filter((_,j)=>i!==j)})} />
          </div>;
        })}
        <button className={button} disabled={plan.sides.length>=8}
          onClick={() => change({sides:[...plan.sides,{face:'north',rect:[w/2,thickness+2,8,4]}]})}>+ {t.hwSides}</button>
      </details>
      <details className={section}>
        <summary className={summary}>{t.hwHeights} · {base.board.parts.length}</summary>
        <div className="max-h-52 overflow-y-auto space-y-1">
          {base.board.parts.map(({reference,rect,back,height,footprint},i) => <label key={i} className="grid grid-cols-[1fr_5rem] gap-2 items-center">
            <span className="truncate" title={footprint}>{reference} · {back?'B':'F'} ({rect[0]}, {rect[1]})</span>
            <input type="number" className={field} step="0.1" placeholder={String(height)} value={Object.prototype.hasOwnProperty.call(plan.heights,reference)?plan.heights[reference]:''}
              onChange={e => {
                const heights = {...plan.heights,[reference]:Number(e.target.value)};
                if (!e.target.value) delete heights[reference];
                change({heights});
              }} />
          </label>)}
        </div>
      </details>
    </fieldset>
    {problems}
    <p className="text-slate-400">{review.cad ? 'STEP · STL · OpenSCAD · JSON' : t.hwNoCad}</p>
    <button className="w-full rounded bg-teal-700 text-white p-2 enabled:hover:bg-teal-600 enabled:cursor-pointer disabled:opacity-50"
      disabled={!canSave} onClick={save}>{busy ? t.hwWait : t.hwSaveCase}</button>
    {saved && <div className="text-teal-200 break-all" role="status">{t.hwSaved} · {saved.folder}
      <p className="text-slate-400">enclosure.json · {saved.artifacts.map(a => a.path).join(' · ')}</p>
    </div>}
  </div>;
}
