import type {Plan} from './solid';

export type MassInputs={
  limitG?:number; trayDensityGcm3?:number; lidDensityGcm3?:number; boardDensityGcm3?:number;
  componentG?:Record<string,number>; pcba?:{massG?:number;x?:number;y?:number;z?:number};
};
export type SystemMass={
  status:'clear'|'over_limit'|'incomplete';knownMassG:number;massG?:number;centerMm?:number[];
  limitG:number|null;marginG?:number|null;missing:string[];unknownRefs:string[];
  items:{kind:'part'|'fastener'|'board'|'component'|'case'|'cable'|'pcba';name:string;massG:number;centerMm:number[];
    densityGcm3?:number;volumeMm3?:number;lengthMm?:number;gramsPerMeter?:number}[];
};

export function validMassInputs(v:MassInputs){
  const numbers=(o:object,fields?:string[])=>!!o&&typeof o==='object'&&!Array.isArray(o)&&
    Object.entries(o).every(([k,n])=>(!fields||fields.includes(k))&&Number.isFinite(n));
  if(!v||typeof v!=='object'||Array.isArray(v))return false;
  const {pcba,componentG,...rest}=v;
  return numbers(rest,['limitG','trayDensityGcm3','lidDensityGcm3','boardDensityGcm3'])&&
    (pcba===undefined||numbers(pcba,['massG','x','y','z']))&&
    (componentG===undefined||numbers(componentG))&&
    !(pcba&&(v.boardDensityGcm3!==undefined||Object.keys(componentG??{}).length));
}

export function removeCase(plan:Plan):Plan{
  const next={...plan,enclosure:undefined};
  if(plan.systemMass)next.systemMass={...plan.systemMass,trayDensityGcm3:undefined,lidDensityGcm3:undefined};
  return next;
}

export function reviewCenter(report:{systemMass?:SystemMass;massProperties?:{centerMm?:number[]};board?:unknown;cables?:unknown;fixedMeshes?:unknown}){
  if(!report.systemMass)return report.massProperties?.centerMm;
  if((report.board||report.cables)&&!report.fixedMeshes)return;
  return report.systemMass.centerMm;
}
