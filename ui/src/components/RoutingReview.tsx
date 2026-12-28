import { useState } from 'react';

type Point = [number, number];
type Obstacle = {
  kind: string;
  at: Point;
  layer: string;
  net?: string;
  ref?: string;
  pad?: string;
  deficit_mm: number;
};
const advice = {
  budget: ['分批布线，先处理受限网络，再检查耗时。', 'Route smaller batches, starting with constrained nets.'],
  escape: ['检查焊盘出口和相邻器件位置，预留扇出空间。', 'Check pad escape and leave room between adjacent parts.'],
  boundary: ['检查板边、孔和禁布区，调整路径或器件位置。', 'Check board edges, holes and keepouts. Adjust path or placement.'],
  copper: ['检查已有铜线和过孔，先评估局部绕行或换层。', 'Inspect existing traces and vias. Assess a local detour or layer change.'],
  corridor: ['用 corridor 测量通道，核对允许布线的层。', 'Measure the corridor and review permitted routing layers.'],
};
type Failure = {
  operation: number;
  net: string;
  why?: string;
  hint: keyof typeof advice;
  frontier?: { layer: string; at: Point };
  blockers?: Obstacle[];
  atomic?: boolean;
};
export type Routing = { count: number; failures: Failure[] };
export type Pair = {
  nets: string[];
  layer: string;
  width: number;
  gap: number;
  coupledMm: number;
  geometry?: {
    segments: [number, string, Point, Point][];
    vias: [number, Point, number, number][];
    obstacles?: [Point, Point, number, string?][];
  };
  detour?: {step: number; maxOffset: number; clearance: number; observedMm: number | null; changes?: {at: Point; to: string; size: number; drill: number}[]} | null;
  lengthsMm: number[];
  layers: string[];
  minGapMm: number;
  turns: number;
  viaPairs: number;
  extraMm: number;
  deltaMm: number;
  verified: boolean;
};
export type Escape = Pick<Pair, 'nets' | 'width' | 'lengthsMm' | 'layers' | 'verified'> & {
  ref: string;
  balls: string[];
  targets: string[];
  pitchMm: number;
  viaCount: number;
  viaSize: number;
  drill: number;
  clearance: number;
  geometry?: NonNullable<Pair['geometry']> & { pads: [string, Point, number][] };
};
export type Tuning = {
  targetMm: number;
  members: { net: string; beforeMm: number; afterMm: number }[];
  verified: boolean;
};
type LocalMove = Pick<Tuning, 'members' | 'verified'> & {
  ref: string; from: Point; to: Point; candidates: number; layer: string; width: number; savedMm: number;
};
export type Local = LocalMove | {parts:LocalMove[]; verified:boolean; savedMm:number};
export type Signal =
  | {
      members: { net: string; mm: number | null; ps: number | null; vias: number | null }[];
      coupling?:{net:string;coupledMm:number|null;uncoupledMm:number|null;first?:{at:Point;layer:string}}[];
      timing: boolean;
      deltaMm: number | null;
      skewPs: number | null;
    }
  | {
      net: string;
      reference: string;
      gaps: number;
      segments: number;
      firstGap?: { at: Point; layer: string; plane: string };
      anchorVia?:Point; anchorFound?:boolean; excludedFills?:number;
      corridorMm?:number;
      narrow?:number;
      firstNarrow?:{layer:string;from:Point;to:Point;clearanceMm:number};
      missingLayers: string[];
      stitchMm: number | null;
      missingStitch: number;
      firstVia?: Point;
    };

const colors = ['#5eead4', '#fbbf24', '#93c5fd', '#fb7185', '#c4b5fd', '#a3e635', '#f0abfc', '#fdba74',
  '#22d3ee', '#fde047', '#818cf8', '#f472b6', '#2dd4bf', '#bef264', '#e879f9', '#f97316'];

