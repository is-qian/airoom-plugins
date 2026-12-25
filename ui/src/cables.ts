import type {Formulas} from './solid';

type Point=[number,number,number];
export type Cable=Formulas & {gramsPerMeter?:number;points:Point[];diameter:number;radius:number;minRadius:number;allowance:number;available?:number};
export type CableResult=Omit<Cable,'points'|'formulas'> & {
  name:string;length:number;required:number;spare:number|null;straight:number;arcLength:number;
  bends:{point:number;angle:number;trim:number}[];issues:string[];
};

export function validCable(c:Cable){
  return Array.isArray(c?.points)&&c.points.length>=2&&c.points.length<=12&&
    c.points.every(p=>Array.isArray(p)&&p.length===3&&p.every(Number.isFinite))&&
    [c.diameter,c.radius,c.minRadius,c.allowance].every(Number.isFinite)&&
    (c.gramsPerMeter===undefined||Number.isFinite(c.gramsPerMeter))&&
    (c.available===undefined||Number.isFinite(c.available));
}

export function removePoint(c:Cable,index:number):Cable {
  if(c.points.length<=2 || index<0 || index>=c.points.length)return c;
  const formulas:Record<string,string>={};
  for(const [key,value] of Object.entries(c.formulas??{})){
    const m=/^points\.(\d+)\.([012])$/.exec(key);
    if(m&&+m[1]===index)continue;
    const field=m&&+m[1]>index?'points.'+(+m[1]-1)+'.'+m[2]:key;
    formulas[field]=value;
  }
  return {...c,points:c.points.filter((_,i)=>i!==index),formulas:Object.keys(formulas).length?formulas:undefined};
}

export function extendRoute(c:Cable):Cable{
  if(c.points.length>=12)return c;
  const [a,b]=c.points.slice(-2);
  const next:Point=[...b];
  const delta=b.map((v,i)=>Math.abs(v-a[i]));
  const axis=delta.indexOf(Math.min(...delta));
  next[axis]+=Math.max(20,c.radius*3);
  return {...c,points:[...c.points,next]};
}
