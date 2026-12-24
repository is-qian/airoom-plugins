import { useEffect, useRef, useState } from 'react';
import { Expand, Minimize, Minus, Plus } from 'lucide-react';
import { getT, type Lang } from '../i18n';

const button = 'inline-flex items-center justify-center gap-1 p-1.5 rounded border border-slate-700 hover:bg-slate-800 cursor-pointer';
export function Plot({ fitHeight, lang, svg, title, board, annotate }: { fitHeight?:boolean; annotate?:(s:string)=>void; lang: Lang; svg: string; title: string; board: boolean }) {
  const t = getT(lang);
  const [scale, zoom] = useState(1);
  const [expanded, expand] = useState(false);
  const [src, setSrc] = useState('');
  const zh=lang==='zh-CN';
  const [mark,marking]=useState(false);
  const [box,draw]=useState<number[]>();
  const start=useRef<number[]|undefined>(undefined);
  const surface=useRef<HTMLDivElement>(null);
  function point(x:number,y:number){
    const r=surface.current!.getBoundingClientRect();
    return [100*(x-r.left)/r.width,100*(y-r.top)/r.height].map(p=>Math.min(100,Math.max(0,p)));
  }
  const drag = useRef<{ x: number; y: number } | null>(null);
  useEffect(() => {
    const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    setSrc(url);
    return () => URL.revokeObjectURL(url);
  }, [svg]);
  useEffect(() => {
    const escape = (e: KeyboardEvent) => { if (e.key === 'Escape') expand(false); };
    if (expanded) window.addEventListener('keydown', escape);
    return () => window.removeEventListener('keydown', escape);
  }, [expanded]);
  return <div className={expanded ? 'fixed inset-4 z-[100] bg-slate-950 rounded-lg p-3 flex flex-col shadow-2xl' : ''}>
    <div className="flex gap-1 items-center pb-2">
      <strong className="flex-1 truncate">{title}</strong>
      <button className={button} aria-label="−" onClick={() => zoom(Math.max(1, scale / 1.5))}><Minus size={12} /></button>
      <span>{Math.round(scale * 100)}%</span>
      <button className={button} aria-label="+" onClick={() => zoom(Math.min(24, scale * 1.5))}><Plus size={12} /></button>
      <button className={button} onClick={() => zoom(1)}>{t.hwFit}</button>
      <button className={button} title={expanded ? t.hwClose : t.hwExpand} onClick={() => expand(!expanded)}>
        {expanded ? <Minimize size={14} /> : <Expand size={14} />}
      </button>
    </div>
    {annotate && <div className="flex flex-wrap gap-2 pb-1">
      <button className={button} aria-pressed={mark} onClick={()=>{marking(!mark);draw(undefined)}}>
        {mark?(zh?'退出圈选':'Stop marking'):(zh?'圈选批注':'Mark region')}</button>
      {box && box[2]>0 && box[3]>0 && <button className={button} onClick={()=>{
        annotate((zh?'圈选区域，图纸左上角为原点，X/Y/宽/高':'Marked area, top left origin, X/Y/W/H')+' · '+box.map(p=>p.toFixed(2)+'%').join(' / '));
        expand(false);
      }}>{t.hwInsert}</button>}
    </div>}
    <div className={`overflow-auto ${board ? 'bg-slate-900' : 'bg-white'} rounded cursor-grab active:cursor-grabbing touch-none ${expanded ? 'flex-1 min-h-0' : 'h-60'}`}
      onPointerDown={e => {
        e.currentTarget.setPointerCapture(e.pointerId);
        if(mark && surface.current?.clientHeight){start.current=point(e.clientX,e.clientY);draw(undefined);return}
        drag.current = { x: e.clientX + e.currentTarget.scrollLeft, y: e.clientY + e.currentTarget.scrollTop };
      }}
      onLostPointerCapture={() => { drag.current = null;start.current=undefined; }}
      onPointerMove={e => {
        if(start.current){
          const [x,y]=start.current,[a,b]=point(e.clientX,e.clientY);
          draw([Math.min(x,a),Math.min(y,b),Math.abs(x-a),Math.abs(y-b)]);
        }
        if (drag.current) e.currentTarget.scrollTo(drag.current.x - e.clientX, drag.current.y - e.clientY); }}>
      <div className="relative" ref={surface} style={{width:scale*100+'%',cursor:mark?'crosshair':undefined}}>
        {src && <img draggable={false} src={src} alt={title} className={fitHeight && scale===1 && !expanded ? "w-full h-60 object-contain" : "w-full h-auto"} />}
        {box && <div className="absolute border-2 border-rose-500 bg-rose-400/20 pointer-events-none"
          style={{left:box[0]+'%',top:box[1]+'%',width:box[2]+'%',height:box[3]+'%'}}/>}
      </div>
    </div>
  </div>;
}
