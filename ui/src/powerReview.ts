import type { I2cReport } from './i2cReview';
import type { MosfetReport } from './mosfetReview';

export type ReviewPlan = {
  power?: PowerPlan;
  i2c?: NonNullable<I2cReport['inputs']>;
  mosfet?: NonNullable<MosfetReport['inputs']>;
};
export type Triple = [number, number, number];
export type RailInput = {
  volts?: number;
  toleranceV?: number;
  limitMa?: number;
  headroomV?: number;
  loadsMa?: Record<string, Triple>;
  extraMa?: Triple;
};
export type PowerPlan = Record<string, RailInput>;
export type Rail = {
  net: string;
  drivers: string[];
  upstream: string | null;
  loads: Record<string, string[]>;
  knownMa: Triple;
  effectiveLimitMa: number | null;
  marginMa: Triple | null;
  powerMw: Triple | null;
  lossMw: Triple | null;
  availableV: number | null;
  complete: boolean;
};
export type Limits = {
  source: string;
  page: number;
  sha256: string | null;
  package: string;
  inputs: {pin: string; name: string; minV: number; maxV: number}[];
  ldo: {output: string; nominalV: number; limitMa: number; page: number; testV: number} | null;
};
export type PowerReport = {
  rails: Rail[];
  inputs: PowerPlan | null;
  devices: {ref: string; mpn: string; matched: boolean}[];
  sources: Record<string, Limits>;
};

export function powerKey(workspace: string, room: string | null, file: string, revision: string) {
  return JSON.stringify([workspace, room, file, revision]);
}

export function powerPlan(rails: Rail[], data: FormData, zh: boolean): PowerPlan {
  return Object.fromEntries(rails.map((rail, i) => {
    const get = (name: string) => {
      const raw = data.get(i + '-' + name);
      if (raw == null || raw === '') return undefined;
      const n = Number(raw);
      if (!Number.isFinite(n) || n < 0) throw Error(rail.net + (zh ? ' · 数值无效' : ' · Invalid number'));
      return n;
    };
    const read = (key: string, label: string) => {
      const values = [0,1,2].map(j => get(key + '-' + j));
      if (values.every(v => v === undefined)) return;
      if (values.includes(undefined)) throw Error(rail.net + ' · ' + label +
        (zh ? ' · 请填完三种工况或整行留空' : ' · Enter all three modes or leave the entire row blank'));
      return values as Triple;
    };
    const volts = get('volts');
    const toleranceV = get('toleranceV');
    if (toleranceV && (!volts || toleranceV >= volts))
      throw Error(rail.net + (zh ? ' · 偏差需小于标称电压' : ' · Tolerance must be less than nominal voltage'));
    const loadsMa = Object.fromEntries(Object.keys(rail.loads).flatMap((ref, row) => {
      const v = read('load' + row, ref);
      return v ? [[ref, v]] : [];
    }));
    return [rail.net, {volts, toleranceV, limitMa: get('limitMa'), headroomV: get('headroomV'),
      loadsMa, extraMa: read('extra', zh ? '其他负载' : 'Other loads')}];
  }));
}

export function powerFindings(rows: string[][]) {
  const groups = new Map<string, {severity: string; rule: string; refs: Set<string>; detail: string}>();
  for (const [source, severity, rule, ref, ...fields] of rows) {
    if (source !== 'Power') continue;
    const detail = rule === 'power.range' ? fields.slice(2,5).join(' · ')
      : ['power.over','power.dropout','power.current','power.inputs'].includes(rule) ? fields.slice(0,-1).join(' · ') : '';
    const key = JSON.stringify([severity, rule, detail]);
    const group = groups.get(key) ?? {severity, rule, refs: new Set<string>(), detail};
    if (ref) group.refs.add(ref);
    groups.set(key, group);
  }
  return [...groups.values()].sort((a,b)=>Number(b.severity==='error')-Number(a.severity==='error'));
}
