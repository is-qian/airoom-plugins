import { hardwareRole, suggestedHardwareRole } from './engineeringRoles.ts';
export { hardwareRole, suggestedHardwareRole };
export const maxDesignBytes = 8 * 1024 * 1024;

export type Form = { tag: string; values: string[]; children: Form[] };
type Point = { x: number; y: number };
type Line = { from: Point; to: Point; layer: string };
export interface Part {
  ref: string;
  value: string;
  footprint: string;
  at?: Point;
  pads: string[];
}

export interface Design {
  board: boolean;
  parts: Part[];
  lines: Line[];
  sheets: number;
}

// Discard library definitions and other unused top-level forms as we scan.
export function* forms(text: string) {
  const stack: Form[] = [];
  const keep = new Set(['general', 'gr_arc', 'gr_poly', 'gr_circle', 'via', 'symbol', 'footprint', 'sheet', 'segment', 'wire', 'gr_line', 'gr_rect']);
  const tokens = /\s+|[()]|"(?:[^"\\]|\\[\s\S])*"|[^"()\s]+/gy;
  let root = '';
  let remaining = 1_500_000;
  while (tokens.lastIndex < text.length) {
    const token = tokens.exec(text)?.[0];
    if (!token || --remaining < 0) throw Error('Invalid or oversized design');
    if (token.trim() === '') continue;
    const parent = stack[stack.length - 1];
    if (token === '(') {
      if (stack.length >= 96 || (!parent && root) || (parent && !parent.tag)) throw Error('Invalid nesting');
      stack.push({ tag: '', values: [], children: [] });
    } else if (!parent) {
      throw Error('Unexpected token');
    } else if (token === ')') {
      if (!parent.tag) throw Error('Empty expression');
      stack.pop();
      if (stack.length === 1 && keep.has(parent.tag)) yield parent;
      if (stack.length > 1 && keep.has(stack[1].tag)) stack[stack.length - 1].children.push(parent);
    } else if (!parent.tag) {
      parent.tag = token;
      if (stack.length === 1) {
        if (token !== 'kicad_sch' && token !== 'kicad_pcb') throw Error('Unsupported design');
        root = token;
        yield parent;
      }
    } else if (stack.length > 1 && keep.has(stack[1].tag)) {
      parent.values.push(token.startsWith('"') ? token.slice(1, -1).replace(/\\(["\\])/g, '$1') : token);
    }
  }
  if (!root || stack.length) throw Error('Incomplete design');
}

export const child = (form: Form, tag: string) => form.children.find(item => item.tag === tag);
export const field = (form: Form, tag: string) => child(form, tag)?.values[0] || '';
export function placement(item: Form): Form | undefined {
  const at=child(item,'at');
  const transform=item.tag==='footprint' && child(item,'transform');
  if(!transform)return at;
  const translate=child(transform,'translate');
  const scale=child(transform,'scale');
  const rotation=field(transform,'rotate') || '0';
  if(at || !translate || !point(translate) || !Number.isFinite(Number(rotation)) ||
     transform.children.some(f=>!['translate','rotate','scale'].includes(f.tag)) ||
     (scale && (Number(scale.values[0])!==1 || Number(scale.values[1])!==1))) {
    throw Error('Unsupported footprint transform');
  }
  return {tag:'at',children:[],values:[...translate.values.slice(0,2),rotation]};
}

export function point(form?: Form) {
  if (!form) return;
  const [x, y] = form.values.map(Number);
  if (Number.isFinite(x) && Number.isFinite(y) && Math.abs(x) < 1e6 && Math.abs(y) < 1e6) return { x, y };
}

export function inspectDesign(text: string): Design {
  if (text.length > maxDesignBytes) throw Error('Oversized design');
  const data: Design = { board: false, parts: [], lines: [], sheets: 0 };
  for (const item of forms(text)) {
    if (item.tag === 'kicad_pcb') data.board = true;
    if (item.tag === 'sheet') data.sheets++;
    if (item.tag === (data.board ? 'footprint' : 'symbol')) {
      const property = (name: string) => item.children.find(c =>
        (c.tag === 'property' && c.values[0] === name) ||
        (c.tag === 'fp_text' && c.values[0] === name.toLowerCase()))?.values[1] || '';
      if (data.parts.length >= 10000) throw Error('Too many parts');
      const ref = property('Reference');
      if (ref.startsWith('#')) continue;
      const pads = item.children.filter(c => c.tag === 'pad').map(pad => {
        const net = child(pad, 'net')?.values;
        return net?.length ? [pad.values[0], net[1] || net[0]].join(' → ') : '';
      }).filter(Boolean);
      data.parts.push({
        ref: ref || '?', value: property('Value'), at: point(placement(item)),
        footprint: data.board ? item.values[0] || '' : property('Footprint'), pads,
      });
    }
    const wire = item.tag === 'wire';
    const layer = field(item, 'layer');
    if (!wire && item.tag !== 'segment' && layer !== 'Edge.Cuts') continue;
    const pts = child(item, 'pts')?.children;
    const from = point(wire ? pts?.[0] : child(item, 'start'));
    const to = point(wire ? pts?.[1] : child(item, 'end'));
    if (!from || !to) continue;
    if (data.lines.length >= 50000) throw Error('Too many lines');
    if (item.tag === 'gr_rect') {
      const a = { x: from.x, y: to.y }, b = { x: to.x, y: from.y };
      for (const corner of [a, b]) data.lines.push({ from, to: corner, layer }, { from: corner, to, layer });
    } else data.lines.push({ from, to, layer });
  }
  return data;
}

export function designProposals(messages: { id: string; sender_name: string; sender_kind: string; content: string }[]) {
  return messages.slice(-100).reverse().flatMap(message => {
    if (message.sender_kind !== 'agent') return [];
    const blocks = message.content.matchAll(/^```hardware-design[ \t]*\r?\n([\s\S]*?)^```[ \t]*\r?$/gm);
    return Array.from(blocks, ([, text], index) => ({
      id: message.id + '-' + index, author: message.sender_name, text: text.trim(),
    })).filter(p => p.text.length <= 65536);
  }).slice(0, 12);
}

export type ValueEdit = { reference: string; before: string; after: string };
export type HardwareTarget = {
  file: string;
  proposal?: { text: string; author: string };
  native?: { revision?: string; plan: object };
  enclosure?: { revision: string; plan: object };
  change?: { revision: string; edit?: ValueEdit; edits?: ValueEdit[] };
};

function localFile(value: string) {
  let file: string;
  try { file = decodeURIComponent(value).replace(/\\/g, '/').replace(/^\.\//, ''); } catch { return ''; }
  if (file.length > 1024 || /[:$%\x00-\x1f]/.test(file) || file.split('/').some(p => !p || p === '..' || p === '.')) return '';
  return /\.kicad_(pro|sch|pcb)$/.test(file) ? file : '';
}

export function hardwareTargets(message: Parameters<typeof designProposals>[0][number]): HardwareTarget[] {
  if (message.sender_kind !== 'agent' || !/\.kicad_|\x60{3}hardware-/.test(message.content)) return [];
  const targets: HardwareTarget[] = designProposals([message]).map(proposal => ({ file: '', proposal }));
  const seen = new Set<string>();
  const add = (file: string, change?: HardwareTarget['change'], enclosure?: HardwareTarget['enclosure']) => {
    const clean = localFile(file);
    const stem = clean.replace(/\.kicad_\w+$/, '');
    if (!clean || seen.has(stem) || targets.length >= 12) return;
    seen.add(stem);
    targets.push(enclosure ? { file: clean, enclosure } : { file: clean, change });
  };
  const text = message.content.replace(/^```hardware-edit[ \t]*\r?\n([\s\S]*?)^```[ \t]*\r?$/gm, (_, raw) => {
    try {
      if (raw.length > 98304 || targets.length >= 12) return '';
      const {path,revision,plan}=JSON.parse(raw);
      if (!plan || typeof plan !== 'object' || Array.isArray(plan) || plan.describe !== undefined) return '';
      if (plan.create && !path && !revision) targets.push({file:'',native:{plan}});
      else if (!plan.create && typeof path === 'string' && localFile(path) === path && path &&
        typeof revision === 'string' && /^[0-9a-f]{64}$/.test(revision)) {
        targets.push({file:path,native:{revision,plan}});
        seen.add(path.replace(/\.kicad_\w+$/, ''));
      }
    } catch { /* Incomplete streaming block */ }
    return '';
  }).replace(/^```hardware-enclosure[ \t]*\r?\n([\s\S]*?)^```[ \t]*\r?$/gm, (_, raw) => {
    try {
      if (raw.length > 20000) return '';
      const { path, revision, plan } = JSON.parse(raw);
      if (typeof path === 'string' && typeof revision === 'string' && /^[0-9a-f]{64}$/.test(revision) &&
        plan && typeof plan === 'object' && !Array.isArray(plan)) add(path, undefined, { revision, plan });
    } catch { /* Incomplete streaming block */ }
    return '';
  }).replace(/^```hardware-revision[ \t]*\r?\n([\s\S]*?)^```[ \t]*\r?$/gm, (_, raw) => {
    try {
      if (raw.length > 32768) return '';
      const { path, revision, edit, edits } = JSON.parse(raw);
      const batch = edit ? [edit] : edits;
      if (typeof path === 'string' && typeof revision === 'string' && /^[0-9a-f]{64}$/.test(revision) &&
          !(edit && edits) && Array.isArray(batch) && batch.length && batch.length <= 32 &&
          batch.every(e => [e.reference, e.before, e.after].every(v => typeof v === 'string' && v.length && v.length <= 128)) &&
          new Set(batch.map(e => e.reference)).size === batch.length) {
        add(path, edit ? { revision, edit } : { revision, edits });
      }
    } catch { /* Incomplete streaming block */ }
    return '';
  });
  const plain = text.replace(/\[[^\]\n]*\]\(([^)\n]+)\)|`([^`\n]+)`/g, (_, link, code) => {
    add(link || code);
    return ' ';
  });
  for (const m of plain.matchAll(/(?:^|[\s（(【"'：])([^\s<>"'()`，。；、：【】]+?\.kicad_(?:pro|sch|pcb))(?=$|[\s,;)）】"'，。；、]|\.(?=\s|$))/gm)) add(m[1]);
  return targets;
}

export function matchProject(projects: string[], file: string) {
  const stem = (path: string) => path.replace(/\.kicad_\w+$/, '');
  const key = stem(file);
  const exact = projects.find(p => stem(p) === key);
  if (exact || !key || key.includes('/')) return exact;
  const choices = projects.filter(p => stem(p).endsWith('/' + key));
  return choices.length === 1 ? choices[0] : undefined;
}

export function deliveryPrompt(roleId: string, prompt: string) {
  if (roleId === 'hw-mechanical') return prompt
    .replace('已有板外壳提交 hardware-enclosure，新建整板提交 hardware-design，等待用户审核。','电路先提交 hardware-edit，外壳按已保存的 PCB 版本提交 hardware-enclosure，等待用户审核。')
    .replace('Submit hardware-enclosure for existing PCB enclosures and hardware-design for new boards. Wait for user review.','Submit hardware-edit for circuits and hardware-enclosure against a saved PCB for user review.')
    .replace('提交 hardware-design 方案供用户审核。','电路先提交 hardware-edit，外壳按已保存的 PCB 版本提交 hardware-enclosure，等待用户审核。')
    .replace('Submit hardware-design proposals for user review.', 'Submit hardware-edit for circuits and hardware-enclosure against a saved PCB for user review.');
  if (!['hw-architect', 'hw-schematic', 'hw-pcb'].includes(roleId)) return prompt;
  return prompt.replace('保留原工程，授权后直接在新目录交付 KiCad 源文件，列出相对路径，不打包。遵循工具授权，','保留原工程，使用 Backplane 原生 KiCad，以 hardware-edit 提交电路提案，等待用户批准另存。遵循工具授权，')
    .replace('Preserve existing designs. When authorized, deliver native KiCad sources in a new directory with relative paths. No ZIP. Respect permissions','Preserve originals. Use Backplane native KiCad and submit hardware-edit for user approval. Respect permissions')
    .replace('只读分析设计文件，遵循工具授权，',
    '保留原工程，使用 Backplane 原生 KiCad，以 hardware-edit 提交电路提案，等待用户批准另存。遵循工具授权，')
    .replace('Keep design files read-only. Respect permissions',
      'Preserve originals. Use Backplane native KiCad and submit hardware-edit for user approval. Respect permissions');
}

type CheckRows = { checks?: [string, string, ...unknown[]][]; rows: string[][] };

export function compareFindings(before: CheckRows, after: CheckRows) {
  const eligible = (r: CheckRows) => ['ERC','DRC'].every(name =>
    r.checks?.some(([key, status]) => key === name && ['clear','findings'].includes(status)));
  if (!eligible(before) || !eligible(after)) return;
  const keys = (r: CheckRows) => new Set(r.rows
    .filter(row => ['ERC','DRC'].includes(row[0]) && /^#[0-9a-f]{12}$/.test(row[row.length - 1] ?? ''))
    .map(row => row[0] + ' ' + row[row.length - 1]));
  const prev = keys(before), next = keys(after);
  return { added: [...next].filter(k => !prev.has(k)), absent: [...prev].filter(k => !next.has(k)) };
}

export function simulationTemplate(rows: string[][]) {
  const nets = rows.filter(r=>r[0]==='net');
  const pins = new Map<string,string[]>();
  for (const [, , joined] of nets) {
    for (const pin of joined.split(' · ')) {
      const dot = pin.lastIndexOf('.');
      const ref = pin.slice(0,dot);
      pins.set(ref,[...(pins.get(ref)??[]),pin.slice(dot+1)]);
    }
  }
  const models = Object.fromEntries(rows.filter(r=>r[0]==='component').map(([,ref,value])=>{
    const order = (pins.get(ref)??[]).sort((a,b)=>a.localeCompare(b,'en',{numeric:true}));
    const match = value.trim().match(/^(\d+(?:\.\d+)?)\s*(p|n|u|µ|m|k|K|M|G)?(?:Ω|F|H)?$/);
    const scales:Record<string,number> = {p:1e-12,n:1e-9,u:1e-6,'µ':1e-6,m:1e-3,k:1e3,K:1e3,M:1e6,G:1e9};
    if (/^[RCL]\d+$/.test(ref) && order.length===2 && match) {
      return [ref,[ref[0],order,Number((Number(match[1])*(scales[match[2]]??1)).toPrecision(12))]];
    }
    return [ref,['?',order,value]];
  }));
  const ground = nets.find(([,net])=>/^(?:\/)?(?:GND|0)$/.test(net))?.[1]??'?';
  return {models,ground,sources:[['V','?',ground,0]]};
}

export function placementPlan(anchors: string, from: string, to: string, distance: number, dry: boolean) {
  const fixed = [...new Set(anchors.trim().split(/[,，\s]+/))];
  const pad = /^[^\s.,]+\.[^\s.,]+$/;
  if (fixed.some(r=>!r || r.includes('.')) || !pad.test(from) || !pad.test(to) ||
      from.split('.')[0] === to.split('.')[0] || fixed.includes(from.split('.')[0]) ||
      !fixed.includes(to.split('.')[0]) || !Number.isFinite(distance) || distance<=0) return undefined;
  return {
    board: [{ place_board:{fixed, near:[[from,to,distance,1]]}, dry_run:dry }],
    constraints: { fixed },
  };
}

export function differentialPlan(positive: string, negative: string, layer: string, width: string, gap: string, delta: string, search?: [string,string,string], alternate?: [string,string,string]) {
  const nets = [positive.trim(), negative.trim()];
  const decimal = (v: string) => /^(?:\d+(?:\.\d*)?|\.\d+)$/.test(v) && Number.isFinite(Number(v));
  if (nets.some(n => !n || n.length > 128) || nets[0] === nets[1] || !['F.Cu', 'B.Cu'].includes(layer)
    || ![width, gap].every(v => decimal(v) && Number(v) >= 0.01 && Number(v) <= 10)
    || !decimal(delta) || Number(delta) > 1e9) return;
  const [step,maxOffset,clearance] = (search ?? []).map(Number);
  if (search && (!search.every(decimal) || step < Number(width)+Number(gap) || step > 20 ||
      maxOffset < step || maxOffset > 32*step || clearance < 0.01 || clearance > 10)) return;
  const [to,size,drill] = alternate ?? ['', '', ''];
  if (alternate && (!search || !/^(?:[FB]|In[1-9]\d?)\.Cu$/.test(to) || to === layer ||
      ![size,drill].every(decimal) || Number(drill)<0.05 || Number(drill)>5 ||
      Number(size)<Number(drill)+0.01 || Number(size)>10 || 2*step<Number(size)+clearance)) return;
  const via = alternate ? {via:{to,size:Number(size),drill:Number(drill)}} : {};
  return {
    routePair: { nets, layer, width: Number(width), gap: Number(gap),
      ...(search ? { detour: { step, maxOffset, clearance, ...via } } : {}) },
    constraints: { matchGroups: [{ nets, maxDeltaMm: Number(delta) }] },
  };
}

export function tuningPlan(names: string, target: string, bends: string, reverse: string) {
  const list = (s: string) => s.split(/[,，\n]/).map(v => v.trim()).filter(Boolean);
  const nets = list(names);
  const flip = list(reverse);
  if (nets.length < 2 || nets.length > 8 || new Set(nets).size !== nets.length ||
    nets.some(n => n.length > 128) || flip.some(n => !nets.includes(n)) || !/^[1-8]$/.test(bends) ||
    (target && (!/^(?:\d+(?:\.\d*)?|\.\d+)$/.test(target) || Number(target) <= 0 || Number(target) > 10000))) return;
  return { tuneGroup: { nets, bends: Number(bends), reverse: flip, ...(target ? { targetMm: Number(target) } : {}) } };
}

export function escapePlan(reference: string, names: string, layer: string, line: string, gap: string, size: string, drill: string) {
  const ref = reference.trim();
  const balls = names.split(/[,，\s]+/).filter(Boolean);
  const dims = [line, gap, size, drill];
  const [width, clearance, diameter, hole] = dims.map(Number);
  if (!ref || balls.length < 1 || balls.length > 16 || new Set(balls).size !== balls.length ||
      balls.some(b => b.length > 32) || !/^(?:[FB]|In[1-9]\d?)\.Cu$/.test(layer) ||
      dims.some(n => !/^(?:\d+(?:\.\d*)?|\.\d+)$/.test(n)) ||
      width < 0.01 || width > 5 || clearance < 0.01 || clearance > 5 ||
      hole < 0.05 || hole > 5 || diameter < hole + 0.01 || diameter > 10) return;
  return { escapeBga: { ref, balls, layer, width, clearance, via: { size: diameter, drill: hole } } };
}

export function localPlan(reference: string, names: string, range: string, grid: string, gap: string) {
  const ref = reference.trim();
  const nets = names.split(/[,，\s]+/).filter(Boolean);
  const [radius,step,clearance] = [range,grid,gap].map(Number);
  if (!/^[a-zA-Z0-9_]+$/.test(ref) || nets.length<1 || nets.length>8 || new Set(nets).size!==nets.length ||
      nets.some(n=>n.length>128 || !/^[a-zA-Z0-9_+./-]+$/.test(n) || /^\d+$/.test(n)) ||
      [range,grid,gap].some(v=>!/^(?:\d+(?:\.\d*)?|\.\d+)$/.test(v)) ||
      step<0.05 || radius<step || radius>10 || radius>16*step || clearance<0.01 || clearance>5) return;
  return {optimizeLocal:{ref,nets,radius,step,clearance}};
}

export function localBatch(rows: string[][]) {
  if (!rows.length || rows.length > 16) return;
  const parts = [];
  const nets = new Set<string>();
  const refs = new Set<string>();
  for (const [ref, names, radius, step, gap] of rows) {
    const part = localPlan(ref, names, radius, step, gap)?.optimizeLocal;
    if (!part || refs.has(part.ref) || part.nets.some(net=>nets.has(net))) return;
    refs.add(part.ref);
    part.nets.forEach(net=>nets.add(net));
    if (nets.size > 32) return;
    parts.push(part);
  }
  return {optimizeLocal:parts.length===1 ? parts[0] : parts};
}