function RouteGeometry({ route, zh }: {route: Pair | Escape; zh: boolean}) {
  const bga = 'balls' in route;
  const pads = bga ? route.geometry?.pads : undefined;
  const [zoom, focus] = useState(false);
  const [layer, select] = useState('');
  const data = route.geometry;
  if (!data?.segments.length) return null;
  const points = zoom && pads?.length ? pads.map(([,p])=>p) :
    [...data.segments.flatMap(([, , a, b]) => [a, b]), ...(pads?.map(([,p])=>p) ?? [])];
  const margin = Math.max(0.75, route.width, ...data.vias.map(([, , size])=>size));
  const bounds = [0, 1].map(k => {
    const values = points.map(p => p[k]);
    const start = Math.min(...values) - margin;
    return [start, Math.max(...values) + margin - start];
  });
  const [[x, width], [y, height]] = bounds;
  return <figure className="my-2">
    <figcaption className="flex flex-wrap items-center gap-2 text-slate-300">
      {bga ? (zh ? '焊球引出与通孔' : 'Breakout and vias') : (zh ? '差分走线与通孔' : 'Pair tracks and through vias')}
      <select className="bg-slate-950 p-1 rounded" value={layer} onChange={e=>select(e.target.value)}
        aria-label={bga ? (zh ? '扇出路径铜层' : 'Escape trace layer') : (zh ? '差分路径铜层' : 'Pair trace layer')}>
        <option value="">{zh ? '叠加各层' : 'All layers'}</option>
        {[...new Set(route.layers)].map(l=><option key={l}>{l}</option>)}
      </select>
      {!bga && !layer && route.viaPairs>0 && <span className="text-slate-400">
        {zh?'虚线表示其他铜层':'Dashed tracks are on other layers'}
      </span>}
      {!!pads?.length && <button className="rounded border border-slate-700 px-2" onClick={()=>focus(!zoom)}>
        {zoom ? (zh?'显示全程':'Full route') : (zh?'放大球阵':'Zoom to balls')}
      </button>}
    </figcaption>
    <svg viewBox={[x, y, width, height].join(' ')} role="img" aria-label={route.nets.join(' / ')}
      className="w-full rounded bg-slate-950 mt-1" style={{height: Math.max(92, Math.min(250, 420*height/width))}}>
      {data.obstacles?.filter(o=>!layer || !o[3] || o[3]==="*.Cu" || o[3]===layer).map(([[x,y],[u,v],r],i) => x===u && y===v ?
        <circle key={i} cx={x} cy={y} r={r} fill="#9f4548"/> :
        <line key={i} x1={x} y1={y} x2={u} y2={v} stroke="#9f4548" strokeWidth={2*r} strokeLinecap="round"/>)}
      {bga && (!layer || layer===route.layers[0]) && pads?.map(([ball,[x,y],r])=>{
        const i=route.balls.indexOf(ball);
        return <circle key={ball} cx={x} cy={y} r={r} fill={colors[i] ?? '#475569'}>
          <title>{route.ref}.{ball} {route.nets[i]}</title>
        </circle>;
      })}
      {data.segments.map(([i,l,a,b],k) => (!layer || layer===l) &&
        <line key={k} x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} stroke={colors[i]} strokeWidth={route.width} strokeLinecap="round"
          strokeDasharray={!bga && !layer && l!==route.layer ? [route.width*3,route.width*2.5].join(' ') : undefined}>
          <title>{route.nets[i]} · {l}</title>
        </line>)}
      {data.vias.map(([i,[x,y],size,drill],k)=><g key={k}>
        <title>{route.nets[i]} · Ø{size} / Ø{drill} mm</title>
        <circle cx={x} cy={y} r={size/2} fill={colors[i]} />
        <circle cx={x} cy={y} r={drill/2} fill="#020617" />
      </g>)}
    </svg>
  </figure>;
}

