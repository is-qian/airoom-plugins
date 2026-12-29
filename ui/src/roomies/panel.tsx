import { useState, useEffect, useRef, type ReactNode } from 'react';
import type { Mood, Reaction } from './art';

export type Translator = (zh: string, en: string) => string;
export const translate =
  (lang: string): Translator =>
  (zh, en) =>
    lang.startsWith('zh') ? zh : en;
export const moodText = (m: Mood, t: Translator) =>
  m === 'waiting'
    ? t('待审批', 'Approval')
    : m === 'busy'
      ? t('工作中', 'Working')
      : t('休息中', 'At rest');

export function useAnimation(draw: (c: CanvasRenderingContext2D, tick: number) => void) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const tick = useRef(0);
  const current = useRef(draw);
  useEffect(() => {
    current.current = draw;
    const c = canvas.current?.getContext('2d');
    if (c) draw(c, tick.current);
  });
  useEffect(() => {
    const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
    const timer = setInterval(() => {
      if (document.hidden || motion.matches) return;
      const c = canvas.current?.getContext('2d');
      if (c) current.current(c, tick.current++);
    }, 240);
    return () => clearInterval(timer);
  }, []);
  return canvas;
}

export function useReaction() {
  const [reaction, set] = useState<Reaction | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  return [
    reaction,
    (r: Reaction | null) => {
      clearTimeout(timer.current);
      set(r);
      if (r) timer.current = window.setTimeout(() => set(null), r === 'sleep' ? 7600 : 2000);
    },
  ] as const;
}

export function Frame({
  title,
  icon,
  extra,
  children,
}: {
  title: string;
  icon: ReactNode;
  extra: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="roomies">
      <style>{`
    .roomies {box-sizing:border-box;flex:1;overflow:auto;min-height:0;min-width:0;padding:16px;color:#f4f3ff;background:#131528;font:13px/1.5 system-ui,sans-serif}
    .roomies *{box-sizing:border-box}
    .roomies>header,.roomies .line,.roomies button,.roomies .badge{display:flex;align-items:center;gap:7px}
    .roomies>header {margin:0 0 15px;font-weight:700;font-size:17px;letter-spacing:.03em}
    .roomies>header svg {color:#89e5ca}
    .roomies small,.roomies .hint{font-size:12px;line-height:1.6;color:#adb2ce}
    .roomies .hint {margin:10px 0 0}
    .roomies .badge{margin-left:auto;white-space:nowrap;font-size:12px;color:#aeb4ce;font-weight:500}
    .roomies .busy{color:#85ecd3}
    .roomies .waiting{color:#ffce7e}
    .roomies .dot{background:currentColor;width:6px;height:6px;box-shadow:0 0 9px currentColor}
    .roomies .scene{position:relative;overflow:hidden;border-radius:11px;background:#201c42}
    .roomies canvas {image-rendering:pixelated;display:block;width:100%}
    .roomies button{font:inherit;font-weight:600;border:1px solid #393c57;border-radius:9px;cursor:pointer;justify-content:center;background:#252840;color:#edecfc;padding:8px 10px;line-height:1.5}
    .roomies button:hover{background:#373951}
    .roomies button[aria-pressed=true]{border-color:#77d7c0;background:#203b41}
    .roomies button:focus-visible {outline:2px solid #ffe3ad;outline-offset:-2px}
    .roomies button:disabled{opacity:.55;cursor:default}
    .roomies button.primary{background:#89e5ca;border-color:transparent;color:#142d35}
    .roomies button.primary:hover{background:#aef4df}
    .roomies .line {flex-wrap:wrap;margin-top:12px}
    .roomies .line button{flex:1;white-space:nowrap}
    .roomies button.hit{position:absolute;background:transparent;border:none;border-radius:2px;padding:0}
    .roomies button.hit:hover{outline:1px dashed #ffe2a8}
    .roomies .crew {display:grid;grid-template-columns:repeat(auto-fit,minmax(min(145px,100%),1fr));gap:6px;margin-top:10px}
    .roomies .crew button{justify-content:flex-start;padding:8px;min-width:0;text-align:left;background:#1d2036;border:1px solid transparent}
    .roomies .crew button:hover{border-color:#777890}
    .roomies .crew button[aria-pressed=true]{border-color:#77d7c0;background:#203b41}
    .roomies .crew button canvas{width:31px;flex:none}
    .roomies .clip{display:block;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
    .roomies .crew small{display:block;font-weight:400;font-size:11px}
    .roomies .detail{padding:13px 0 0;border-top:1px solid #37394e;margin-top:14px}
    .roomies .swatches button{padding:4px;flex:0;border-radius:50%}
    .roomies .swatches span{display:block;width:21px;height:21px;border-radius:50%}
    `}</style>
      <header>
        {icon}
        {title}
        {extra}
      </header>
      {children}
    </section>
  );
}

export function Badge({ mood, t }: { mood: Mood; t: Translator }) {
  return (
    <span className={'badge ' + mood}>
      <i className="dot" />
      {moodText(mood, t)}
    </span>
  );
}
