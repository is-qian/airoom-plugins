import { BoardPreview } from './BoardPreview';
import { boardModel } from '../boardModel';
import { HardwareProject } from './HardwareProject';
import { useMemo, useRef, useState } from 'react';
import { CircuitBoard, CornerDownLeft, FileUp, X } from 'lucide-react';
import { inspectDesign, maxDesignBytes, type Design, type Part } from '../hardware';
import { exampleBoard } from '../hardwareExample';
import type { PluginSession } from '@airoom/sdk/workspace';
import { getT, type Lang } from '@airoom/sdk/i18n';

interface Props {
  lang: Lang;
  onInsert: (text: string) => void;
  canInsert: boolean;
}

function MapView({ design, selected, layer, onSelect }: {
  design: Design; selected?: Part; layer: string; onSelect: (part: Part) => void;
}) {
  const { viewBox, unit } = useMemo(() => {
    let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
    function include({ x, y }: { x: number; y: number }) {
      left = Math.min(left, x);
      right = Math.max(right, x);
      top = Math.min(top, y);
      bottom = Math.max(bottom, y);
    }
    for (const part of design.parts) if (part.at) include(part.at);
    for (const line of design.lines) { include(line.from); include(line.to); }
    const unit = Math.max(right - left, bottom - top, 1) / 100;
    const viewBox = left === Infinity ? '' : [left - 8 * unit, top - 8 * unit,
      right - left + 16 * unit, bottom - top + 16 * unit].join(' ');
    return { viewBox, unit };
  }, [design]);
  const paths = useMemo(() => {
    const groups = new Map<string, string[]>();
    for (const { from, to, layer } of design.lines) {
      if (!groups.has(layer)) groups.set(layer, []);
      groups.get(layer)!.push(`M${from.x} ${from.y}L${to.x} ${to.y}`);
    }
    return Array.from(groups, ([name, lines]) => ({ name, d: lines.join('') }));
  }, [design]);

  if (!viewBox) return null;
  return (
    <svg viewBox={viewBox} className="w-full h-44 rounded-lg bg-slate-950 border border-slate-800"
      style={{ backgroundImage: 'radial-gradient(#263442 0.8px, transparent 1px)', backgroundSize: '12px 12px' }}>
      {paths.filter(p => !layer || layer === p.name || p.name === 'Edge.Cuts').map(({ name, d }) => (
        <path key={name} d={d} fill="none" strokeWidth={unit * 0.58}
          stroke={name === 'Edge.Cuts' ? '#fbbf24' : name === 'B.Cu' ? '#60a5fa' : name === 'F.Cu' ? '#fb7185' : '#34d399'} />
      ))}
      {design.parts.length <= 1000 && design.parts.map((part, index) => part.at && (
        <g key={index} onClick={() => onSelect(part)} className="cursor-pointer" transform={`translate(${part.at.x} ${part.at.y})`}>
          <title>{part.ref} · {part.value}</title>
          <circle r={unit * 1.6} fill="#0f172a" stroke="#5eead4" strokeWidth={unit * 0.7} />
          {design.parts.length <= 40 && <text y={-unit * 3} fill="#e2e8f0" textAnchor="middle" fontSize={unit * 4}>{part.ref}</text>}
        </g>
      ))}
      {selected?.at && <circle cx={selected.at.x} cy={selected.at.y} r={unit * 3}
        strokeWidth={unit} stroke="#fbbf24" fill="none" pointerEvents="none" />}
    </svg>
  );
}

function Inspector({ lang, design, name, onInsert, canInsert, focus, jump }: Props & { design: Design; name: string; focus?:string; jump?:(ref:string)=>void }) {
  const t = getT(lang);
  const [search, setSearch] = useState(focus ?? '');
  const [active, setActive] = useState<Part>();
  const [layer, setLayer] = useState('');
  const layers = useMemo(() => [...new Set(design.lines.map(line => line.layer).filter(l => l && l !== 'Edge.Cuts'))], [design]);
  const query = search.trim().toLowerCase();
  const matches = useMemo(() => design.parts.filter(part =>
    !query || [part.ref, part.value, part.footprint, ...part.pads].some(v => v.toLowerCase().includes(query))),
  [design, query]);
  const selected = active ?? matches.find(p=>p.ref.toLowerCase()===query) ?? matches[0];
  return (
    <div className="space-y-2">
      <div className="flex gap-2 items-center justify-between text-slate-300">
        <span>{design.board ? 'PCB' : t.hwSchematic} · {design.board ? t.hwParts : t.hwSymbols} {design.parts.length}</span>
        {layers.length > 0 && (
          <select aria-label={t.hwLayers} value={layer} onChange={e => setLayer(e.target.value)}
            className="max-w-1/2 rounded border border-slate-700 px-1 py-1 bg-slate-900">
            <option value="">{t.hwLayers}</option>
            {layers.map(l => <option key={l}>{l}</option>)}
          </select>
        )}
      </div>
      <MapView design={design} selected={selected} layer={layer} onSelect={part => { setSearch(''); setActive(part); }} />
      <p className="text-[11px] text-slate-400">{t.hwLimit}</p>
      {design.sheets > 0 && <p className="text-amber-300">{t.hwSheets} · {design.sheets}</p>}
      <input type="search" value={search} onChange={e => { setSearch(e.target.value); setActive(undefined); }}
        aria-label={t.hwSelect} placeholder={t.hwSelect}
        className="w-full rounded-md border border-slate-700 bg-slate-950 px-2 py-1.5 text-slate-200" />
      {selected && (
        <div className="p-2.5 bg-teal-950/25 border border-teal-800/60 rounded-lg space-y-1.5 break-words">
          <div className="text-teal-200 font-semibold">{selected.ref} <span className="font-normal">{selected.value}</span></div>
          {selected.footprint && <div className="text-slate-300">{selected.footprint}</div>}
          <div className="max-h-24 overflow-y-auto text-slate-400 font-mono text-[11px]">
            {selected.pads.map((pad, i) => <div key={i}>{pad}</div>)}
          </div>
          {jump && <button className="cursor-pointer text-teal-200 my-1" onClick={()=>jump(selected.ref)}>
            {selected.ref} → {design.board?t.hwSchematic:'PCB'}</button>}
          {canInsert && <button type="button" onClick={() => onInsert(
            [name, selected.ref, selected.value, selected.footprint, ...selected.pads].filter(Boolean).join(' · '),
          )} className="flex items-center gap-1 text-teal-300 hover:text-teal-100 cursor-pointer">
            <CornerDownLeft size={13} />{t.hwInsert}
          </button>}
        </div>
      )}
      <div className="max-h-40 overflow-auto">
        {!matches.length && <p className="text-slate-400">{t.hwEmpty}</p>}
        {matches.slice(0, 100).map((part, i) => (
          <button type="button" key={i} onClick={() => setActive(part)}
            className={`flex items-center w-full px-2 py-1.5 rounded cursor-pointer hover:bg-slate-800 ${selected === part ? 'text-teal-300 bg-slate-800' : 'text-slate-300'}`}>
            <span className="w-1/3 text-left truncate font-mono">{part.ref}</span>
            <span className="truncate">{part.value || '—'}</span>
          </button>
        ))}
        {matches.length > 100 && <p className="text-slate-400">{t.hwMore}</p>}
      </div>
    </div>
  );
}

