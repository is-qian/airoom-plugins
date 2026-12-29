import type { ReactNode } from 'react';

export type Mood = 'busy' | 'waiting' | 'idle';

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
    .roomies button{font:inherit;font-weight:600;border:1px solid #393c57;border-radius:9px;cursor:pointer;justify-content:center;background:#252840;color:#edecfc;padding:8px 10px;line-height:1.5}
    .roomies button:hover{background:#373951}
    .roomies button[aria-pressed=true]{border-color:#77d7c0;background:#203b41}
    .roomies button:focus-visible {outline:2px solid #ffe3ad;outline-offset:-2px}
    .roomies button:disabled{opacity:.55;cursor:default}
    .roomies button.primary{background:#89e5ca;border-color:transparent;color:#142d35}
    .roomies button.primary:hover{background:#aef4df}
    .roomies .line {flex-wrap:wrap;margin-top:12px}
    .roomies .line button{flex:1;white-space:nowrap}
    .roomies .detail{padding:13px 0 0;border-top:1px solid #37394e;margin-top:14px}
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
