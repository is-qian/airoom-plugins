import type { I2cReport } from './i2cReview';
import type { MosfetReport } from './mosfetReview';

export type ReviewPlan = {
  firmware?: import("./boardOptimization").FirmwareInput;
  power?: PowerPlan;
  i2c?: NonNullable<I2cReport['inputs']>;
  mosfet?: NonNullable<MosfetReport['inputs']>;
};
export type Triple = [number, number, number];
export type RailInput = {
  copper?: { sourcePad:string; extraPad?:string; copperUm:number; platingUm:number; tempC:number; maxDropMv:number; traceAMm2:number; viaAMm2:number };
  volts?: number;
  toleranceV?: number;
  limitMa?: number;
  headroomV?: number;
  loadsMa?: Record<string, Triple>;
  extraMa?: Triple;
  thermal?: {ambientC: number; thetaJa: number; limitC: number};
  dcdc?: {ref: string; upstream: string; efficiencyPct: Triple; noLoadMa?: number};
};
export type PowerPlan = Record<string, RailInput>;
export type Rail = {
  net: string;
  drivers: string[];
  driverPads: string[];
  copper: {
    sourcePad:string; cells:number; planeLayer:string; pitchMm:number; viaCount:number; limitMv:number;
    maxDropMv:Triple; minPadV:Triple|null; lossMw:Triple;
    pads:{pad:string; ma:Triple; dropMv:Triple}[];
    hotspots:{mode:string; kind:string; location:string; at:number[]; density:number; currentMa:number; limitMa:number}[];
  } | null;
  upstream: string | null;
  loads: Record<string, string[]>;
  dcdcCandidate: string | null;
  thermal: {worstLossMw: Triple; riseC: Triple; junctionC: Triple; marginC: Triple; deratedMa: Triple; marginMa: Triple} | null;
  knownMa: Triple;
  worstMa: Triple;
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
  let copperRails=0;
  return Object.fromEntries(rails.map((rail, i) => {
    const get = (name: string) => {
      const raw = data.get(i + '-' + name);
      if (raw == null || raw === '') return undefined;
      const n = Number(raw);
      if (!Number.isFinite(n) || (n < 0 && name !== 'tempC' && name !== 'ambientC' && name !== 'limitC')) throw Error(rail.net + (zh ? ' · 数值无效' : ' · Invalid number'));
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
    let thermal: RailInput['thermal'];
    const ambientC = get('ambientC'), thetaJa = get('thetaJa'), limitC = get('limitC');
    if ([ambientC, thetaJa, limitC].some(v => v !== undefined)) {
      if (!rail.upstream || rail.dcdcCandidate || ambientC == null || limitC == null || thetaJa == null ||
        Math.min(ambientC, limitC) < -273.15 || Math.max(ambientC, limitC) > 500 || thetaJa < 0.01 || thetaJa > 10000)
        throw Error(rail.net + (zh ? ' · 请核对环境温度、热阻和结温上限' : ' · Check ambient, thermal resistance and junction limit'));
      thermal = {ambientC, thetaJa, limitC};
    }
    let dcdc: RailInput['dcdc'];
    if (data.has(i + '-convert')) {
      const efficiencyPct = read('eta', 'DC-DC');
      const noLoadMa = get('noLoadMa');
      if (!rail.dcdcCandidate || rail.drivers.length !== 1 || !efficiencyPct || efficiencyPct.some(v=>v<0.01 || v>100))
        throw Error(rail.net + (zh ? ' · 请填三种工况的整级效率 0.01–100%' : ' · Enter three overall efficiencies from 0.01 to 100%'));
      dcdc = {ref: rail.drivers[0], upstream: rail.dcdcCandidate, efficiencyPct, noLoadMa};
    }
    const extraMa = read('extra', zh ? '其他负载' : 'Other loads');
    const pad = (key:string) => String(data.get(i+'-'+key) ?? '').trim();
    const sourcePad = pad('sourcePad'), extraPad = pad('extraPad') || undefined;
    const copperUm=get('copperUm'), platingUm=get('platingUm'), tempC=get('tempC');
    const maxDropMv=get('maxDropMv'), traceAMm2=get('traceAMm2'), viaAMm2=get('viaAMm2');
    let copper: RailInput['copper'];
    if (sourcePad || extraPad || [copperUm,platingUm,tempC,maxDropMv,traceAMm2,viaAMm2].some(n=>n!=null)) {
      if (++copperRails>4) throw Error(zh?'最多检查四条电源轨':'Select at most four copper rails');
      const validPad=(s:string)=>/^.+[.][^.]+$/.test(s);
      if (!validPad(sourcePad) || (extraPad && (!validPad(extraPad) || sourcePad===extraPad)) || (!extraPad && extraMa?.some(n=>n>0)) ||
        copperUm==null || copperUm<1 || copperUm>500 || platingUm==null || platingUm<1 || platingUm>200 ||
        tempC==null || tempC< -60 || tempC>200 || maxDropMv==null || maxDropMv<0.001 || maxDropMv>100000 ||
        traceAMm2==null || traceAMm2<0.001 || traceAMm2>10000 || viaAMm2==null || viaAMm2<0.001 || viaAMm2>10000)
        throw Error(rail.net + (zh?' · 请核对供电及其他负载焊盘、铜厚、温度与限值':' · Check source and other load pads, copper, temperature and limits'));
      copper={sourcePad,extraPad,copperUm,platingUm,tempC,maxDropMv,traceAMm2,viaAMm2};
    }
    return [rail.net, {volts, thermal, dcdc, copper, toleranceV, limitMa: get('limitMa'), headroomV: get('headroomV'),
      loadsMa, extraMa}];
  }));
}

export function powerFindings(rows: string[][]) {
  const groups = new Map<string, {severity: string; rule: string; refs: Set<string>; detail: string}>();
  for (const [source, severity, rule, ref, ...fields] of rows) {
    if (source !== 'Power') continue;
    const detail = rule === 'power.range' ? fields.slice(2,5).join(' · ')
      : ['power.over','power.dropout','power.current','power.inputs','power.hot','power.thermal','power.conversion','power.copper','power.density','power.drop','power.padLow'].includes(rule) ? fields.slice(0,-1).join(' · ') : '';
    const key = JSON.stringify([severity, rule, detail]);
    const group = groups.get(key) ?? {severity, rule, refs: new Set<string>(), detail};
    if (ref) group.refs.add(ref);
    groups.set(key, group);
  }
  return [...groups.values()].sort((a,b)=>Number(b.severity==='error')-Number(a.severity==='error'));
}
