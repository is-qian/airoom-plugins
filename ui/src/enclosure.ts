import type { Block } from './components/HardwareAssembly';

type Vec = [number, number, number];
export type Rect = [number, number, number, number];
export type Side = { face: 'north' | 'south' | 'west' | 'east'; rect: Rect };
export type Port = {
  reference: string; face: Side['face'] | 'top'; clearance: number;
  plug?: {width: number; height: number; projection?: number};
};
export type Screw = {
  diameter:number; length:number; lengthTolerance:number; gripTolerance:number;
  minEngagement:number; tipClearance:number; headDiameter:number; headHeight:number;
  driverDiameter:number; reach:number; handleDiameter:number;
};
export type ScrewResult = {
  index:number; reference:string|null; hole:Vec; grip:number; penetration:[number,number];
  radialGap:number; tipGap:number; problems:string[]; lengthRange:[number,number]|null; minReach:number;
};
export type Plan = {
  screw?:Screw;
  ports?: Port[]; mountRefs?: string[];
  motion?:{from:Vec;to:Vec;size:Vec}; solidCheck?:boolean; timeline?:boolean; snaps?:boolean;
  plug?: {reference:string; width:number; depth:number; stop:number};
  radius?: number; ribs?: boolean; lidScrews?:boolean;
  wall: number; gap: number; bottom: number; headroom: number; postDiameter: number; bore: number;
  mounts: number[]; openings: Rect[]; sides: Side[]; heights: Record<string, number>;
};
export type EnclosureVersion = {
  revision: string; folder: string; created: string; plan: Plan; artifacts: { path: string }[];
};
type Shape = { polygon?:XY[];radius?:number; at: Vec; size: Vec; kind: 'tray' | 'lid' | 'sweep'; bore: number; cut: boolean };
export type Review = {
  coverage?:{included:number;total:number;missing:string[]};
  interference?:{conflicts?:string[];checks:Record<string,number>};
  links?: {
    screws?:ScrewResult[];
    mounts: {reference: string; hole: Vec; index: number}[];
    ports: {reference: string; face: Port['face']; rect: Rect; reach?: number; spare?: number; clearancePerSide?: [number,number]}[];
  };
  board: { holeRefs?: (string|null)[]; outline?:XY[]; origin: [number, number]; size: Vec; holes: Vec[]; parts: {
    reference: string; rect: Rect; height: number; back: boolean; footprint: string; through: boolean;
  }[] };
  plan: Plan; cad: boolean; issues: string[]; shapes: Shape[]; history?: EnclosureVersion[];
};

// Partition the remaining box into up to six non-overlapping slabs.
function subtract(block: Block, cut: Shape): Block[] {
  const lo: Vec = [...block.at], hi = lo.map((n, i) => n + block.size[i]);
  const start = lo.map((n, i) => Math.max(n, cut.at[i]));
  const end = hi.map((n, i) => Math.min(n, cut.at[i] + cut.size[i]));
  if (start.some((n, i) => n >= end[i] - 1e-7)) return [block];
  const result: Block[] = [];
  function slab() {
    const size = hi.map((n,i) => n - lo[i]) as Vec;
    if (Math.min(...size) > 1e-7) result.push({ kind: block.kind, at: [...lo], size });
  }
  for (let i = 0; i < 3; i++) {
    const high = hi[i];
    hi[i] = start[i]; slab();
    hi[i] = high; lo[i] = end[i]; slab();
    lo[i] = start[i]; hi[i] = end[i];
  }
  return result;
}

type XY = [number,number];
function contour(s: Shape): XY[] {
  const [x,y]=s.at,[w,h]=s.size,r=s.radius??0;
  if(!r)return [[x,y],[x+w,y],[x+w,y+h],[x,y+h]];
  const centers=[[x+w-r,y+r],[x+w-r,y+h-r],[x+r,y+h-r],[x+r,y+r]];
  return centers.flatMap(([cx,cy],i)=>Array.from({length:13},(_,j):XY=>{
    const theta=(i-1+j/12)*Math.PI/2;
    return [cx+r*Math.cos(theta),cy+r*Math.sin(theta)];
  }));
}

function clip(points:XY[],block:Block):XY[]{
  for(const axis of [0,1]){
    for(const sign of [1,-1]){
      const edge=block.at[axis]+(sign===1?0:block.size[axis]);
      const next:XY[]=[];
      points.forEach((p,i)=>{
        const q=points[(i+1)%points.length];
        const a=(p[axis]-edge)*sign,b=(q[axis]-edge)*sign;
        if(a>=0)next.push(p);
        if(a*b<0)next.push([p[0]+(q[0]-p[0])*a/(a-b),p[1]+(q[1]-p[1])*a/(a-b)]);
      });
      points=next;
    }
  }
  return points;
}

function spacer(s: Shape):Block {
  const [x,y]=s.at;
  const polygon=Array.from({length:64},(_,i):XY=>[x+s.size[0]/2*Math.cos(i*Math.PI/32),y+s.size[0]/2*Math.sin(i*Math.PI/32)]);
  return {kind:s.kind, polygon, holes:[[x,y,s.bore/2]], at:s.at, size:s.size};
}

