import type { PanelActivity, PanelProps, WorkspaceExtension } from '@airoom/sdk/workspace';
export function workspaceExtension(lang: string): WorkspaceExtension {
  const zh = lang.startsWith('zh');
  return {
    title: zh ? '像素办公室' : 'Pixel Office',
    description: zh ? '查看项目员工、分组和群聊会议，点选员工进入私聊。' : 'Follow group meetings, speakers and project employees on one office floor.',
    Icon: Building2, resident: true, fullHeight: true, activity: true,
  };
}

import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Building2, ChevronRight, Heart, Mail, MessageCircle, Moon, Sun } from 'lucide-react';
import { Frame, moodText, translate, type Translator } from '@airoom/roomies-ui';
import {
  animal, conferenceRoom, deskRow, hallway, officeWindow, partition, sign, species, walker, type Reaction,
} from './art';
import { meetingLayout, officeAreas, officeLayout, roomWidth, unreadInbox, windowTime, type Group, type Member } from './office';
import { hallHeight, partitionHeight, rowHeight, updateWalks, walkFrame, walkMap, windowHeight, type Walks } from './walk';
import { palettes, readTheme, saveTheme, type Palette } from './theme';

function unreadText(count: number, t: Translator) {
  return t(`${count} 条未读私聊`, `${count} unread DM${count === 1 ? '' : 's'}`);
}

function memberLabel(member: Member, t: Translator, ...details: string[]) {
  if (member.unread) details.push(unreadText(member.unread, t));
  return [member.name, member.role, ...details].join(' · ');
}

function UnreadBubble({ count, right }: { count?: number; right?: boolean }) {
  if (!count) return null;
  return (
    <svg className={'dm-bubble' + (right ? ' right' : '')} aria-hidden viewBox="0 0 18 18" shapeRendering="crispEdges">
      <path fill="#32182f" d="M3 0h12v1h2v2h1v8h-1v2h-2v5h-2v-1h-2v-2H9v-1H3v-1H1v-2H0V3h1V1h2Z" />
      <path fill="#ff9c8b" d="M3 1h12v1h1v1h1v8h-1v1h-2v4h-1v-1h-1v-1h-2v-1H3v-1H2v-1H1V3h1V2h1Z" />
      <path fill="#e72941" d="M3 2h12v1h1v8h-1v1h-2v2h-1v-1h-1v-1H3v-1H2V3h1Z" />
      <path fill="#fff9e6" d="M4 4h10v1h-2v1h-2v1H8V6H6V5H4ZM4 6h2v1h2v1h2V7h2V6h2v4H4Z" />
    </svg>
  );
}

function TaskBubble() {
  return (
    <svg className="task-bubble" aria-hidden viewBox="0 0 16 16" shapeRendering="crispEdges">
      <path fill="#421f25" d="M2 0h12v2h2v10h-2v2h-4v2H6v-2H2v-2H0V2h2Z" />
      <path fill="#ffb335" d="M3 1h10v1h2v9h-2v2H9v2H7v-2H3v-2H1V2h2Z" />
      <path fill="#fff0a6" d="M3 1h10v1H3v2H2V2h1Z" />
      <path fill="#421f25" d="M7 3h2v5H7zm0 6h2v2H7z" />
    </svg>
  );
}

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
  }, [draw, width, height]);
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

function Partition({ name, staff, accent, width, palette }: {
  width: number; name: string; staff: string; accent: string; palette: Palette;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const c = ref.current?.getContext('2d');
    if (c) partition(c, accent, palette);
  }, [accent, width, palette]);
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

type Floor = ReturnType<typeof walkMap>;

