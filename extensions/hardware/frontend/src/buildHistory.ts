import type {Plan} from './solid';

type Part={name:string;volume:number;bounds:number[];pose:number[][]};
type Model={parts:Part[];meshes?:string[]};
type Check={pair:string[];gap:number;minimum:number;overlap:number;status:string};
type Result=Model & {status:string;checks:Check[];parameters?:{values:Record<string,number>};systemMass?:{massG?:number;centerMm?:number[]};massProperties?:{massG?:number}};
export type Build=Model & {id:number;scope:string;source:string;blocked:boolean;
  values:Record<string,number>;massG?:number;systemG?:number;systemCenter?:number[];checks:Check[]};

export function recordBuild(history:Build[],scope:string,plan:Plan,report:Result):Build[]{
  const source=JSON.stringify(plan);
  const item={id:(history[0]?.id??0)+1,scope,source,blocked:report.status!=='clear',
    parts:report.parts,meshes:report.meshes,values:report.parameters?.values??{},
    systemG:report.systemMass?.massG,systemCenter:report.systemMass?.centerMm,
    massG:report.massProperties?.massG,checks:report.checks};
  return [item,...history.filter(b=>b.scope===scope&&b.source!==source).slice(0,3)];
}

export function compareEvidence(before:Build,after:Build){
  const a=new Map(Object.entries(before.values)),b=new Map(Object.entries(after.values));
  const values=Array.from(new Set([...a.keys(),...b.keys()]))
    .filter(k=>a.get(k)!==b.get(k)).map(name=>({name,from:a.get(name),to:b.get(name)}));
  const pairs=(build:Build)=>new Map(build.checks.map(c=>[JSON.stringify([...c.pair].sort()),c]));
  const prev=pairs(before),next=pairs(after);
  const checks=Array.from(new Set([...prev.keys(),...next.keys()])).flatMap(key=>{
    const from=prev.get(key),to=next.get(key);
    if(from&&to&&from.gap===to.gap&&from.minimum===to.minimum&&from.overlap===to.overlap&&from.status===to.status)return [];
    return [{key,pair:(to??from!).pair,from,to}];
  });
  return {values,checks};
}

export function compareBuilds(before:Model,after:Model){
  const all=new Set([...before.parts,...after.parts].map(p=>p.name));
  return Array.from(all,name=>{
    const a=before.parts.find(p=>p.name===name),b=after.parts.find(p=>p.name===name);
    const volume=(b?.volume??0)-(a?.volume??0);
    if(!a||!b)return {name,volume,change:a?'removed':'added'} as const;
    const span=(p:Part,i:number)=>p.bounds[i+3]-p.bounds[i];
    const size=[0,1,2].map(i=>span(b,i)-span(a,i));
    const shift=b.pose.map((row,i)=>row[3]-a.pose[i][3]);
    // trace(Rb Raᵀ) uses only the rotational part of the two rigid poses.
    let trace=0;
    for(let i=0;i<3;i++)for(let j=0;j<3;j++)trace+=a.pose[i][j]*b.pose[i][j];
    const turn=Math.acos(Math.min(1,Math.max(-1,(trace-1)/2)))*180/Math.PI;
    return {name,volume,change:'paired',size,shift,turn} as const;
  });
}