function strips(shape:Shape):Shape[]{
  const polygon=shape.polygon;
  if(!polygon)return [shape];
  const ys=[...new Set(polygon.map(p=>p[1]))].sort((a,b)=>a-b);
  const out:Shape[]=[];
  for(let i=1;i<ys.length;i++){
    const top=ys[i-1],bottom=ys[i],mid=(top+bottom)/2;
    const xs=polygon.filter((p,j)=>(p[1]>mid)!==(polygon[(j+1)%polygon.length][1]>mid)).map(p=>p[0]).sort((a,b)=>a-b);
    for(let j=1;j<xs.length;j+=2)out.push({...shape,polygon:undefined,at:[xs[j-1],top,shape.at[2]],size:[xs[j]-xs[j-1],bottom-top,shape.size[2]]});
  }
  return out;
}

export function screwBlocked(review:Review, row:ScrewResult) {
  return !!row.problems.length || !!review.interference?.conflicts?.some(k=>k.startsWith('screw#'+row.index+'/'));
}

export function screwSelection(review:Review, index?:number) {
  const rows=review.links?.screws??[];
  return rows.find(row=>row.index===index)??rows.find(row=>screwBlocked(review,row))??rows[0];
}

export function screwBlocks(review:Review, index?:number):Block[] {
  const screw=review.plan?.screw;
  const rows=review.links?.screws;
  const selected=screwSelection(review,index);
  if(!screw || !selected || !rows) return [];
  const installation=review.plan.lidScrews?'closed':'open';
  const blocks:Block[]=[];
  for(const row of rows) {
    const [x,y]=row.hole;
    const cylinder=(kind:Block['kind'],z:number,d:number,h:number)=>{
      const polygon=Array.from({length:48},(_,i):XY=>[x+d/2*Math.cos(i*Math.PI/24),-y+d/2*Math.sin(i*Math.PI/24)]);
      blocks.push({kind,installation,at:[x,-y,z],size:[d,d,h],polygon});
    };
    const blocked=screwBlocked(review,row);
    const color=blocked?'obstruction':'screw';
    cylinder(color,row.grip-screw.length,screw.diameter,screw.length);
    cylinder(color,row.grip,screw.headDiameter,screw.headHeight);
    if(row===selected) {
      const tip=row.grip+screw.headHeight;
      const kind=blocked?'blockedTool':'driver';
      cylinder(kind,tip,screw.driverDiameter,screw.reach);
      const highest=review.board.size[2]+Math.max(review.plan.headroom,...review.board.parts.filter(p=>!p.back).map(p=>p.height));
      cylinder(kind,tip+screw.reach,screw.handleDiameter,Math.max(10,highest-tip-screw.reach+1));
    }
  }
  return blocks;
}

export function enclosureBlocks(review: Review, pcb: Block[]): Block[] {
  const { board, shapes } = review;
  const [ox, oy] = board.origin;
  const blocks: Block[] = pcb.filter(b => ['pcb','pad','pin','trace'].includes(b.kind)).map(b => ({
    ...b, at: [b.at[0]-ox,b.at[1]+oy,b.at[2]],
    polygon: b.polygon?.map(([x,y]) => [x-ox,y+oy]),
    holes: b.holes?.map(([x,y,r]) => [x-ox,y+oy,r]),
  }));
  for (const { reference, rect: [x,y,w,h], height, back } of board.parts) {
    blocks.push({ kind: reference.startsWith('D') ? 'led' : reference.startsWith('C') ? 'capacitor' : 'body',
      at: [x-w/2,-y-h/2,back ? -height : board.size[2]], size: [w,h,height] });
  }
  const lid = shapes.find(s => s.kind === 'lid' && !s.cut);
  if (lid) {
    const posts=shapes.filter(s=>s.kind==='lid' && s.bore>0);
    const holes=posts.map(s=>[s.at[0],s.at[1],s.bore/2] as Vec);
    for(const post of posts)blocks.push(spacer({...post,size:[post.size[0],post.size[1],post.size[2]-lid.size[2]]}));
    const windows = shapes.filter(s => s.kind === 'lid' && s.cut)
      .map(({ at, size }): Rect => [at[0],at[1],size[0],size[1]]);
    blocks.push({ kind:'lid', at:lid.at, size:lid.size, windows, holes, polygon:lid.polygon??contour(lid) });
    for(const tab of shapes.filter(s=>s!==lid && s.kind==='lid' && !s.cut && !s.bore))
      blocks.push({kind:'lid',at:tab.at,size:tab.size});
  }
  {
    const kind = 'tray';
    let pieces: Block[] = [];
    for (const shape of shapes.filter(s => s.kind === kind).flatMap(strips)) {
      const { at, size, bore, cut } = shape;
      if (cut) pieces = pieces.flatMap(b => subtract(b, shape));
      else if (bore) pieces.push(spacer(shape));
      else pieces.push({kind, at, size});
    }
    const tray=shapes.find(s=>s.kind==='tray'&&!s.cut);
    if(tray?.radius){
      const outline=contour(tray);
      for(const block of pieces) if(!block.polygon)block.polygon=clip(outline,block);
    }
    blocks.push(...pieces);
  }
  for (const {kind,at,size} of shapes) if (kind==='sweep') blocks.push({kind,at,size});
  if(review.plan?.motion){
    const {from,to,size}=review.plan.motion;
    for(let i=0;i<=8;i++)blocks.push({kind:'sweep',size,at:from.map((v,j)=>v+(to[j]-v)*i/8-size[j]/2) as Vec});
  }
  return blocks;
}

