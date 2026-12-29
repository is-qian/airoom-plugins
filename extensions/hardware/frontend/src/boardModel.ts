import { forms, field, child, point, placement, maxDesignBytes, type Form } from './hardware.ts';
import type { Block } from './components/HardwareAssembly';

type XY = [number, number];
const angle = (at?: Form) => ((Number(at?.values[2]) || 0) % 360) * Math.PI / 180;
const distance = (a: XY, b: XY) => Math.hypot(a[0] - b[0], a[1] - b[1]);

function outline(lines: [XY, XY][]) {
  if (lines.length < 3 || lines.length > 512) return;
  const pending = lines.slice();
  const path = [...pending.pop()!];
  while (pending.length) {
    const last = path[path.length - 1];
    const next = pending.findIndex(edge => edge.some(p => distance(p, last) < 0.001));
    if (next < 0) return;
    const [a, b] = pending.splice(next, 1)[0];
    path.push(distance(a, last) < 0.001 ? b : a);
  }
  if (distance(path[0], path[path.length - 1]) < 0.001) return path.slice(0, -1);
}

export function boardModel(source: string, focus='') {
  if (source.length > maxDesignBytes) throw Error('Oversized PCB');
  const blocks: Block[] = [];
  const edges: [XY, XY][] = [];
  const holes: [number, number, number][] = [];
  const bounds: XY[] = [];
  const centers: XY[] = [];
  let highlighted = false;
  let thickness = 1.6, bodies = 0, skipped = 0;
  let polygon: XY[] | undefined;
  function box(kind: Block['kind'], [x, y]: XY, z: number, w: number, h: number, depth: number, rotation = 0) {
    if (blocks.length >= 6000 || ![x,y,z,w,h,depth,rotation].every(Number.isFinite) || Math.min(w,h,depth) <= 0) {
      skipped++; return;
    }
    blocks.push({ kind, at: [x - w / 2, y - h / 2, z], size: [w,h,depth], rotation });
  }
  for (const item of forms(source)) {
    if (item.tag === 'kicad_sch') throw Error('Expected PCB');
    if (item.tag === 'general') {
      const t = Number(field(item, 'thickness'));
      if (t > 0 && t < 20) thickness = t;
    }
    const layer = field(item, 'layer');
    const a = point(child(item, 'start')), b = point(child(item, 'end'));
    if (layer === 'Edge.Cuts') {
      if (a && b) {
        const start: XY = [a.x,-a.y], end: XY = [b.x,-b.y];
        bounds.push(start, end);
        if (item.tag === 'gr_line') edges.push([start, end]);
        if (item.tag === 'gr_rect') polygon = [start,[b.x,-a.y],end,[a.x,-b.y]];
        const mid = point(child(item, 'mid'));
        if (mid) bounds.push([mid.x,-mid.y]);
      } else if (item.tag === 'gr_poly') {
        const points: XY[] = [];
        for (const v of child(item, 'pts')?.children ?? []) {
          const p = point(v);
          if (p) { points.push([p.x,-p.y]); bounds.push([p.x,-p.y]); }
        }
        if (points.length <= 512) polygon = points;
      } else if (item.tag === 'gr_circle' && b) {
        const c = point(child(item,'center'));
        if (c) {
          const r = Math.hypot(c.x-b.x,c.y-b.y);
          polygon = Array.from({length:64},(_,i) => [c.x+r*Math.cos(i*Math.PI/32),-c.y+r*Math.sin(i*Math.PI/32)]);
          bounds.push(...polygon);
        }
      }
    }
    if (item.tag === 'segment' && a && b && ['F.Cu','B.Cu'].includes(layer)) {
      if (blocks.length > 3500) { skipped++; continue; }
      box('trace', [(a.x+b.x)/2,-(a.y+b.y)/2], layer === 'B.Cu' ? -0.025 : thickness,
        Math.hypot(b.x-a.x,b.y-a.y), Number(field(item,'width')) || 0.2, 0.025, Math.atan2(a.y-b.y,b.x-a.x));
    }
    const at = placement(item), center = point(at);
    if (!center) continue;
    if (item.tag === 'via') {
      const size = Number(field(item,'size'));
      if (size > 0) box('pin',[center.x,-center.y],-0.03,size,size,thickness+0.06);
    }
    if (item.tag !== 'footprint') continue;
    const turn = angle(at), back = layer === 'B.Cu';
    const toBoard = (x: number,y: number): XY => [
      center.x + x*Math.cos(turn) + y*Math.sin(turn),
      -center.y + x*Math.sin(turn) - y*Math.cos(turn),
    ];
    centers.push(toBoard(0,0));
    const fab: XY[] = [], pads: XY[] = [];
    for (const f of item.children) {
      if (f.tag.startsWith('fp_') && field(f,'layer').endsWith('.Fab')) {
        for (const key of ['start','end','mid']) {
          const p = point(child(f,key));
          if (p) fab.push([p.x,p.y]);
        }
      }
      if (f.tag !== 'pad') continue;
      const p = point(child(f,'at')), size = point(child(f,'size'));
      if (!p || !size) continue;
      const pos = toBoard(p.x,p.y), drill = Number(field(f,'drill'));
      if (drill > 0 && holes.length < 128) holes.push([...pos,drill/2]);
      if (f.values[1] === 'np_thru_hole') continue;
      pads.push([p.x-size.x/2,p.y-size.y/2],[p.x+size.x/2,p.y+size.y/2]);
      const layers = child(f,'layers')?.values ?? [];
      for (const bottom of layers.includes('*.Cu') ? [true,false] : [layers.includes('B.Cu') || back]) {
        box('pad',pos,bottom ? -0.06 : thickness,size.x,size.y,0.06,angle(child(f,'at')));
      }
    }
    if (!pads.length || child(item,'attr')?.values.includes('dnp') || field(item,'dnp') === 'yes') continue;
    const points = fab.length >= 3 ? fab : pads;
    let left = Infinity, right = -Infinity, top = Infinity, bottom = -Infinity;
    for (const [x,y] of points) {
      left = Math.min(left,x); right = Math.max(right,x); top = Math.min(top,y); bottom = Math.max(bottom,y);
    }
    const ref = item.children.find(f => f.tag === 'property' && f.values[0] === 'Reference')?.values[1] ?? '';
    const height = /^J/.test(ref) ? 5 : /^[UDQ]/.test(ref) ? 1.6 : 0.9;
    const scale = points === pads ? 0.68 : 1;
    const before=blocks.length;
    box(focus && ref===focus ? 'selected' : /^D/.test(ref) ? 'led' : /^C/.test(ref) ? 'capacitor' : 'body',toBoard((left+right)/2,(top+bottom)/2),
      back ? -height-0.06 : thickness+0.06, Math.max(0.3,(right-left)*scale), Math.max(0.3,(bottom-top)*scale),height,turn);
    if (focus && ref===focus && blocks.length>before) highlighted=true;
    bodies++;
  }
  if (!bounds.length && !centers.length) throw Error('No PCB geometry');
  const points = bounds.length ? bounds : centers;
  let x = Infinity, y = Infinity, maxX = -Infinity, maxY = -Infinity;
  for (const [px,py] of points) { x=Math.min(x,px); y=Math.min(y,py); maxX=Math.max(maxX,px); maxY=Math.max(maxY,py); }
  const margin = bounds.length ? 0 : 4;
  const width = maxX-x+2*margin, height = maxY-y+2*margin;
  if (!(width > 0 && height > 0)) throw Error('Invalid board dimensions');
  const shape = outline(edges) ?? polygon;
  blocks.unshift({ kind: 'pcb', at:[x-margin,y-margin,0], size:[width,height,thickness],
    polygon: shape && shape.length >= 3 ? shape : undefined, holes });
  return { blocks, width, height, bodies, skipped, highlighted, approximate: !shape };
}
