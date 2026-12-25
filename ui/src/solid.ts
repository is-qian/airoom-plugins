import {validMassInputs,type MassInputs} from './systemMass.ts';
import {validCable,type Cable} from './cables.ts';
export type XY = [number, number];
export type Dimension = {edge:number; dx?:number; dy?:number; angle?:number; radius?:number};
export type Profile = Feature & {kind:'extrude'|'revolve'; points:XY[]; dimensions?:Dimension[]; height?:number};
type Range=[number,number];
export type Fit={bore:Range;shaft:Range;required:Range;source:string};
export type Mate = {fit?:Fit;contact?:boolean; axes?:[number,number]; plane:'bottom'|'top'|'above'|'below'; distance:number; angle:number};
export type Process={kind:'print';angle:number}|{kind:'cnc';radius:number;wall:number;ratio:number}|{kind:'sheet';thickness:number};
function validProcess(s:Process){
  return s && (s.kind==='print'?Number.isFinite(s.angle):s.kind==='cnc'?[s.radius,s.wall,s.ratio].every(Number.isFinite):s.kind==='sheet'&&Number.isFinite(s.thickness));
}
type Vec=[number,number,number];
export type Joint={kind:'hinge'|'slider';limits:Range};
type Sweep={status:'clear'|'blocked'|'unresolved';checks:number;added:number;covered:number;blocked:number;
  unresolved:{start:number;end:number;reason:'budget'|'depth'}[];marginBound:number|null};
export type Drive={kind:'gear';part:string;pivot:Vec;teeth:Range;limits:Range}|
  {kind:'crank';rod:string;slider:string;direction:Vec;radius:number;length:number;limits:Range};
export type Motion={drives?:Drive[];adaptive?:boolean;joint?:Joint;part:string;pivot:Vec;axis:Vec;travel:Vec;angle:number;steps:number};
export type RemovalReport={steps:(MotionReport&{direction:string;distance:number;removed:string[]})[];checks:number;skipped:number;insertion:string[]};
export type MotionReport={removed?:string[];groups?:{part:string;pivot:Vec;members:string[]}[];sweep?:Sweep;spec:Motion;moving:string[];failed:number;frames:{
  outputs?:{part:string;angle:number;travel:Vec}[];
  step:number;t?:number;angle:number;status:'clear'|'gap'|'overlap';pair:string[];gap:number;minimum:number;overlap:number;violations:number;
}[]};
export function progress(m:MotionReport,index:number) {
  const f=m.frames[index]??m.frames[0];
  return f.t??f.step/m.spec.steps;
}

export function worstFrame(m:MotionReport) {
  return m.frames.reduce((a,b)=>b.overlap>a.overlap ||
    (b.overlap===a.overlap && b.gap-b.minimum<a.gap-a.minimum)?b:a).step;
}

export function motionPose(m:MotionReport,index:number,name:string) {
  const frame=m.frames[index];
  if(!frame||!m.moving.includes(name))return;
  const group=m.groups?.find(g=>g.members.includes(name));
  if(m.groups&&!group)return;
  if(group&&group.part!==m.spec.part){
    const out=frame.outputs?.find(o=>o.part===group.part);
    return out && {pivot:group.pivot,angle:out.angle,travel:out.travel};
  }
  return {pivot:m.spec.pivot,angle:frame.angle,travel:m.spec.travel.map(v=>v*progress(m,index)) as Vec};
}

