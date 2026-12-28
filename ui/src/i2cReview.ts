import type {PowerPlan} from './powerReview';

type Input = {
  modeKhz?: number;
  capPf?: number;
  tolerancePct?: number;
  sinkMa?: number;
  volV?: number;
  highMinV?: number;
  highMaxV?: number;
};
export type ReviewPlan = {power?: PowerPlan; i2c?: Record<string, Input>};
type Line = {
  net: string;
  peer: string | null;
  roles: string[];
  pins: [string, string][];
  pulls: {ref: string; rail: string; value: string; known: boolean}[];
  caps: {ref: string; pf: number | null}[];
  shuntPf: number;
  voltageV: [number, number] | null;
  ohms: number | null;
  budget: Record<'riseNs'|'limitNs'|'minOhms'|'maxOhms'|'limitPf'|'maxPf'|'requiredMa', number | null>;
};
export type I2cReport = {lines: Line[]; inputs: Record<string, Input> | null; source: string};

export const fields = [
  ['capPf', '总电容 pF', 'Total pF', 0.001, 1e9],
  ['tolerancePct', '电阻公差 ±%', 'Resistor ±%', 0, 100],
  ['sinkMa', '灌电流 mA', 'IOL mA', 0.000001, 1000],
  ['volV', '低电平上限 V', 'VOL max V', 0.000001, 1000],
  ['highMinV', '高电平下限 V', 'High min V', 0.000001, 1000],
  ['highMaxV', '允许上限 V', 'High max V', 0.000001, 1000],
] as const;

export function i2cPlan(lines: Line[], data: FormData, zh: boolean) {
  const entries: [string, Input][] = [];
  lines.forEach(({net}, i) => {
    const input: Input = {};
    const bad = () => Error(net + (zh ? ' · 请核对模式、公差和电气限值' : ' · Check mode, tolerance and pin limits'));
    for (const [key,,,min,max] of [['modeKhz', '', '', 100, 1000], ...fields] as const) {
      const raw = data.get('line-'+i+'-'+key);
      if (raw == null || raw === '') continue;
      const n = Number(raw);
      if (!Number.isFinite(n) || n < min || n > max || (key==='modeKhz' && ![100,400,1000].includes(n))
        || (key==='tolerancePct' && n>=100)) throw bad();
      input[key] = n;
    }
    const {highMinV:lo, highMaxV:hi, volV} = input;
    if (lo && ((hi && lo>hi) || (volV && volV>=lo))) throw bad();
    if (Object.keys(input).length) entries.push([net, input]);
  });
  return entries.length ? Object.fromEntries(entries) : undefined;
}
