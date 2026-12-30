import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Building2, Heart, MessageCircle } from 'lucide-react';
import { Frame, moodText, translate } from '@airoom/roomies-ui';
import {
  animal, conferenceRoom, deskRow, officeWindow, partition, partitionHeight, sign, species, type Reaction,
} from './art';
import { meetingLayout, officeAreas, officeLayout, windowTime, type Group, type Meeting, type Member } from './office';

const accents = ['#ffca85', '#8ad6ff', '#c8afff', '#ff9ba6', '#a3df92'];

function SceneCanvas({ width, height, draw, clock = false }: {
  width: number;
  height: number;
  draw: (c: CanvasRenderingContext2D, tick: number) => void;
  clock?: boolean;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const current = useRef(draw);
  const tick = useRef(0);
  const visible = useRef(false);
  useLayoutEffect(() => {
    current.current = draw;
    const c = canvas.current?.getContext('2d');
    if (c && visible.current) draw(c, tick.current);
  }, [draw]);
  useEffect(() => {
    const node = canvas.current!;
    const c = node.getContext('2d');
    if (!c) return;
    const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
    let timer: number;
    const paint = () => {
      clearTimeout(timer);
      if (!visible.current || document.hidden) return;
      current.current(c, tick.current);
      if (!motion.matches) {
        tick.current++;
        timer = window.setTimeout(paint, 240);
      } else if (clock) {
        timer = window.setTimeout(paint, 60000 - Date.now() % 60000);
      }
    };
    const observer = new IntersectionObserver(([entry]) => {
      visible.current = entry.isIntersecting;
      paint();
    });
    observer.observe(node);
    motion.addEventListener('change', paint);
    document.addEventListener('visibilitychange', paint);
    return () => {
      observer.disconnect();
      motion.removeEventListener('change', paint);
      document.removeEventListener('visibilitychange', paint);
      clearTimeout(timer);
    };
  }, [clock]);
  return <canvas ref={canvas} width={width} height={height} aria-hidden />;
}

function Partition({ name, staff, accent, width }: { width: number; name: string; staff: string; accent: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const c = ref.current?.getContext('2d');
    if (c) partition(c, accent);
  }, [accent, width]);
  return (
    <div className="partition">
      <canvas ref={ref} width={width} height={partitionHeight} aria-hidden />
      <h3 className="sign" style={{
        left: sign.x / width * 100 + '%',
        top: sign.y / partitionHeight * 100 + '%',
        width: sign.width / width * 100 + '%',
        height: sign.height / partitionHeight * 100 + '%',
      }}>
        <span className="clip" title={name}>{name}</span>
        <small style={{ color: accent }}>{staff}</small>
      </h3>
    </div>
  );
}