export function RoutingReview({ zh, routing, pair, escape, tuning, local, signals }: {
  zh: boolean; routing?: Routing; pair?: Pair; escape?: Escape; tuning?: Tuning; local?: Local; signals?: Signal[];
}) {
  if (!routing && !pair && !escape && !tuning && !local && !signals?.length) return null;
  const t = (cn: string, en: string) => zh ? cn : en;
  const fmt = (v: number | null) => v == null ? t('无法核实', 'unknown') : Number(v.toFixed(4));
  const point = (p: Point) => '(' + p.map(fmt).join(', ') + ') mm';
  return <div className="space-y-2 break-words">
    {routing && <section className="space-y-2 rounded border border-amber-800 p-2">
      <strong className="text-amber-200">{t('布线失败或未执行', 'Failed or skipped routes')} · {routing.count}</strong>
      {routing.failures.map((f, i) => <div key={i}>
        <p className="text-rose-200">#{f.operation} · {f.net} {f.atomic && t('· 本次布线未应用', '· route not applied')}</p>
        {f.why && <p>{f.why}</p>}
        {f.frontier && <p>{t('搜索边界', 'Search frontier')} · {f.frontier.layer} {point(f.frontier.at)}</p>}
        {f.blockers?.map((b, j) => <p key={j}>
          {b.kind} {b.ref && b.ref + '.' + b.pad} {b.net} · {b.layer} {point(b.at)} · {t('估算缺口', 'est. deficit')} {fmt(b.deficit_mm)} mm
        </p>)}
        <p className="text-amber-200">{advice[f.hint][zh ? 0 : 1]}</p>
      </div>)}
      {routing.count > routing.failures.length && <p>+{routing.count - routing.failures.length}</p>}
    </section>}
    {pair && <section className="rounded border border-slate-700 p-2">
      <strong className={pair.verified ? 'text-teal-200' : 'text-rose-300'}>
        {t('差分对', 'Differential pair')} · {pair.nets.join(' / ')} · {pair.layers.join(' → ')}
      </strong>
      <p>{t('线宽', 'Width')} {fmt(pair.width)} mm · {t('边间距', 'Edge gap')} {fmt(pair.gap)} mm</p>
      <p>{t('主干中心线', 'Trunk centerline')} {fmt(pair.coupledMm)} mm · {t('最小边间距', 'Min gap')} {fmt(pair.minGapMm)} mm</p>
      <p>{t('转弯', 'Turns')} {pair.turns} · {t('成对过孔', 'Via pairs')} {pair.viaPairs} · {t('同步加长', 'Added per trace')} {fmt(pair.extraMm)} mm</p>
      {pair.detour && <>
        <p>{pair.viaPairs ? t('跨层避障','Layer detour') : t('单层避障', 'Single-layer detour')} · {t('步长', 'Step')} {fmt(pair.detour.step)} mm · {t('偏移上限','Max offset')} {fmt(pair.detour.maxOffset)} mm</p>
        {pair.detour.changes?.map((v,i)=><p key={i}>{point(v.at)} → {v.to} · Ø{fmt(v.size)} / Ø{fmt(v.drill)} mm</p>)}
        <p>{t('障碍间距要求','Required clearance')} {fmt(pair.detour.clearance)} mm
          {pair.detour.observedMm != null && <> · {t('估算最小值','Est. minimum')} {fmt(pair.detour.observedMm)} mm</>}</p>
        <p className="text-slate-400">{t('红色为邻近焊盘、孔和直线的估算边界。请另查板边、弧线、禁布区及铜区。',
          'Red shows estimated bounds of nearby pads, holes and traces. Check edges, arcs, keepouts and pours separately.')}</p>
      </>}
      <RouteGeometry route={pair} zh={zh}/>
      {pair.nets.map((n,i)=><p key={n} style={{color: colors[i]}}>{n} · {fmt(pair.lengthsMm[i])} mm</p>)}
      <p>ΔL {fmt(pair.deltaMm)} mm</p>
      <p>{pair.verified ? t('已回读几何并通过整板 DRC，未验证阻抗。', 'Geometry read back and board DRC clean. Impedance unverified.')
        : t('整板检查未通过，请查看 DRC。', 'Board checks failed. See DRC.')}</p>
    </section>}
    {escape && <section className="rounded border border-slate-700 p-2">
      <strong className={escape.verified ? 'text-teal-200' : 'text-rose-300'}>
        {t('BGA 扇出', 'BGA fanout')} · {escape.ref} · {escape.layers.join(' / ')}
      </strong>
      <p>{t('球距','Pitch')} {fmt(escape.pitchMm)} mm · {t('线宽','Width')} {fmt(escape.width)} mm · {t('设定间距','Requested clearance')} {fmt(escape.clearance)} mm</p>
      <p>{t('通孔','Through vias')} × {escape.viaCount} · Ø{fmt(escape.viaSize)} / Ø{fmt(escape.drill)} mm</p>
      <RouteGeometry route={escape} zh={zh}/>
      {escape.nets.map((n,i)=><p key={n} style={{color: colors[i]}}>
        {escape.ref}.{escape.balls[i]} → {escape.targets[i]} · {n} · {fmt(escape.lengthsMm[i])} mm
      </p>)}
      <p>{escape.verified ? t('走线与过孔已回读，整板 DRC 通过。长度不含孔筒。','Tracks and vias read back. Board DRC clean. Lengths exclude via barrels.')
        : t('整板检查未通过，请查看 DRC。', 'Board checks failed. See DRC.')}</p>
    </section>}
    {local && <section className="rounded border border-slate-700 p-2">
      <strong className={local.verified?'text-teal-200':'text-rose-300'}>{t('局部重布线','Local rerouting')} · {t('总线长减少','Total length saved')} {fmt(local.savedMm)} mm</strong>
      <div className="max-h-96 overflow-auto">
        {('parts' in local?local.parts:[local]).map(m=><div className="my-1 border-t border-slate-700 py-1" key={m.ref}>
          <p className={m.verified?'text-teal-200':'text-rose-300'}>{m.ref} · {point(m.from)} → {point(m.to)}</p>
          <p>{t('候选位置','Candidates')} {m.candidates} · {m.layer} · {fmt(m.width)} mm</p>
          {m.members.map(n=><p key={n.net}>{n.net} · {fmt(n.beforeMm)} → {fmt(n.afterMm)} mm</p>)}
        </div>)}
      </div>
      <p>{local.verified?t('已回读器件和走线，整板 DRC 通过。','Placement and traces verified. Board DRC clean.'):
        t('线长未缩短或整板检查未通过。','No reduction or board checks failed.')}</p>
    </section>}
    {tuning && <section className="rounded border border-slate-700 p-2">
      <strong className={tuning.verified ? 'text-teal-200' : 'text-rose-300'}>
        {t('等长目标', 'Target length')} · {fmt(tuning.targetMm)} mm
      </strong>
      {tuning.members.map(m=><p key={m.net}>{m.net} · {fmt(m.beforeMm)} → {fmt(m.afterMm)} mm</p>)}
      <p>{tuning.verified ? t('线长已回读，整板 DRC 通过。', 'Lengths read back and board DRC clean.')
        : t('整板检查未通过，请查看 DRC。', 'Board checks failed. See DRC.')}</p>
    </section>}
    {!!signals?.length && <section className="space-y-2">
      <strong>{t('信号约束复核', 'Signal constraints')}</strong>
      {signals.map((s, i) => 'members' in s ? <div key={i}>
        <p className="text-teal-200">ΔL {fmt(s.deltaMm)} mm {s.timing && <>· Δt ≈ {fmt(s.skewPs)} ps</>}</p>
        {s.coupling?.map(c=><p key={c.net}>{c.net} · {t('平行耦合','Parallel')} {fmt(c.coupledMm)} mm · {t('未耦合','Uncoupled')} {fmt(c.uncoupledMm)} mm {c.first && <>· {c.first.layer} {point(c.first.at)}</>}</p>)}
        {s.members.map(m => <p key={m.net}>{m.net} · {fmt(m.mm)} mm {s.timing && <>· ≈ {fmt(m.ps)} ps</>}</p>)}
      </div> : <div key={i}>
        <p>{s.net} → {s.reference} · {t('有缺口线段', 'Segments with gaps')} {s.gaps}/{s.segments}</p>
        {s.anchorVia && <p>{t('回流锚点','Return anchor')} {point(s.anchorVia)} · {s.anchorFound?'✓':'?'} · {t('排除铜区','Excluded fills')} {s.excludedFills}</p>}
        {s.corridorMm!=null && <p>{t('参考带宽度','Reference corridor')} {s.corridorMm} mm · {t('过窄线段','Narrow segments')} {s.narrow}
          {s.firstNarrow && <> · {s.firstNarrow.layer} {point(s.firstNarrow.from)} → {point(s.firstNarrow.to)} · {fmt(s.firstNarrow.clearanceMm)} mm</>}</p>}
        {!!s.missingLayers.length && <p>{t('未指定参考层或缺少填充', 'Missing mapping or fill')} · {s.missingLayers.join(', ')}</p>}
        {s.firstGap && <p>{s.firstGap.layer} → {s.firstGap.plane} · {point(s.firstGap.at)}</p>}
        {s.stitchMm != null && <p>{s.stitchMm} mm {t('内缺少回流通孔', 'radius, missing return vias')} · {s.missingStitch} {s.firstVia && point(s.firstVia)}</p>}
      </div>)}
      <p className="text-slate-400">{t('时延按输入参数估算。回流检查仅核对已保存的铺铜和邻近通孔，孔边避让区需人工复核。',
        'Delay uses supplied estimates. Review saved plane coverage, nearby vias and antipads manually.')}</p>
    </section>}
  </div>;
}