function validDrive(d:Drive) {
  const vector=(v:number[],n:number)=>Array.isArray(v)&&v.length===n&&v.every(Number.isFinite);
  return d&&vector(d.limits,2)&&(d.kind==='gear'?
    typeof d.part==='string'&&vector(d.pivot,3)&&vector(d.teeth,2)&&d.teeth.every(Number.isInteger):
    d.kind==='crank'&&typeof d.rod==='string'&&typeof d.slider==='string'&&vector(d.direction,3)
      &&Number.isFinite(d.radius)&&Number.isFinite(d.length));
}
function validMotion(m:Motion) {
  if(m?.drives!==undefined&&(!Array.isArray(m.drives)||m.drives.length>7||!m.drives.every(validDrive)))return false;
  const j=m?.joint;
  if(j!==undefined && (!j || !['hinge','slider'].includes(j.kind) || !Array.isArray(j.limits)
    || j.limits.length!==2 || !j.limits.every(Number.isFinite)))return false;
  if(m?.adaptive!==undefined && typeof m.adaptive!=='boolean')return false;
  return typeof m?.part==='string' && Number.isFinite(m.angle) && Number.isInteger(m.steps)
    && [m.pivot,m.axis,m.travel].every(v=>Array.isArray(v)&&v.length===3&&v.every(Number.isFinite));
}
export type Formulas = {formulas?:Record<string,string>};
export type Feature = Formulas & {kind:string;suppressed?:boolean;seed?:number;op?:string};
export type Piece = Formulas & {material?:string;tilt?:[number,number];process?:Process;name:string; parent?:string; features:Feature[]} &
  ({at:number[];turn?:number;mate?:never}|{at?:never;turn?:never;mate:Mate});
export type Plan = {systemMass?:MassInputs;cables?:Cable[];parameters?:Record<string,string>;removal?:{part:string;direction:string}[];enclosure?:Record<string,unknown>&Formulas;motion?:Motion;drawings?:boolean;parts:Piece[]; clearance?:number};

function validMate(m:Mate) {
  if(m?.fit!==undefined){
    const f=m.fit;
    if(!m.axes || typeof f?.source!=='string' || ![f.bore,f.shaft,f.required].every(pair=>
      Array.isArray(pair)&&pair.length===2&&pair.every(Number.isFinite)))return false;
  }
  return m && (m.contact===undefined||typeof m.contact==='boolean') && ['bottom','top','above','below'].includes(m.plane) && Number.isFinite(m.distance)
    && Number.isFinite(m.angle) && (m.axes===undefined || (Array.isArray(m.axes) && m.axes.length===2 && m.axes.every(Number.isInteger)));
}

export function profile(f:{kind:string}): f is Profile {
  const {points,dimensions=[]}=f as Profile;
  return (f.kind==='extrude'||f.kind==='revolve') && Array.isArray(points) && points.length>=3 && points.length<=64
    && points.every(p=>Array.isArray(p)&&p.length===2&&p.every(v=>Number.isFinite(v)&&Math.abs(v)<=1000))
    && Array.isArray(dimensions) && dimensions.length<=points.length && dimensions.every(d=>
      Number.isInteger(d?.edge) && d.edge>0 && d.edge<=points.length &&
      (d.dx===undefined||Number.isFinite(d.dx)) && (d.dy===undefined||Number.isFinite(d.dy)) && (d.angle===undefined||Number.isFinite(d.angle)) && (d.radius===undefined||Number.isFinite(d.radius)));
}