function useReaction() {
  const [reaction, set] = useState<Reaction | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  return [
    reaction,
    () => {
      clearTimeout(timer.current);
      set('heart');
      timer.current = window.setTimeout(() => set(null), 2000);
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
  groups: projectGroups,
  meetings,
  openChat,
}: {
  lang: string;
  team?: Member[];
  groups?: Group[];
  meetings?: (Meeting | null)[];
  openChat?: (id: string) => void;
}) {
  const t = translate(lang);
  const [id, setId] = useState<string>();
  const [reaction, play] = useReaction();
  const all = team ?? [];
  const groups = projectGroups ?? [];
  const map = useRef<HTMLDivElement>(null);
  const [layout, setLayout] = useState(() => officeLayout(0));
  useLayoutEffect(() => {
    const node = map.current!;
    const resize = (width: number) => {
      if (!width) return;
      const next = officeLayout(width);
      setLayout(prev => prev.width === next.width && prev.columns === next.columns ? prev : next);
    };
    resize(node.getBoundingClientRect().width);
    const observer = new ResizeObserver(([entry]) => {
      resize(entry.contentRect.width);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  const { columns, width, inset, deskX } = layout;
  const areas = officeAreas(all, groups, columns);
  const selected = all.find((a) => a.id === id) ?? all.find((a) => a.mood === 'waiting') ?? all[0];
  const { rooms, away, height } = meetingLayout(all, meetings ?? []);
  const currentRoom = rooms.find(room => room.people.some(a => a.member === selected));
  const speaking = currentRoom?.people.some(a => a.member === selected && a.speaking);
  const speakingText = t('发言中', 'Speaking');
  function pick(member: Member) {
    setId(member.id);
    play();
  }
  const waiting = all.filter((a) => a.mood === 'waiting').length;
  const busy = all.filter((a) => a.mood === 'busy').length;
  const listening = all.filter(a => away.has(a.id) && a.mood === 'idle').length;
  return (
    <Frame
      title={t('像素办公室', 'Pixel Office')}
      icon={<Building2 size={19} />}
      extra={<span className="badge">{all.length} {t('位员工', 'employees')}</span>}
    >
      <style>{`
    .roomies .office-map canvas,.roomies .office-footer canvas{image-rendering:pixelated;display:block;width:100%}
    .roomies .office-map{margin-top:12px;container-type:inline-size}
    .office-map .desks,.office-map .partition,.office-map .meetings{position:relative}
    .office-map .meeting-pair{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}
    .office-map .board{position:absolute;left:16%;width:68%;display:flex;align-items:center;justify-content:center;font-size:min(4.4cqw,15px);letter-spacing:.04em;font-weight:700;color:#fff9d9;line-height:1.2}
    .roomies .office-map button.desk.attendee{bottom:auto;padding:0;border-radius:2px}
    .office-map .attendee .plate{padding:0 min(1cqw,3px);font-size:min(3.8cqw,12px);line-height:1.16;border-radius:1cqw;box-shadow:0 1px #30223955}
    .office-map .desk.attendee.speaking .plate{color:#093735;border-color:#efffda;background:#84ffcd}
    .office-map .sign{position:absolute;display:flex;align-items:center;justify-content:center;gap:min(2cqw,7px);margin:0;padding:0 min(4.5cqw,15px);font-size:min(4cqw,16px);line-height:1.2;font-weight:700;color:#fff5dc}
    .office-map .sign small{flex:none;font-size:.86em;white-space:nowrap}
    .roomies .office-map button.desk{position:absolute;top:0;bottom:0;transform:translateX(-50%);background:transparent;border:none;padding:0 0 min(2cqw,7px);align-items:end;scroll-margin-block:8px 110px}
    .office-map .plate{display:flex;align-items:center;justify-content:center;gap:min(1.5cqw,5px);max-width:100%;padding:0 min(1.5cqw,5px);font-size:min(4.25cqw,12px);line-height:1.25;border:1px solid #583149;border-radius:5px;box-shadow:0 2px #743b48;background:#31283f;color:#fff4e4}
    .office-map .plate i{flex:none;height:min(2cqw,6px);width:min(2cqw,6px);border-radius:50%;background:currentColor}
    .office-map .plate .idle{color:#b9b6ce}
    .office-map .desk:hover .plate{border-color:#ffe2a8}
    .office-map .desk[aria-pressed=true] .plate{border-color:#89e5ca;background:#164944;color:#caffef}
    .office-map .clip,.office-footer .clip{display:block;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
    .roomies .office-footer{position:sticky;bottom:-16px;margin:12px -16px -16px;padding:10px 16px 14px;background:#191b30;border-top:1px solid #383b59}
    .roomies .office-footer canvas{width:30px;flex:none}
    .office-footer .identity{display:flex;gap:9px;align-items:center}
    .office-footer .identity small{display:block}
    .roomies .office-footer .line{margin-top:8px}
      `}</style>
      {team && !projectGroups && (
        <p className="hint">
          {t('当前版本仅提供房间成员。更新 airoom 可查看整个项目。', 'Update airoom to see the whole project. Only room members are available.')}
        </p>
      )}
      {projectGroups && !meetings && (
        <p className="hint">{t('更新 airoom 后可显示群聊会议。', 'Update airoom to show group meetings.')}</p>
      )}
      {selected && (
        <div className="line">
          <span className="busy">{busy} {t('工作中', 'working')}</span> ·
          <span className="waiting">{waiting} {t('待审批', 'waiting')}</span> ·
          {listening > 0 && <span>{listening} {t('听会中', 'listening')} ·</span>}
          <small>{all.length - busy - waiting - listening} {t('休息中', 'at rest')}</small>
        </div>
      )}
      <div className="office-map scene" ref={map}>
        <SceneCanvas width={width} height={54} clock draw={(c, tick) => officeWindow(c, tick, windowTime(new Date()), accents[0])} />
        {meetings && (
          <div className="meeting-pair">
            {rooms.map(({ name, people }, index) => {
              const title = name || t('会议室 ', 'Room ') + (index ? 'B' : 'A');
              return (
                <div className="meetings" role="group" key={index} aria-label={title}>
                  <SceneCanvas width={width / 2} height={height} draw={(c, tick) => conferenceRoom(
                    c, index, people, selected?.id, selected?.id === id ? reaction : null, tick,
                  )} />
                  <div className="board" style={{ top: 8 / height * 100 + '%', height: 17 / height * 100 + '%' }}>
                    <span className="clip" title={title}>{title}</span>
                  </div>
                  {people.map(({ member, x, y, standing, speaking }) => {
                    const position = standing ? t('站立', 'Standing') : t('就座', 'Seated');
                    const status = speaking ? speakingText : member.mood === 'waiting'
                      ? moodText(member.mood, t) : t('参会中', 'In meeting');
                    const label = [member.name, member.role, title, position, status].join(' · ');
                    return (
                      <button key={member.id} title={label} aria-label={label}
                        className={['desk attendee', standing ? 'standing' : 'seated',
                          speaking ? 'speaking' : ''].join(' ')}
                        aria-pressed={member === selected} onClick={() => pick(member)}
                        style={{
                          left: (x + inset) / (width / 2) * 100 + '%', top: (y - 6) / height * 100 + '%',
                          width: 33 / (width / 2) * 100 + '%', height: 40 / height * 100 + '%',
                        }}>
                        <span className="plate"><span className="clip">{member.name}</span></span>
                      </button>
                    );
                  })}
                </div>
              );
            })}
          </div>
        )}
        {areas.map(({ group, rows, count }, index) => {
          const name = group?.name ?? (groups.length ? t('未分组', 'Ungrouped') : t('办公室', 'Office'));
          const accent = accents[index % accents.length];
          return (
            <section key={group ? 'group-' + group.id : 'common'} aria-label={name}>
              {groups.length > 0 && (
                <Partition width={width} name={name} staff={count + ' ' + t('人', 'staff')} accent={accent} />
              )}
              {(count ? rows : [[]]).map((row, i) => (
                <div key={i} className="desks">
                  <SceneCanvas width={width} height={72} draw={(c, tick) => deskRow(
                    c, layout, row, selected?.id, selected?.id === id ? reaction : null, tick, accent,
                    index === areas.length - 1 && i === Math.max(0, rows.length - 1), away,
                  )} />
                  {row.map((member, column) => {
                    if (away.has(member.id)) return null;
                    const label = [member.name, member.role, moodText(member.mood, t)].join(' · ');
                    return (
                      <button
                        key={member.id}
                        className="desk"
                        title={label}
                        aria-label={label}
                        aria-pressed={member.id === selected?.id}
                        onClick={() => pick(member)}
                        style={{ left: deskX(column) / width * 100 + '%', width: 60 / width * 100 + '%' }}
                      >
                        <span className="plate">
                          <i className={member.mood} />
                          <span className="clip">{member.name}</span>
                        </span>
                      </button>
                    );
                  })}
                </div>
              ))}
            </section>
          );
        })}
      </div>
      {!selected ? (
        <p className="hint">
          {team
            ? projectGroups && t('当前项目还没有员工。', 'This project has no employees yet.')
            : t('请更新 airoom 以获取项目员工。', 'Update airoom to connect the project roster.')}
        </p>
      ) : (
        <div className="office-footer">
          <div className="identity">
            <Portrait role={selected.role} />
            <div className="clip">
              <b className="clip" title={selected.name + ' · ' + selected.role}>{selected.name} · {selected.role}</b>
              <small className={selected.mood + ' clip'} title={currentRoom?.name}>
                {speaking ? speakingText : currentRoom && selected.mood === 'idle'
                  ? t('参会中', 'In meeting') : moodText(selected.mood, t)}
                {currentRoom && ' · ' + currentRoom.name}
              </small>
            </div>
          </div>
          <div className="line">
            <button onClick={() => pick(selected)}>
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
      )}
    </Frame>
  );
}
