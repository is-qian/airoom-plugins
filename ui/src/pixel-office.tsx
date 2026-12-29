import { useEffect, useRef, useState } from 'react';
import { Building2, Heart, MessageCircle } from 'lucide-react';
import { animal, office, seat, species, type Member } from './roomies/art';
import { Frame, moodText, translate, useAnimation, useReaction } from './roomies/panel';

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