type Component = Review['board']['parts'][number];

export function portCandidates(board: Review['board'], plan: Plan) {
  const used = new Set(plan.ports?.map(p => p.reference));
  const seen = new Set<string>();
  const connectors = /^(?:J|USB|CN|P)\d|connector|usb/i;
  for (const {reference} of board.parts) {
    if (seen.has(reference)) used.add(reference);
    seen.add(reference);
  }
  const priority = (p: Component) => /usb/i.test(p.footprint) ? 0
    : connectors.test(p.reference) || connectors.test(p.footprint) ? 1 : 2;
  return board.parts.filter(p => p.reference && !p.reference.includes('?') && !used.has(p.reference)
    && !(p.back && board.outline?.length)).sort((a,b) => priority(a)-priority(b) || a.reference.localeCompare(b.reference));
}

export function suggestPort(board: Review['board'], part: Component): Port {
  const [w,h] = board.size, [x,y,u,v] = part.rect;
  const gaps = [y-v/2,h-y-v/2,x-u/2,w-x-u/2];
  const min = Math.min(...gaps);
  const horizontal = /horizontal|right.angle/i.test(part.footprint);
  const side = !board.outline?.length && (part.back || horizontal || (min <= 1 && !/vertical/i.test(part.footprint)));
  const face = side ? (['north','south','west','east'] as const)[gaps.indexOf(min)] : 'top';
  return {reference:part.reference,face,clearance:0.6};
}

export function linkPort(plan: Plan, part: Component, port: Port) {
  const [x,y,w,h] = part.rect;
  const suggested = [x,y,w+1.2,h+1.2];
  const openings = plan.openings.filter(r => !r.every((n,i) => Math.abs(n-suggested[i]) < 0.00005));
  return {openings,ports:[...(plan.ports??[]),port]};
}

export function toggleMount(plan: Plan, board: Review['board'], i: number, checked: boolean) {
  const ref = board.holeRefs?.[i];
  const mounts = plan.mounts.filter(n => n !== i+1);
  const mountRefs = (plan.mountRefs??[]).filter(r => r !== ref);
  if (checked) {
    if (ref) mountRefs.push(ref);
    else mounts.push(i+1);
  }
  return {mounts,mountRefs};
}

export function enclosureIssue(issue: string, board: Review['board'], zh: boolean) {
  const named=issue.replace(/screw#(\d+)\//g,'screw #$1/').replace(/#(\d+)\b/g,(value,index)=>{
    const ref=board.holeRefs?.[Number(index)-1];
    return ref ? ref+' ('+value+')' : value;
  });
  if (!zh) return named;
  return named
    .replace('screw does not clear through hole','螺杆与通孔无间隙')
    .replace('screw diameter does not exceed pilot','螺杆直径未超过导孔直径')
    .replace('insufficient minimum penetration','最小伸入深度不足')
    .replace('insufficient pilot bottom clearance','孔底余量不足')
    .replace('screw head lacks a full seat','螺钉头支承面不足')
    .replace('screw head too high for lid','螺钉头与上盖净空不足')
    .replace('screw head obstructs plug path','螺钉头阻挡插拔路径')
    .replace('screw head near ','螺钉头靠近 ')
    .replace('head path near ','螺钉头路径靠近 ')
    .replace('driver path near ','刀杆路径靠近 ')
    .replace('handle path near ','手柄路径靠近 ')
    .replace('tray wall','底壳侧壁')
    .replace('STEP collision: screw ','STEP 干涉 · 螺钉 ')
    .replace('/driver/',' / 刀杆 / ').replace('/handle/',' / 手柄 / ').replace('/shank/',' / 螺杆 / ')
    .replace('/tip/',' / 杆端 / ').replace('/head/',' / 螺钉头 / ').replace('/seated/',' / 已安装螺钉 / ')
    .replace('plug requires 0.2 mm per side in the wall opening','侧孔单边间隙不足 0.2 mm')
    .replace(/plug too short by ([\d.]+) mm to reach footprint/,'插头距器件包络还差 $1 mm')
    .replace('plug path crosses PCB','插头路径穿过 PCB')
    .replace('plug path near lid post ','插头路径靠近压柱 ')
    .replace('plug path near post ','插头路径靠近支柱 ')
    .replace('plug path near ','插头路径靠近 ')
    .replace('lid post wall or window clearance','压柱壁厚或窗口间隙不足')
    .replace('side wall interference','侧壁干涉');
}
