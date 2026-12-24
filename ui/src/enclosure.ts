import type { Block } from './components/HardwareAssembly';

type Vec = [number, number, number];
export type Rect = [number, number, number, number];
export type Side = { face: 'north' | 'south' | 'west' | 'east'; rect: Rect };
export type Plan = {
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
  interference?:{checks:Record<string,number>};
  board: { outline?:XY[]; origin: [number, number]; size: Vec; holes: Vec[]; parts: {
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