export function HardwarePanel({ session, localDesktop, target, completed, messages, lang, onInsert, canInsert, workspaceId, roomId }: Props & { session: PluginSession; localDesktop: boolean; target?: import('../hardware').HardwareTarget; completed?: string; messages: import('@airoom/sdk/types').Message[]; workspaceId: string; roomId: string | null }) {
  const t = getT(lang);
  const file = useRef<HTMLInputElement>(null);
  const request = useRef(0);
  const [preview, setPreview] = useState<{ name: string; design: Design; source: string }>();
  const [model, showModel] = useState<ReturnType<typeof boardModel>>();
  const [error, setError] = useState('');

  async function pickLocal() {
    if (!localDesktop) return file.current?.click();
    const id = ++request.current;
    try {
      const selected = await session.request<{ name: string; source: string } | null>('pick');
      if (selected && request.current === id) await open(selected);
    } catch (err) {
      if (request.current === id) setError(err === 'too_large' ? t.hwTooBig : t.hwError);
    }
  }

  async function open(input?: File | { name: string; source: string }) {
    const id = ++request.current;
    setError('');
    setPreview(undefined);
    showModel(undefined);
    if (input && 'size' in input && input.size > maxDesignBytes) return setError(t.hwTooBig);
    try {
      const source = !input ? exampleBoard : 'source' in input ? input.source : await input.text();
      if (request.current === id) setPreview({ name: input?.name ?? t.hwSample, design: inspectDesign(source), source });
    } catch {
      if (request.current === id) setError(t.hwError);
    }
  }

  return (
    <section className="flex-1 min-h-0 overflow-y-auto p-3 space-y-2.5 text-xs">
      <div className="flex items-center gap-2">
        <CircuitBoard size={16} className="text-teal-400" />
        <h3 className="font-semibold text-slate-100">KiCad</h3>
        <span className="text-[10px] text-slate-400 ml-auto">{preview ? t.hwLocal : t.hwWorkspace}</span>
      </div>
      <input type="file" ref={file} accept=".kicad_sch,.kicad_pcb" className="hidden" onChange={e => {
        const selected = e.target.files?.[0];
        e.target.value = '';
        if (selected) void open(selected);
      }} />
      {!preview && <HardwareProject {...{ session, target, completed, messages, lang, workspaceId, roomId, onInsert, canInsert }}
        renderMap={(design, name,focus,jump) => <Inspector key={name+focus} {...{ lang, design, name, onInsert, canInsert, focus, jump }} />} />}
      {!preview && <div className="border-t border-slate-800 pt-2 text-slate-400">{t.hwLocal}</div>}
      <div className="flex gap-2 flex-wrap">
        <button type="button" onClick={() => void pickLocal()}
          className="flex gap-1.5 items-center justify-center flex-1 bg-teal-700 rounded-md py-2 px-2 cursor-pointer hover:bg-teal-600 text-white">
          <FileUp size={14} />{t.hwOpen}
        </button>
        <button type="button" onClick={() => void open()}
          className="border border-slate-700 text-slate-200 rounded-md py-1 px-2 cursor-pointer hover:bg-slate-800">{t.hwExample}</button>
      </div>
      {error && <div role="alert" className="text-amber-300">{error}</div>}
      {preview && <>
        <div className="flex items-center gap-1 text-slate-200">
          <strong className="flex-1 truncate" title={preview.name}>{preview.name}</strong>
          <button type="button" className="cursor-pointer p-1" title={t.hwClose} onClick={() => setPreview(undefined)}><X size={14} /></button>
        </div>
        {preview.design.board && <button type="button" className="p-1.5 cursor-pointer rounded border border-slate-700 text-teal-200"
          onClick={() => {
            try { showModel(model ? undefined : boardModel(preview.source)); }
            catch { setError(t.hwError); }
          }}>{model ? t.hwMap : 'PCBA 3D'}</button>}
        {model ? <BoardPreview lang={lang} model={model} /> :
          <Inspector key={request.current} lang={lang} {...preview} onInsert={onInsert} canInsert={canInsert} />}
      </>}
    </section>
  );
}