export function solidPlan(text:string):Plan|undefined {
  try {
    const p=JSON.parse(text);
    const expressions=(v:unknown)=>v===undefined||!!v&&typeof v==='object'&&!Array.isArray(v)&&Object.values(v).every(e=>typeof e==='string');
    if(p?.systemMass!==undefined&&!validMassInputs(p.systemMass))return;
    if(!expressions(p?.parameters)||!expressions(p?.enclosure?.formulas))return;
    if (p?.cables!==undefined&&(!Array.isArray(p.cables)||p.cables.length>4||
      !p.cables.every((c:Cable)=>validCable(c)&&expressions(c.formulas))))return;
    if (p?.removal!==undefined&&(!Array.isArray(p.removal)||p.removal.length>8||
      !p.removal.every((s:unknown)=>typeof (s as {part?:unknown})?.part==='string'&&
        ['+X','-X','+Y','-Y','+Z','-Z'].includes((s as {direction:string}).direction))))return;
    if (p?.enclosure!==undefined && (!p.enclosure || typeof p.enclosure!=='object' || Array.isArray(p.enclosure)))return;
    if ((p?.motion!==undefined&&!validMotion(p.motion)) || (p?.drawings!==undefined&&typeof p.drawings!=='boolean') || !Array.isArray(p?.parts) || p.parts.length<1 || p.parts.length>8 ||
        (p.clearance!==undefined && !Number.isFinite(p.clearance))) return;
    for(const part of p.parts) {
      if(!expressions(part?.formulas))return;
      if(typeof part?.name!=='string' || (part.material!==undefined&&typeof part.material!=='string') || (part.tilt!==undefined && (part.mate || !Array.isArray(part.tilt) || part.tilt.length!==2 || !part.tilt.every(Number.isFinite))) || (part.process!==undefined && !validProcess(part.process)) || (part.mate!==undefined
          ? (!validMate(part.mate) || !part.parent || part.at!==undefined || part.turn!==undefined)
          : (!Array.isArray(part.at) || part.at.length!==3 || !part.at.every(Number.isFinite) ||
            (part.turn!==undefined && !Number.isFinite(part.turn)))) ||
          (part.parent!==undefined && typeof part.parent!=='string') ||
          !Array.isArray(part.features) || part.features.length>24 || !part.features.every((f:Feature)=>typeof f?.kind==='string'&&expressions(f.formulas)&&(f.suppressed===undefined||typeof f.suppressed==='boolean')))return;
    }
    return p;
  }catch{return;}
}

export function solidRequest(text:string, linked:boolean, path:string, revision?:string) {
  const plan=solidPlan(text);
  if(!plan || (plan.enclosure && !linked) || (linked && (!path || !revision))) return;
  return linked ? {action:'solid',plan,path,revision} : {action:'solid',plan};
}

// A locked edge couples its two vertices only on the specified coordinate.
function connected(f:Profile, start:number, key:'dx'|'dy', except?:number) {
  const group=new Set([start]);
  for(const i of group) {
    for(const d of f.dimensions??[]) {
      if(d.edge===except || (d[key]===undefined && d.angle===undefined)) continue;
      const a=d.edge-1,b=d.edge%f.points.length;
      if(a===i) group.add(b);
      if(b===i) group.add(a);
    }
  }
  return group;
}

function allowed(f:Profile) {
  for(const d of f.dimensions??[]){
    if(d.angle===undefined)continue;
    const diff=edgeAngle(f,d.edge-1)-d.angle;
    if(Math.abs(diff-360*Math.round(diff/360))>1e-7)return false;
  }
  return !!corners(f) && f.points.every(([x,y])=>Math.abs(x)<=1000 && Math.abs(y)<=1000 && (f.kind!=='revolve'||x>=0));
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
  if(Object.keys(d).length>1)dimensions.push(d);
  const out={...f,points,dimensions};
  if(allowed(out))return out;
}

export function edgeAngle(f:Profile,i:number){
  const [x,y]=f.points[i], [u,v]=f.points[(i+1)%f.points.length];
  return Math.atan2(v-y,u-x)*180/Math.PI;
}

export function setCorner(f:Profile,i:number,key:'angle'|'radius',value?:number):Profile|undefined {
  const edge=i+1, end=edge%f.points.length;
  const dimensions=(f.dimensions??[]).filter(d=>d.edge!==edge);
  const d={...f.dimensions?.find(d=>d.edge===edge),edge};
  const points=f.points.map(p=>[...p] as XY);
  if(value===undefined) delete d[key];
  else {
    if(!Number.isFinite(value))return;
    if(key==='angle'){
      if(Math.abs(value)>360)return;
      const [x,y]=points[i], [u,v]=points[end];
      const length=Math.hypot(u-x,v-y);
      const a=value*Math.PI/180;
      const change=[x+length*Math.cos(a)-u,y+length*Math.sin(a)-v];
      for(const [k,axis] of (['dx','dy'] as const).entries()){
        if(Math.abs(change[k])<1e-10)continue;
        const group=connected(f,end,axis,edge);
        if(group.has(i)||d[axis]!==undefined)return;
        for(const j of group)points[j][k]+=change[k];
      }
    }
    d[key]=value;
  }
  if(Object.keys(d).length>1)dimensions.push(d);
  const out={...f,points,dimensions};
  if(allowed(out))return out;
}

