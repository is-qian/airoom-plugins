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
  };
  lengthsMm: number[];
  layers: string[];
  minGapMm: number;
  turns: number;
  viaPairs: number;
  extraMm: number;
  deltaMm: number;
  verified: boolean;
};
export type Tuning = {
  targetMm: number;
  members: { net: string; beforeMm: number; afterMm: number }[];
  verified: boolean;
};
export type Signal =
  | {
      members: { net: string; mm: number | null; ps: number | null; vias: number | null }[];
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
      missingLayers: string[];
      stitchMm: number | null;
      missingStitch: number;
      firstVia?: Point;
    };

const colors = ['#5eead4', '#fbbf24'];

function PairGeometry({ pair, zh }: {pair: Pair; zh: boolean}) {
  const [layer, select] = useState('');
  const data = pair.geometry;
  if (!data?.segments.length) return null;
  const points = data.segments.flatMap(([, , a, b]) => [a, b]);
  const margin = Math.max(0.75, pair.width, ...data.vias.map(([, , size])=>size));
  const bounds = [0, 1].map(k => {
    const values = points.map(p => p[k]);
    const start = Math.min(...values) - margin;
    return [start, Math.max(...values) + margin - start];
  });
  const [[x, width], [y, height]] = bounds;
  return <figure className="my-2">
    <figcaption className="flex flex-wrap items-center gap-2 text-slate-300">
      {zh ? '差分走线与通孔' : 'Pair tracks and through vias'}
      <select className="bg-slate-950 p-1 rounded" value={layer} onChange={e=>select(e.target.value)}
        aria-label={zh ? '差分路径铜层' : 'Pair trace layer'}>
        <option value="">{zh ? '叠加各层' : 'All layers'}</option>
        {[...new Set(pair.layers)].map(l=><option key={l}>{l}</option>)}
      </select>
    </figcaption>
    <svg viewBox={[x, y, width, height].join(' ')} role="img" aria-label={pair.nets.join(' / ')}
      className="w-full rounded bg-slate-950 mt-1" style={{height: Math.max(92, Math.min(250, 420*height/width))}}>
      {data.segments.map(([i,l,a,b],k) => (!layer || layer===l) &&
        <line key={k} x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} stroke={colors[i]} strokeWidth={pair.width} strokeLinecap="round">
          <title>{pair.nets[i]} · {l}</title>
        </line>)}
      {data.vias.map(([i,[x,y],size,drill],k)=><g key={k}>
        <title>{pair.nets[i]} · Ø{size} / Ø{drill} mm</title>
        <circle cx={x} cy={y} r={size/2} fill={colors[i]} />
        <circle cx={x} cy={y} r={drill/2} fill="#020617" />
      </g>)}
    </svg>
  </figure>;
}

export function RoutingReview({ zh, routing, pair, tuning, signals }: {
  zh: boolean; routing?: Routing; pair?: Pair; tuning?: Tuning; signals?: Signal[];
}) {
  if (!routing && !pair && !tuning && !signals?.length) return null;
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
      <PairGeometry pair={pair} zh={zh}/>
      {pair.nets.map((n,i)=><p key={n} style={{color: colors[i]}}>{n} · {fmt(pair.lengthsMm[i])} mm</p>)}
      <p>ΔL {fmt(pair.deltaMm)} mm</p>
      <p>{pair.verified ? t('已回读几何并通过整板 DRC，未验证阻抗。', 'Geometry read back and board DRC clean. Impedance unverified.')
        : t('整板检查未通过，请查看 DRC。', 'Board checks failed. See DRC.')}</p>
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
        {s.members.map(m => <p key={m.net}>{m.net} · {fmt(m.mm)} mm {s.timing && <>· ≈ {fmt(m.ps)} ps</>}</p>)}
      </div> : <div key={i}>
        <p>{s.net} → {s.reference} · {t('有缺口线段', 'Segments with gaps')} {s.gaps}/{s.segments}</p>
        {!!s.missingLayers.length && <p>{t('未指定参考层或缺少填充', 'Missing mapping or fill')} · {s.missingLayers.join(', ')}</p>}
        {s.firstGap && <p>{s.firstGap.layer} → {s.firstGap.plane} · {point(s.firstGap.at)}</p>}
        {s.stitchMm != null && <p>{s.stitchMm} mm {t('内缺少回流通孔', 'radius, missing return vias')} · {s.missingStitch} {s.firstVia && point(s.firstVia)}</p>}
      </div>)}
      <p className="text-slate-400">{t('时延按输入参数估算。回流检查仅核对已保存的铺铜和邻近通孔，孔边避让区需人工复核。',
        'Delay uses supplied estimates. Review saved plane coverage, nearby vias and antipads manually.')}</p>
    </section>}
  </div>;
}
