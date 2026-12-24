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
  lengthMm: number;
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

export function RoutingReview({ zh, routing, pair, signals }: {
  zh: boolean; routing?: Routing; pair?: Pair; signals?: Signal[];
}) {
  if (!routing && !pair && !signals?.length) return null;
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
        {t('差分对', 'Differential pair')} · {pair.nets.join(' / ')} · {pair.layer}
      </strong>
      <p>{t('线宽', 'Width')} {fmt(pair.width)} mm · {t('边间距', 'Edge gap')} {fmt(pair.gap)} mm</p>
      <p>{t('平行段', 'Parallel run')} {fmt(pair.coupledMm)} mm · {t('每根总长', 'Each trace')} {fmt(pair.lengthMm)} mm</p>
      <p>{pair.verified ? t('已回读几何并通过整板 DRC，未验证阻抗。', 'Geometry read back and board DRC clean. Impedance unverified.')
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