type Corner={start:XY;end:XY;radius:number;trim:number;ccw:boolean};
export function corners(f:Profile):Corner[]|undefined {
  const pts=f.points,n=pts.length,out:Corner[]=[];
  for(const [i,b] of pts.entries()){
    const radius=f.dimensions?.find(d=>d.edge===i+1)?.radius;
    if(radius===undefined){out.push({start:b,end:b,radius:0,trim:0,ccw:false});continue}
    const unit=([x,y]:XY):XY=>{
      const len=Math.hypot(x-b[0],y-b[1]);
      return [(x-b[0])/len,(y-b[1])/len];
    };
    const [x,y]=unit(pts[(i+n-1)%n]), [u,v]=unit(pts[(i+1)%n]);
    const a=Math.hypot(x+u,y+v),c=Math.hypot(x-u,y-v);
    if(!(radius>=.01 && radius<=1000 && a>=2e-6 && c>=2e-6))return;
    const trim=radius*a/c;
    out.push({start:[b[0]+trim*x,b[1]+trim*y],end:[b[0]+trim*u,b[1]+trim*v],radius,trim,ccw:x*v-y*u<0});
  }
  for(const [i,[x,y]] of pts.entries()){
    const j=(i+1)%n;
    if(Math.hypot(x-pts[j][0],y-pts[j][1])-out[i].trim-out[j].trim<1e-5)return;
  }
  return out;
}

export function editVertex(f:Profile,i:number,insert:boolean):Profile|undefined {
  const n=f.points.length, a=f.points[i], b=f.points[(i+1)%n];
  if(insert?n>=64:n<=3)return;
  if(f.dimensions?.some(d=>d.edge===i+1 || (!insert && d.edge%n===i)))return;
  const points=f.points.slice();
  if(insert)points.splice(i+1,0,[(a[0]+b[0])/2,(a[1]+b[1])/2]);
  else points.splice(i,1);
  const dimensions=f.dimensions?.map(d=>d.edge<=i+1?d:{...d,edge:d.edge+(insert?1:-1)});
  const out={...f,points,dimensions};
  if(allowed(out))return out;
}

export function newSketch(kind:Profile['kind']):Plan {
  const points=kind==='extrude'?[[0,0],[32,0],[32,18],[0,18]]:[[0,0],[6,0],[6,12],[0,12]];
  const feature={kind,op:'new',at:[0,0,0],points,...(kind==='extrude'?{height:4}:{})};
  return {parts:[{name:'Part1',at:[0,0,0],features:[feature]}]};
}

export const families=['socket_head_cap_screw','hex_nut','washer','brass_standoff'] as const;
export type Family=typeof families[number];
export const sizes=['M2','M2.5','M3','M4','M5','M6'];
export const lengths=[6,8,10,12,16,20];
export function addFastener(plan:Plan|undefined,family:Family,size:string,length:number,parent?:string):Plan|undefined {
  const parts=plan?.parts??[];
  if(parts.length>=8 || (parent && !parts.some(p=>p.name===parent)))return;
  const post=family==='brass_standoff';
  if(!post && !sizes.includes(size))return;
  if(family==='socket_head_cap_screw' && !lengths.includes(length))return;
  const feature={kind:'fastener',family,size:post?'M3':size,length:post?10:family==='socket_head_cap_screw'?length:undefined};
  const prefix=['Screw','Nut','Washer','Post'][families.indexOf(family)];
  let i=1;
  while(parts.some(p=>p.name===prefix+i))i++;
  const item:Piece={name:prefix+i,parent:parent||undefined,at:[0,0,0],features:[feature]};
  return {...plan,parts:[...parts,item]};
}
