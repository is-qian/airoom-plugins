export type Factory = {
  name: string; preset: string; asOf: string; source: string; slotSource?: string; layers: number; thickness: number;
  segments: number; holes: number; findings: number; incomplete: number; omitted: number;
  exportBlocked: boolean;
  limits: {trace:number; gap:number; drill:number; viaRing:number; pthRing:number; pthSlot:number; npthSlot:number};
  observed: Record<string,number>;
};

export function factoryPlan(preset: string) {
  return preset ? {preset} : undefined;
}

export function factoryMetrics(report: Factory, zh: boolean) {
  const {limits, observed} = report;
  const metrics: [string,string,number][] = [
    ['trace', zh?'线宽':'Trace width', limits.trace],
    ['gap', zh?'异网直线间距':'Track gap', limits.gap],
    ['drill', zh?'圆钻孔':'Round drill', limits.drill],
    ['via ring', zh?'过孔孔环':'Via ring', limits.viaRing],
    ['PTH ring', zh?'插件孔环':'PTH ring', limits.pthRing],
    ['PTH slot', zh?'金属化槽宽':'Plated slot', limits.pthSlot],
    ['NPTH slot', zh?'非金属化槽宽':'Non-plated slot', limits.npthSlot],
  ];
  return metrics.filter(([key])=>!key.endsWith(' slot') || observed[key]!=null).map(([key,label,min])=>{
    const value = observed[key];
    return { label, min, actual: value == null ? '—' : String(Number(value.toFixed(6))),
      failed: value != null && value + 1e-9 < min };
  });
}