function useWalks(floor: Floor, roomHeight: number) {
  const previous = useRef<Floor | null>(null);
  const [state, setState] = useState<{ walks: Walks; height: number }>(() => ({ walks: new Map(), height: roomHeight }));
  useLayoutEffect(() => {
    const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
    const before = previous.current;
    previous.current = floor;
    const now = performance.now();
    const animate = before && !motion.matches && !document.hidden;
    setState(old => {
      // Keep the old door below the last standing row until everyone has walked out.
      const height = Math.max(roomHeight, old.height);
      const walks: Walks = animate ? updateWalks(before, floor, old.walks, height, now) : new Map();
      if (!walks.size && !old.walks.size && roomHeight === old.height) return old;
      return { walks, height: walks.size ? height : roomHeight };
    });
  }, [floor, roomHeight]);
  useLayoutEffect(() => {
    const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
    const stop = () => {
      if (motion.matches || document.hidden) setState({ walks: new Map(), height: roomHeight });
    };
    motion.addEventListener('change', stop);
    document.addEventListener('visibilitychange', stop);
    return () => {
      motion.removeEventListener('change', stop);
      document.removeEventListener('visibilitychange', stop);
    };
  }, [roomHeight]);
  useEffect(() => {
    if (!state.walks.size) return;
    const end = Math.min(...Array.from(state.walks.values(), w => w.end));
    const timer = window.setTimeout(() => {
      const now = performance.now();
      setState(old => {
        const walks = new Map([...old.walks].filter(([, walk]) => walk.end > now));
        return { walks, height: walks.size ? old.height : roomHeight };
      });
    }, Math.max(1, end - performance.now()));
    return () => clearTimeout(timer);
  }, [state, roomHeight]);
  return state;
}

function Walkers({ floor, walks, height, team, selected, pick, reaction, speakers, lang }: {
  floor: Floor; walks: Walks; height: number; team: Member[]; selected?: string;
  pick: (member: Member) => void; reaction: Reaction | null; speakers: Set<string>; lang: string;
}) {
  const layer = useRef<HTMLDivElement>(null);
  const t = translate(lang);
  const moving = team.filter(member => walks.has(member.id));
  useLayoutEffect(() => {
    const sprites = moving.map((member, i) => {
      const button = layer.current!.children[i] as HTMLButtonElement;
      const c = button.querySelector('canvas')!.getContext('2d');
      const walk = walks.get(member.id)!;
      let last = '';
      return (now: number) => {
        const { x, y, dx, dy, step } = walkFrame(floor, member.id, walk, height, now);
        button.style.transform = 'translate(' + (x - 20) / 40 * 100 + '%, ' + (y - 39) / 44 * 100 + '%)';
        const pose = [dx, dy, step].join();
        if (c && last !== pose) {
          const chosen = member.id === selected;
          walker(c, species(member.role), dx, dy, step, chosen, speakers.has(member.id), chosen ? reaction : null);
          last = pose;
        }
      };
    });
    let frame: number;
    const paint = (now: number) => {
      for (const draw of sprites) draw(now);
      frame = requestAnimationFrame(paint);
    };
    paint(performance.now());
    return () => cancelAnimationFrame(frame);
  });
  return (
    <div ref={layer} className="walkers">
      {moving.map(member => {
        const walk = walks.get(member.id)!;
        const action = walk.to ? t('前往会议室', 'Going to meeting') : t('返回工位', 'Returning to desk');
        const status = speakers.has(member.id) ? t('发言中', 'Speaking') : moodText(member.mood, t);
        const label = memberLabel(member, t, action, status);
        return (
          <button key={member.id} className="desk walking" title={label} aria-label={label}
            style={{ width: 40 / floor.layout.width * 100 + '%' }}
            aria-pressed={member.id === selected} onClick={() => pick(member)}>
            <canvas width={40} height={44} aria-hidden />
            <UnreadBubble count={member.unread} />
            <span className="plate"><span className="clip">{member.name}</span></span>
          </button>
        );
      })}
    </div>
  );
}

import { useReducer } from 'react';
import type { ActivityEvent } from '@airoom/sdk/workspace';
import { officeSchedules, type OfficeMeeting } from './officeMeetings';
import { projectOffice } from './roomActivity';

