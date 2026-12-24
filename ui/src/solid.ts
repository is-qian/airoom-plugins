export type XY = [number, number];
export type Dimension = {edge:number; dx?:number; dy?:number};
export type Profile = {kind:'extrude'|'revolve'; points:XY[]; dimensions?:Dimension[]; height?:number};
export type Mate = {contact?:boolean; axes?:[number,number]; plane:'bottom'|'top'|'above'|'below'; distance:number; angle:number};
export type Piece = {name:string; parent?:string; features:{kind:string}[]} &
  ({at:number[];turn?:number;mate?:never}|{at?:never;turn?:never;mate:Mate});
export type Plan = {parts:Piece[]; clearance?:number};

function validMate(m:Mate) {
  return m && (m.contact===undefined||typeof m.contact==='boolean') && ['bottom','top','above','below'].includes(m.plane) && Number.isFinite(m.distance)
    && Number.isFinite(m.angle) && (m.axes===undefined || (Array.isArray(m.axes) && m.axes.length===2 && m.axes.every(Number.isInteger)));
}

export function profile(f:{kind:string}): f is Profile {
  const {points,dimensions=[]}=f as Profile;
  return (f.kind==='extrude'||f.kind==='revolve') && Array.isArray(points) && points.length>=3 && points.length<=64
    && points.every(p=>Array.isArray(p)&&p.length===2&&p.every(v=>Number.isFinite(v)&&Math.abs(v)<=1000))
    && Array.isArray(dimensions) && dimensions.length<=points.length && dimensions.every(d=>
      Number.isInteger(d?.edge) && d.edge>0 && d.edge<=points.length &&
      (d.dx===undefined||Number.isFinite(d.dx)) && (d.dy===undefined||Number.isFinite(d.dy)));
}

export function solidPlan(text:string):Plan|undefined {
  try {
    const p=JSON.parse(text);
    if (!Array.isArray(p?.parts) || p.parts.length<1 || p.parts.length>8 ||
        (p.clearance!==undefined && !Number.isFinite(p.clearance))) return;
    for(const part of p.parts) {
      if(typeof part?.name!=='string' || (part.mate!==undefined
          ? (!validMate(part.mate) || !part.parent || part.at!==undefined || part.turn!==undefined)
          : (!Array.isArray(part.at) || part.at.length!==3 || !part.at.every(Number.isFinite) ||
            (part.turn!==undefined && !Number.isFinite(part.turn)))) ||
          (part.parent!==undefined && typeof part.parent!=='string') ||
          !Array.isArray(part.features) || part.features.length>24 || !part.features.every((f:unknown)=>typeof (f as {kind?:unknown})?.kind==='string'))return;
    }
    return p;
  }catch{return;}
}

export function solidRequest(text:string, linked:boolean, path:string, revision?:string) {
  const plan=solidPlan(text);
  if(!plan || (linked && (!path || !revision))) return;
  return linked ? {action:'solid',plan,path,revision} : {action:'solid',plan};
}

// A locked edge couples its two vertices only on the specified coordinate.
function connected(f:Profile, start:number, key:'dx'|'dy', except?:number) {
  const group=new Set([start]);
  for(const i of group) {
    for(const d of f.dimensions??[]) {
      if(d.edge===except || d[key]===undefined) continue;
      const a=d.edge-1,b=d.edge%f.points.length;
      if(a===i) group.add(b);
      if(b===i) group.add(a);
    }
  }
  return group;
}

function allowed(f:Profile) {
  return f.points.every(([x,y])=>Math.abs(x)<=1000 && Math.abs(y)<=1000 && (f.kind!=='revolve'||x>=0));
}

export function movePoint(f:Profile,i:number,to:XY):Profile|undefined {
  const points=f.points.map(p=>[...p] as XY);
  for(const k of [0,1] as const) {
    const delta=to[k]-points[i][k];
    for(const j of connected(f,i,k?'dy':'dx')) points[j][k]+=delta;
  }
  const out={...f,points};
  if(allowed(out))return out;
}

export function setDimension(f:Profile,i:number,key:'dx'|'dy',value?:number):Profile|undefined {
  const edge=i+1, end=edge%f.points.length;
  const dimensions=(f.dimensions??[]).filter(d=>d.edge!==edge);
  const d={...f.dimensions?.find(d=>d.edge===edge),edge};
  const points=f.points.map(p=>[...p] as XY);
  if(value===undefined) delete d[key];
  else {
    const k=key==='dx'?0:1;
    const delta=points[i][k]+value-points[end][k];
    const group=connected(f,end,key,edge);
    if(group.has(i)&&Math.abs(delta)>1e-7)return;
    for(const j of group)points[j][k]+=delta;
    d[key]=value;
  }
  if(d.dx!==undefined || d.dy!==undefined)dimensions.push(d);
  const out={...f,points,dimensions};
  if(allowed(out))return out;
}

export function editVertex(f:Profile,i:number,insert:boolean):Profile|undefined {
  const n=f.points.length, a=f.points[i], b=f.points[(i+1)%n];
  if(insert?n>=64:n<=3)return;
  if(f.dimensions?.some(d=>d.edge===i+1 || (!insert && d.edge%n===i)))return;
  const points=f.points.slice();
  if(insert)points.splice(i+1,0,[(a[0]+b[0])/2,(a[1]+b[1])/2]);
  else points.splice(i,1);
  const dimensions=f.dimensions?.map(d=>d.edge<=i+1?d:{...d,edge:d.edge+(insert?1:-1)});
  return {...f,points,dimensions};
}

export function newSketch(kind:Profile['kind']):Plan {
  const points=kind==='extrude'?[[0,0],[32,0],[32,18],[0,18]]:[[0,0],[6,0],[6,12],[0,12]];
  const feature={kind,op:'new',at:[0,0,0],points,...(kind==='extrude'?{height:4}:{})};
  return {parts:[{name:'Part1',at:[0,0,0],features:[feature]}]};
}
