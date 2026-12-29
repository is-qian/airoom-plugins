import { useEffect, useRef, useState } from 'react';
import { Building2, Heart, MessageCircle } from 'lucide-react';
import { animal, office, seat, species, type Member, type Reaction } from './art';
import { Frame, moodText, translate } from '@airoom/roomies-ui';

function useAnimation(draw: (c: CanvasRenderingContext2D, tick: number) => void) {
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

function useReaction() {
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

function Portrait({ role }: { role: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current?.getContext('2d');
    if (!c) return;
    c.clearRect(0, 0, 22, 28);
    c.save();
    c.translate(0, 6);
    animal(c, species(role));
    c.restore();
  }, [role]);
  return <canvas ref={ref} width={22} height={28} aria-hidden />;
}

export function Panel({
  lang,
  team,
  openChat,
}: {
  lang: string;
  team?: Member[];
  openChat?: (id: string) => void;
}) {
  const t = translate(lang);
  const [id, setId] = useState<string>();
  const [reaction, play] = useReaction();
  const all = team ?? [];
  const selected = all.find((a) => a.id === id) ?? all.find((a) => a.mood === 'waiting') ?? all[0];
  const index = all.indexOf(selected);
  const start = Math.floor(Math.max(index, 0) / 6) * 6;
  const page = all.slice(start, start + 6);
  const canvas = useAnimation((c, tick) =>
    office(c, page, index - start, selected?.id === id ? reaction : null, tick),
  );
  function pick(member: Member, pat = false) {
    setId(member.id);
    play(pat ? 'heart' : null);
  }
  const waiting = all.filter((a) => a.mood === 'waiting').length;
  const busy = all.filter((a) => a.mood === 'busy').length;
  return (
    <Frame
      title={t('像素办公室', 'Pixel Office')}
      icon={<Building2 size={19} />}
      extra={
        <span className="badge">
          {all.length} {t('位成员', 'members')}
        </span>
      }
    >
      <style>{`
    .roomies canvas {image-rendering:pixelated;display:block;width:100%}
    .roomies button.hit{position:absolute;background:transparent;border:none;border-radius:2px;padding:0}
    .roomies button.hit:hover{outline:1px dashed #ffe2a8}
    .roomies .crew {display:grid;grid-template-columns:repeat(auto-fit,minmax(min(145px,100%),1fr));gap:6px;margin-top:10px}
    .roomies .crew button{justify-content:flex-start;padding:8px;min-width:0;text-align:left;background:#1d2036;border:1px solid transparent}
    .roomies .crew button:hover{border-color:#777890}
    .roomies .crew button[aria-pressed=true]{border-color:#77d7c0;background:#203b41}
    .roomies .crew button canvas{width:31px;flex:none}
    .roomies .clip{display:block;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
    .roomies .crew small{display:block;font-weight:400;font-size:11px}
      `}</style>
      <div className="scene">
        <canvas
          width={222}
          height={170}
          ref={canvas}
          aria-label={t('当前房间工位', 'Current room desks')}
        />
        {page.map((a, i) => {
          const { x, y } = seat(i);
          return (
            <button
              key={a.id}
              className="hit"
              title={a.name}
              aria-label={t('摸摸', 'Pet ') + a.name}
              onClick={() => pick(a, true)}
              style={{
                left: ((x - 27) / 222) * 100 + '%',
                top: ((y - 31) / 170) * 100 + '%',
                width: '24%',
                height: '29%',
              }}
            />
          );
        })}
      </div>
      {!selected ? (
        <p className="hint">
          {team
            ? t('选择有成员的房间，大家就会入座。', 'Choose a room with teammates.')
            : t('请更新 airoom 以连接当前房间。', 'Update airoom to connect a room.')}
        </p>
      ) : (
        <>
          <div className="line">
            <span className="busy">
              {busy} {t('工作中', 'working')}
            </span>{' '}
            ·
            <span className="waiting">
              {waiting} {t('待审批', 'waiting')}
            </span>{' '}
            ·
            <small>
              {all.length - busy - waiting} {t('休息中', 'at rest')}
            </small>
          </div>
          <div className="crew">
            {page.map((a) => (
              <button
                key={a.id}
                title={a.name + ' · ' + a.role}
                aria-pressed={a.id === selected.id}
                onClick={() => pick(a)}
              >
                <Portrait role={a.role} />
                <span className="clip">
                  {a.name}
                  <small className={'clip ' + a.mood}>{moodText(a.mood, t)}</small>
                </span>
              </button>
            ))}
          </div>
          {all.length > 6 && (
            <div className="line">
              <button disabled={!start} onClick={() => pick(all[start - 6])}>
                ←
              </button>
              {start / 6 + 1} / {Math.ceil(all.length / 6)}
              <button disabled={start + 6 >= all.length} onClick={() => pick(all[start + 6])}>
                →
              </button>
            </div>
          )}
          <div className="detail">
            <b className="clip" title={selected.role}>
              {selected.name} · {selected.role}
            </b>
            <div className="line">
              <button onClick={() => pick(selected, true)}>
                <Heart size={15} color="#ff9d9e" />
                {t('摸摸头', 'Pat')}
              </button>
              {openChat && (
                <button className="primary" onClick={() => openChat(selected.id)}>
                  <MessageCircle size={15} />
                  {t('去私聊', 'Chat')}
                </button>
              )}
            </div>
          </div>
        </>
      )}
    </Frame>
  );
}