export function Panel(props: PanelProps) {
  const { active, activity, session } = props;
  const [schedules, update] = useReducer(officeSchedules, new Map());
  const project = activity?.project;
  useLayoutEffect(() => {
    if (project) update(project);
  }, [project]);
  useLayoutEffect(() => session.subscribe<ActivityEvent>('activity', update), [session]);
  const pending = !!activity?.bmadActions?.length;
  useEffect(() => {
    session.setIndicator(pending);
    return () => session.setIndicator(false);
  }, [session, pending]);
  if (!active || !activity) return null;
  const id = project?.workspace.id;
  const team = projectOffice(project ?? null, activity.statuses, id ? schedules.get(id)?.meetings : [],
    id ? activity.unread[id] : undefined);
  return <Office key={id} lang={props.lang} {...team} openChat={activity.openChat} bmadActions={activity.bmadActions} />;
}

function Office({
  lang,
  team: all,
  groups,
  meetings,
  openChat,
  bmadActions = [],
}: {
  lang: string;
  team: Member[];
  groups: Group[];
  meetings: (OfficeMeeting | null)[];
  openChat: (id: string) => void;
  bmadActions?: PanelActivity['bmadActions'];
}) {
  const t = translate(lang);
  const [theme, setTheme] = useState(readTheme);
  const palette = palettes[theme];
  const { accents } = palette;
  const [id, setId] = useState<string>();
  const [reaction, play] = useReaction();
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
  const areas = useMemo(() => officeAreas(all, groups, columns), [all, groups, columns]);
  const selected = all.find((a) => a.id === id) ?? all.find((a) => a.mood === 'waiting') ?? all[0];
  const { total, next } = unreadInbox(all, selected);
  const { rooms, away, height: roomHeight } = useMemo(() => meetingLayout(all, meetings), [all, meetings]);
  const floor = useMemo(() => walkMap(layout, areas, groups.length > 0, rooms), [layout, areas, groups.length, rooms]);
  const { walks, height } = useWalks(floor, roomHeight);
  const emptyDesks = new Set([...away, ...walks.keys()]);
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
      extra={
        <div className="office-theme" role="group" aria-label={t('办公室主题', 'Office theme')}>
          {(['dark', 'light'] as const).map(value => {
            const label = value === 'dark' ? t('暗色主题', 'Dark theme') : t('亮色主题', 'Light theme');
            const Icon = value === 'dark' ? Moon : Sun;
            return (
              <button key={value} type="button" title={label} aria-label={label} aria-pressed={theme === value}
                onClick={() => { setTheme(value); saveTheme(value); }}>
                <Icon size={16} aria-hidden />
              </button>
            );
          })}
        </div>
      }
    >
      <style>{`
    .roomies .office-theme{margin-left:auto;display:flex;flex:none;gap:2px;padding:2px;background:#0c0e1e;border-radius:10px}
    .roomies .office-theme button{width:32px;height:28px;padding:0;background:transparent;border:1px solid transparent;border-radius:8px;color:#abb2cd}
    .roomies .office-theme button:hover{background:#272c45;color:white}
    .roomies .office-theme button[aria-pressed=true]{background:#253d49;border-color:#4a847e;color:#96eed9}
    .roomies .office-theme button:last-child[aria-pressed=true]{background:#493439;border-color:#996d51;color:#ffd293}
    .roomies .office-theme button svg{color:inherit}
    .roomies .office-summary{display:flex;align-items:center;flex-wrap:wrap;gap:3px 12px}
    .roomies .office-summary .badge{margin-left:0}
    .office-map[data-theme=dark] .plate{background:#171b30;box-shadow:0 2px #14162b;border-color:#48506b;color:#ecebfa}
    .roomies .office-map[data-theme=dark] ~ .office-footer button.primary{background:#20524f;border-color:#41847c;color:#bcf6e5}
    .roomies .office-map[data-theme=dark] ~ .office-footer button.primary:hover{background:#276661}
    .roomies .office-map canvas,.roomies .office-footer canvas{image-rendering:pixelated;display:block;width:100%}
    .roomies .office-map{margin-top:12px;container-type:inline-size}
    .office-map .desks,.office-map .partition,.office-map .meetings{position:relative}
    .office-map .walkers{position:absolute;inset:0;pointer-events:none}
    .roomies .office-map button.desk.walking{left:0;bottom:auto;padding:0;display:block;pointer-events:auto;will-change:transform}
    .office-map .walking .plate{display:none;position:absolute;top:94%;left:50%;transform:translateX(-50%);white-space:nowrap}
    .office-map .walking:is(:hover,:focus-visible,[aria-pressed=true]){z-index:1}
    .office-map .walking:is(:hover,:focus-visible,[aria-pressed=true]) .plate{display:flex}
    .office-map .meeting-pair{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}
    .office-map .board{position:absolute;left:16%;width:68%;display:flex;align-items:center;justify-content:center;font-size:min(4.4cqw,15px);letter-spacing:.04em;font-weight:700;color:#fff9d9;line-height:1.2}
    .roomies .office-map button.board{left:11%;width:78%;gap:1cqw;padding:0 1cqw;border:1px solid #ffbf54;border-radius:2px;background:#542e19;color:#fff4be;box-shadow:0 0 6px #ffb33288}
    .roomies .office-map button.board:hover,.roomies .bmad-inbox button:hover{background:#77441a}
    .roomies .task-bubble{width:17px;flex:none}
    .office-map .board .task-bubble{width:min(5.5cqw,20px)}
    .roomies .office-map button.desk.attendee{bottom:auto;padding:0;border-radius:2px}
    .office-map .attendee .plate{padding:0 min(1cqw,3px);font-size:min(3.8cqw,12px);line-height:1.16;border-radius:1cqw;box-shadow:0 1px #30223955}
    .office-map .desk.attendee.speaking .plate{color:#093735;border-color:#efffda;background:#84ffcd}
    .office-map .dm-bubble{position:absolute;pointer-events:none;top:0;left:9%;width:30%;height:auto}
    .office-map .attendee .dm-bubble{top:-13%;left:-22%;width:52%}
    .office-map .attendee .dm-bubble.right{left:auto;right:-22%;transform:scaleX(-1)}
    .office-map .standing .dm-bubble{left:-6%;width:46%}
    .office-map .walking .dm-bubble{top:-3%;left:0;width:44%}
    @media(prefers-reduced-motion:no-preference){
      .roomies .task-bubble{animation:office-task 2.4s ease-in-out infinite}
      @keyframes office-task{
        0%,100%{filter:brightness(.92)}
        50%{filter:brightness(1.22) drop-shadow(0 0 4px #ffb327)}
      }
      .office-map .dm-bubble{animation:office-unread 2.4s ease-in-out infinite}
      @keyframes office-unread{
        0%,100%{filter:brightness(.88) drop-shadow(0 0 1px #ff244433)}
        50%{filter:brightness(1.22) drop-shadow(0 0 4px #ff2444ed)}
      }
    }
    .office-map .sign{position:absolute;display:flex;align-items:center;justify-content:center;gap:min(2cqw,7px);margin:0;padding:0 min(4.5cqw,15px);font-size:min(4cqw,16px);line-height:1.2;font-weight:700;color:#fff5dc}
    .office-map .sign small{flex:none;font-size:.86em;white-space:nowrap}
    .roomies .office-map button.desk{position:absolute;top:0;bottom:0;transform:translateX(-50%);background:transparent;border:none;padding:0 0 min(2cqw,7px);align-items:end;scroll-margin-block:8px 110px}
    .office-map .plate{display:flex;align-items:center;justify-content:center;gap:min(1.5cqw,5px);max-width:100%;padding:0 min(1.5cqw,5px);font-size:min(4.25cqw,12px);line-height:1.25;border:1px solid #583149;border-radius:5px;box-shadow:0 2px #743b48;background:#31283f;color:#fff4e4}
    .office-map .plate i{flex:none;height:min(2cqw,6px);width:min(2cqw,6px);border-radius:50%;background:currentColor}
    .office-map .plate .idle{color:#b9b6ce}
    .office-map .desk:hover .plate{border-color:#ffe2a8}
    .office-map .desk[aria-pressed=true] .plate{border-color:#89e5ca;background:#164944;color:#caffef}
    .office-map .clip,.office-footer .clip{display:block;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
    .roomies .bmad-inbox{max-height:96px;overflow:auto;margin-bottom:9px}
    .roomies .bmad-inbox button{width:100%;padding:4px 8px;background:#482c1d;border-color:#c88635;color:#ffe097;font-size:12px;text-align:left}
    .roomies .bmad-inbox button+button{margin-top:4px}
    .bmad-inbox svg{flex:none}
    .bmad-inbox .clip{flex:1}
    .bmad-inbox .clip span{display:block;overflow:hidden;text-overflow:ellipsis;color:#fff1db}
    .roomies .office-footer{position:sticky;bottom:-16px;margin:12px -16px -16px;padding:10px 16px 14px;background:#191b30;border-top:1px solid #383b59}
    .roomies .office-footer canvas{width:30px;flex:none}
    .office-footer .identity{display:flex;gap:9px;align-items:center}
    .office-footer .identity small{display:block}
    .roomies .office-footer .line{margin-top:8px}
    .roomies .office-footer .dm-inbox{width:100%;margin-bottom:9px;padding:5px 9px;background:#522039;border-color:#bd4967;color:#fff1f4;font-size:12px}
    .roomies .office-footer .dm-inbox:hover{background:#742543}
    .dm-inbox svg,.dm-inbox strong{flex:none}
    .dm-inbox svg:first-child{color:#ff96ae}
    .dm-inbox .clip{margin-left:auto}
      `}</style>
      <div className="office-summary">
        <span className="badge">{all.length} {t('位员工', 'employees')}</span>
        {selected && <>
          <span className="busy">{busy} {t('工作中', 'working')}</span>
          <span className="waiting">{waiting} {t('待审批', 'waiting')}</span>
          {listening > 0 && <span>{listening} {t('听会中', 'listening')}</span>}
          <small>{all.length - busy - waiting - listening} {t('休息中', 'at rest')}</small>
        </>}
      </div>
      <div className="office-map scene" data-theme={theme} ref={map}>
        <SceneCanvas width={width} height={windowHeight} clock draw={(c, tick) => officeWindow(c, tick, windowTime(new Date()), accents[0], palette)} />
        <div className="meeting-pair">
          {rooms.map(({ name, people }, index) => {
            const title = name || t('会议室 ', 'Room ') + (index ? 'B' : 'A');
            const action = bmadActions.find(a => a.roomId === meetings[index]?.roomId);
            const board = { top: 8 / height * 100 + '%', height: 17 / height * 100 + '%' };
            return (
              <div className="meetings" role="group" key={index} aria-label={title}>
                <SceneCanvas width={width / 2} height={height} draw={(c, tick) => conferenceRoom(
                  c, index, people, selected?.id, selected?.id === id ? reaction : null, tick, walks, palette,
                )} />
                {action ? (
                  <button type="button" className="board" style={board} onClick={action.open}
                    title={title + ' · BMAD · ' + action.label} aria-label={title + ' · BMAD · ' + action.label}>
                    <TaskBubble />
                    <span className="clip">{title}</span>
                  </button>
                ) : (
                  <div className="board" style={board}><span className="clip" title={title}>{title}</span></div>
                )}
                {people.map(({ member, x, y, standing, speaking }) => {
                  if (walks.has(member.id)) return null;
                  const position = standing ? t('站立', 'Standing') : t('就座', 'Seated');
                  const status = speaking ? speakingText : member.mood === 'waiting'
                    ? moodText(member.mood, t) : t('参会中', 'In meeting');
                  const label = memberLabel(member, t, title, position, status);
                  return (
                    <button key={member.id} title={label} aria-label={label}
                      className={['desk attendee', standing ? 'standing' : 'seated',
                        speaking ? 'speaking' : ''].join(' ')}
                      aria-pressed={member === selected} onClick={() => pick(member)}
                      style={{
                        left: (x + inset) / (width / 2) * 100 + '%', top: (y - 6) / height * 100 + '%',
                        width: 33 / (width / 2) * 100 + '%', height: 40 / height * 100 + '%',
                      }}>
                      <UnreadBubble count={member.unread} right={!standing && x > roomWidth / 2} />
                      <span className="plate"><span className="clip">{member.name}</span></span>
                    </button>
                  );
                })}
              </div>
            );
          })}
        </div>
        <SceneCanvas width={width} height={hallHeight} draw={c => hallway(c, palette)} />
        {areas.map(({ group, rows, count }, index) => {
          const name = group?.name ?? (groups.length ? t('未分组', 'Ungrouped') : t('办公室', 'Office'));
          const accent = accents[index % accents.length];
          return (
            <section key={group ? 'group-' + group.id : 'common'} aria-label={name}>
              {groups.length > 0 && (
                <Partition width={width} name={name} staff={count + ' ' + t('人', 'staff')} accent={accent} palette={palette} />
              )}
              {(count ? rows : [[]]).map((row, i) => (
                <div key={i} className="desks">
                  <SceneCanvas width={width} height={rowHeight} draw={(c, tick) => deskRow(
                    c, layout, row, selected?.id, selected?.id === id ? reaction : null, tick, accent,
                    index === areas.length - 1 && i === Math.max(0, rows.length - 1), emptyDesks, palette,
                  )} />
                  {row.map((member, column) => {
                    if (emptyDesks.has(member.id)) return null;
                    const label = memberLabel(member, t, moodText(member.mood, t));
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
                        <UnreadBubble count={member.unread} />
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
        {walks.size > 0 && (
          <Walkers floor={floor} walks={walks} height={height} team={all} selected={selected?.id} pick={pick}
            reaction={selected?.id === id ? reaction : null} lang={lang}
            speakers={new Set(rooms.flatMap(room => room.people.filter(a => a.speaking).map(a => a.member.id)))} />
        )}
      </div>
      {!selected && (
        <p className="hint">
          {t('当前项目还没有员工。', 'This project has no employees yet.')}
        </p>
      )}
      {(selected || bmadActions.length > 0) && (
        <div className="office-footer">
          {bmadActions.length > 2 && (
            <small className="waiting">{t(`共 ${bmadActions.length} 项 BMAD 待办`, `${bmadActions.length} pending BMAD tasks`)}</small>
          )}
          {bmadActions.length > 0 && (
            <div className="bmad-inbox" aria-live="polite">
              {bmadActions.map(action => (
                <button key={action.roomId} type="button" onClick={action.open}
                  title={action.roomName + ' · BMAD · ' + action.label}>
                  <TaskBubble />
                  <span className="clip">BMAD · {action.label}<span>{action.roomName}</span></span>
                  <ChevronRight size={15} />
                </button>
              ))}
            </div>
          )}
          {next && (
            <button className="dm-inbox" onClick={() => openChat(next.id)}
              title={memberLabel(next, t, t('查看私聊', 'Open chat'))}>
              <Mail size={16} />
              <strong>{unreadText(total, t)}</strong>
              <span className="clip">{next.name}</span>
              <ChevronRight size={15} />
            </button>
          )}
          {selected && <>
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
              <button className="primary" onClick={() => openChat(selected.id)}>
                <MessageCircle size={15} />
                {t('去私聊', 'Chat')}
              </button>
            </div>
          </>}
        </div>
      )}
    </Frame>
  );
}
