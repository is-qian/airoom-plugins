type Range = [number, number];
type Input = {
  gateOnV?: Range;
  gateOffV?: Range;
  leakageUa?: number;
  tolerancePct?: number;
  driveV?: number;
  offV?: number;
  vgsMinV?: number;
  vgsMaxV?: number;
};
type Diode = { ref: string; correct: boolean | null };
type Device = {
  ref: string;
  kind: string;
  channel: 'N' | 'P' | null;
  pins?: Record<'G' | 'S' | 'D', [string, string]>;
  bias?: {ref: string; value: string}[];
  biasOhms?: number | null;
  highZ?: {worstOhms: number; driveV: number; maxOhms: number | null} | null;
  paths?: {ref: string; net: string; value?: string}[];
  clamps?: Diode[];
  loads?: {ref: string; net: string; diodes: Diode[]}[];
  voltage?: {
    sourceV: Range | null;
    onVgs: Range | null;
    offVgs: Range | null;
    driveV: number | null;
    residualV: number | null;
  };
};
export type MosfetReport = {devices: Device[]; inputs: Record<string, Input> | null};

export const gateFields = [
  ['onLo', '导通栅压下限', 'On gate min'],
  ['onHi', '导通栅压上限', 'On gate max'],
  ['offLo', '关断栅压下限', 'Off gate min'],
  ['offHi', '关断栅压上限', 'Off gate max'],
  ['driveV', '所需导通驱动', 'Required drive'],
  ['offV', '关断驱动上限', 'Off drive limit'],
  ['vgsMinV', 'VGS 负向额定值', 'VGS negative rating'],
  ['vgsMaxV', 'VGS 正向额定值', 'VGS positive rating'],
  ['leakageUa', '高阻态漏电流 µA', 'High-Z leakage µA'],
  ['tolerancePct', '偏置电阻公差 ±%', 'Bias resistor ±%'],
] as const;

export function gateDefaults(input?: Input) {
  return {...input, onLo: input?.gateOnV?.[0], onHi: input?.gateOnV?.[1],
    offLo: input?.gateOffV?.[0], offHi: input?.gateOffV?.[1]};
}

export function mosfetPlan(devices: Device[], data: FormData, zh: boolean) {
  const entries: [string, Input][] = [];
  devices.forEach(({ref, voltage}, i) => {
    if (!voltage) return;
    const bad = () => Error(ref + (zh ? ' · 请填完整电压区间，核对上下限、驱动值和额定值符号'
      : ' · Check interval endpoints, drive levels and signed ratings'));
    const read = (key: typeof gateFields[number][0]) => {
      const raw = data.get('fet-'+i+'-'+key);
      if (raw === null || raw === '') return;
      const value = Number(raw);
      if (!Number.isFinite(value) || Math.abs(value)>(key==='leakageUa'?1e6:1000)) throw bad();
      return value;
    };
    function range(lo?: number, hi?: number): Range | undefined {
      if (lo === undefined && hi === undefined) return;
      if (lo === undefined || hi === undefined || lo>hi) throw bad();
      return [lo, hi];
    }
    const driveV=read('driveV'), offV=read('offV'), vgsMinV=read('vgsMinV'), vgsMaxV=read('vgsMaxV');
    const leakageUa=read('leakageUa'), tolerancePct=read('tolerancePct');
    if ((leakageUa!=null && leakageUa<0) || (tolerancePct!=null && (tolerancePct<0 || tolerancePct>=100))) throw bad();
    if ((driveV!=null && driveV<=0) || (offV!=null && (offV<0 || (driveV!=null && offV>=driveV)))
      || (vgsMinV!=null && vgsMinV>=0) || (vgsMaxV!=null && vgsMaxV<=0)) throw bad();
    const input = {gateOnV:range(read('onLo'),read('onHi')), gateOffV:range(read('offLo'),read('offHi')),
      driveV,offV,vgsMinV,vgsMaxV,leakageUa,tolerancePct};
    if (Object.values(input).some(v=>v!==undefined)) entries.push([ref,input]);
  });
  return entries.length ? Object.fromEntries(entries) : undefined;
}
