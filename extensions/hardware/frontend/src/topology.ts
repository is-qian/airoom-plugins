import type {Plan} from './solid';

type Point=[number,number,number];
export type Topology={
  positions:Point[];
  faces:{name:string;surface:NativeSurface;triangles:Point[]}[];
  edges:{name:string;curve:{type:string};path:number[];bounds:{between?:number[]}}[];
};
export type Operation='shell'|'offset_face'|'fillet'|'chamfer';

export const materials:Record<string,string>={
  Aluminum:'铝',Steel:'钢','Stainless Steel':'不锈钢',Brass:'黄铜',Copper:'铜',Titanium:'钛',
  'Cast Iron':'铸铁','ABS Plastic':'ABS 塑料',PLA:'PLA',Nylon:'尼龙',Polycarbonate:'聚碳酸酯',Oak:'橡木',Glass:'玻璃'
};

export function topologyPlan(p:Plan['parts'][number],parameters?:Plan['parameters']) {
  return {...(parameters?{parameters}:{}),parts:[{name:p.name,at:[0,0,0],features:p.features}]};
}

export function removable(plan:Plan,part:number,index:number){
  const p=plan.parts[part];
  return index>0 && index===p.features.length-1 && p.mate?.axes?.[1]!==index+1 &&
    !plan.parts.some(child=>child.parent===p.name && child.mate?.axes?.[0]===index+1);
}

export function selectedFeature(data:Topology,op:Operation,index:number,value:number){
  if(!Number.isFinite(value)||Math.abs(value)>1000||Math.abs(value)<.01)return;
  if(op==='offset_face'||op==='shell'){
    const face=data.faces[index]?.name;
    if(!face?.startsWith('F')||data.faces.filter(f=>f.name===face).length!==1)return;
    if(op==='shell')return value>0?{kind:op,face,thickness:value}:undefined;
    return {kind:op,face,distance:value};
  }
  const edge=data.edges[index];
  if(value<0||!edge?.name?.startsWith('F')||data.edges.filter(e=>e.name===edge.name).length!==1)return;
  const {path,bounds,curve}=edge;
  if(bounds?.between?.length!==2||bounds.between[0]===bounds.between[1]||path.length<2)return;
  // A chord midpoint on a curved edge can snap to a neighbouring feature.
  const a=data.positions[path[0]],b=data.positions[path[path.length-1]];
  const point=curve.type==='line'?a.map((x,k)=>(x+b[k])/2):path.length>2?data.positions[path[Math.floor(path.length/2)]]:undefined;
  if(!point?.every(n=>Number.isFinite(n)&&Math.abs(n)<=1000))return;
  return {kind:op,edges:[point],targets:[edge.name],...(op==='fillet'?{radius:value}:{distance:value})};
}

const picks=(f:{kind:string})=>['offset_face','fillet','chamfer','shell'].includes(f.kind);

export function canMove(plan:Plan,part:number,from:number,to:number){
  const fs=plan.parts[part]?.features;
  if(!fs||!Number.isInteger(from)||!Number.isInteger(to)||from===to||from<=0||to<=0||
      from>=fs.length||to>=fs.length||fs.slice(Math.min(from,to)).some(picks))return false;
  const order=fs.map((_,i)=>i+1);
  order.splice(to,0,...order.splice(from,1));
  return fs.every((f,i)=>f.seed===undefined||order.indexOf(f.seed)>0&&order.indexOf(f.seed)<order.indexOf(i+1));
}

export function moveFeature(plan:Plan,part:number,from:number,to:number):Plan|undefined{
  if(!canMove(plan,part,from,to))return;
  const next=structuredClone(plan);
  const p=next.parts[part];
  const order=p.features.map((_,i)=>i+1);
  order.splice(to,0,...order.splice(from,1));
  p.features.splice(to,0,...p.features.splice(from,1));
  for(const f of p.features)if(f.seed!==undefined)f.seed=order.indexOf(f.seed)+1;
  for(const piece of next.parts){
    const axes=piece.mate?.axes;
    if(!axes)continue;
    if(piece===p)axes[1]=order.indexOf(axes[1])+1;
    if(piece.parent===p.name)axes[0]=order.indexOf(axes[0])+1;
    if(axes.includes(0))return;
  }
  return next;
}

export function suppressionBlock(plan:Plan,part:number,i:number){
  const p=plan.parts[part],f=p?.features[i];
  if(!f||i===0||f.kind==='fastener')return 'base';
  if(f.suppressed){
    if(f.seed!==undefined&&p.features[f.seed-1]?.suppressed)return 'seed';
    if(picks(f)&&p.features.slice(0,i).some(other=>other.suppressed))return 'upstream';
  }else{
    if(p.features.some(other=>other.seed===i+1&&!other.suppressed))return 'pattern';
    if(p.mate?.axes?.[1]===i+1||plan.parts.some(c=>c.parent===p.name&&c.mate?.axes?.[0]===i+1))return 'mate';
    if(p.features.slice(i+1).some(other=>picks(other)&&!other.suppressed))return 'downstream';
  }
}

export type NativeSurface={type:string;normal?:Point;point?:Point;axis?:Point;origin?:Point;radius?:number};

function vector(p?:Point):p is Point{
  return Array.isArray(p)&&p.length===3&&p.every(Number.isFinite);
}

export function datum(s?:NativeSurface){
  if(!s)return;
  const plane=s.type==='plane';
  const d=plane?s.normal:s.axis,p=plane?s.point:s.origin;
  if(!vector(d)||!vector(p))return;
  const size=Math.hypot(...d);
  if(!Number.isFinite(size)||size<1e-12)return;
  const dir=d.map(x=>x/size);
  if(plane)return {kind:'plane',dir,p} as const;
  if(s.type==='cylinder'&&typeof s.radius==='number'&&s.radius>0&&Number.isFinite(2*s.radius))
    return {kind:'axis',dir,p,diameter:2*s.radius} as const;
}

const dot=(a:number[],b:number[])=>a.reduce((sum,x,i)=>sum+x*b[i],0);
const cross=([x,y,z]:number[],[i,j,k]:number[])=>[y*k-z*j,z*i-x*k,x*j-y*i];

export function measureFaces(first?:NativeSurface,second?:NativeSurface){
  const a=datum(first),b=datum(second);
  if(!a||!b||a.kind!==b.kind)return;
  const sin=Math.hypot(...cross(a.dir,b.dir));
  const angle=Math.atan2(sin,Math.abs(dot(a.dir,b.dir)))*180/Math.PI;
  const parallel=sin<=1e-9;
  const delta=a.p.map((x,i)=>x-b.p[i]);
  const gap=a.kind==='plane'?Math.abs(dot(delta,a.dir)):Math.hypot(...cross(delta,a.dir));
  if(!Number.isFinite(gap))return;
  return {kind:a.kind,angle,parallel,gap:parallel?gap:undefined};
}
