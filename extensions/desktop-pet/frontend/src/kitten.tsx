import { Carry } from './carry';
import { useId, useRef, useState, useLayoutEffect, useMemo, useEffect } from 'react';
import { frame, priority, Reactions, type Action, type Counts, type Notice } from './motion';
import { layers, renderer } from './scene';
import { skyAt, watchSky, type SkyMode } from './sky';
import { Garden } from './garden';
import type { Preferences } from './preferences';
import type { Mood } from '@airoom/roomies-ui';
import { translate } from '@airoom/roomies-ui';
import {
  Heart,
  Fish,
  Moon,
  Volleyball,
  Sun,
  Clock,
  Hand,
  MoveHorizontal,
  Sparkles,
  Feather,
} from 'lucide-react';

type Props = {
  cfg: Preferences;
  counts: Counts;
  connected: boolean;
  lang: string;
  mood: Mood;
  act: (a: Action) => void;
  setSky: (mode: SkyMode) => void;
};
type Drag = {
  id: number;
  x: number;
  y: number;
  left: number;
  top: number;
  lastX: number;
  lastY: number;
  moved: boolean;
};

export function Playground({ cfg, counts, connected, lang, mood, act, setSky }: Props) {
  const t = translate(lang);
  const [localSky, setLocalSky] = useState(() => skyAt('auto', new Date()));
  useEffect(() => watchSky(() => setLocalSky(skyAt('auto', new Date()))), []);
  const sky = cfg.sky === 'auto' ? localSky : cfg.sky;
  const skyModes = {
    auto: [Clock, t('自动', 'Auto'), 'day'],
    day: [Sun, t('白天', 'Day'), 'night'],
    night: [Moon, t('夜晚', 'Night'), 'auto'],
  } as const;
  const [SkyIcon, mode, next] = skyModes[cfg.sky];
  const skyLabel = t(
    `背景为${mode}，切换为${skyModes[next][1]}`,
    `Background is ${mode}. Switch to ${skyModes[next][1]}`,
  );
  const prefix = 'pet' + useId().replace(/[^a-zA-Z0-9]/g, '') + '_';
  const badge = priority.find((k) => counts[k]);
  const [displayed, setDisplayed] = useState(cfg.coat);
  const art = useMemo(
    () => layers(cfg.style, displayed, prefix, badge),
    [cfg.style, displayed, prefix, badge],
  );
  const [reactions] = useState(() => new Reactions());
  const [action, setAction] = useState<Action | null>(null);
  const [replay, setReplay] = useState(0);
  const svg = useRef<SVGSVGElement>(null);
  const [pos, setPos] = useState({ x: 0.5, y: 0.68 });
  const [carry] = useState(() => new Carry());
  const [held, setHeld] = useState(false);
  const drag = useRef<Drag | null>(null);
  const cat = useRef<HTMLButtonElement>(null);
  const follow = cfg.follow && !cfg.quiet;
  useLayoutEffect(() => {
    if (cfg.quiet) carry.active = false;
    reactions.pause(carry.active, performance.now());
    const draw = renderer(svg.current!, cfg.style === 2);
    if (!cfg.quiet && displayed !== cfg.coat && reactions.action !== 'depart') {
      reactions.play('depart', performance.now());
    }
    reactions.notify(counts, cfg.quiet, performance.now());
    let handle = 0;
    let previous = -Infinity;
    const paint = (now: number) => {
      carry.tick(now);
      reactions.pause(carry.active, now);
      const active = reactions.tick(now);
      if (active !== 'depart' && displayed !== cfg.coat) setDisplayed(cfg.coat);
      if (active !== action) setAction(active);
      const time = cfg.quiet ? 0 : now / 1000;
      const [clip, phase] = frame(
        active,
        (now - reactions.started) / 1000,
        time,
        mood === 'busy',
        cfg.quiet,
      );
      if (carry.active) draw('carry', carry.phase, carry.phase, false, carry);
      else draw(clip, time, phase, follow);
      previous = now;
    };
    const animate = (now: number) => {
      if (carry.active || now - previous >= 30) paint(now);
      handle = requestAnimationFrame(animate);
    };
    paint(performance.now());
    if (!cfg.quiet) handle = requestAnimationFrame(animate);
    else if (reactions.action) {
      const timer = window.setInterval(() => {
        if (!reactions.tick(performance.now())) setAction(null);
      }, 150);
      return () => clearInterval(timer);
    }
    return () => cancelAnimationFrame(handle);
  }, [
    art,
    carry,
    cfg.coat,
    displayed,
    cfg.style,
    cfg.quiet,
    counts,
    follow,
    mood,
    reactions,
    action,
    replay,
  ]);

  function play(a: Action) {
    reactions.play(a, performance.now());
    setAction(a);
    setReplay((n) => n + 1);
    act(a);
  }
  const labels: Record<Notice, string> = {
    dm: t('私聊', 'DM'),
    group: t('群聊', 'Group'),
    task: t('待办', 'Task'),
    waiting: t('审批', 'Approval'),
    error: t('错误', 'Error'),
    message: t('其他消息', 'Other'),
  };
  const actions = [
    ['heart', Heart, t('摸摸', 'Pat'), t('呼噜噜……再摸一下？', 'Purrr… one more pat?')],
    ['fish', Fish, t('喂鱼', 'Feed'), t('小鱼干收到啦，喵！', 'Thanks for the fish!')],
    ['toy', Volleyball, t('抛球', 'Ball'), t('看我一爪接住！', 'Watch me catch it!')],
    ['sleep', Moon, t('打盹', 'Nap'), t('嘘，正在做梦。', 'Shh… dreaming.')],
    ['wave', Hand, t('击掌', 'High five'), t('啪！再来一次。', 'High five!')],
    ['stretch', MoveHorizontal, t('伸懒腰', 'Stretch'), t('一起伸个懒腰吧。', 'Stretch with me.')],
    ['wash', Sparkles, t('洗脸', 'Wash'), t('胡子也要梳整齐。', 'Grooming my whiskers.')],
    ['tailTap', Feather, t('逗尾巴', 'Tickle'), t('谁碰了我的尾巴？', 'Who touched my tail?')],
  ] as const;
  return (
    <>
      <div
        className={'scene pet-garden' + (cfg.quiet ? ' still' : '')}
        data-sky={sky}
        onPointerMove={(e) => {
          const el = cat.current;
          if (!el) return;
          const b = el.getBoundingClientRect(),
            d = drag.current;
          if (d?.id === e.pointerId) {
            const dx = e.clientX - d.x,
              dy = e.clientY - d.y;
            if (!d.moved && Math.hypot(dx, dy) < 5) return;
            if (!cfg.quiet) {
              if (!d.moved) carry.grab(performance.now());
              carry.move(e.clientX - d.lastX, e.clientY - d.lastY, Math.min(b.width, b.height));
            }
            d.lastX = e.clientX;
            d.lastY = e.clientY;
            d.moved = true;
            setHeld(true);
            const r = e.currentTarget.getBoundingClientRect();
            const fraction = (v: number, space: number) =>
              space <= 0 ? 0.5 : Math.min(1, Math.max(0, v / space));
            setPos({
              x: fraction(d.left + dx, r.width - b.width),
              y: fraction(d.top + dy, r.height - b.height),
            });
          } else if (follow) {
            const gaze = (v: number) => Math.max(-1, Math.min(v, 1));
            el.style.setProperty(
              '--look-x',
              3 * gaze(((e.clientX - b.left) / b.width) * 2 - 1) + 'px',
            );
            el.style.setProperty(
              '--look-y',
              2 * gaze(((e.clientY - b.top) / b.height) * 2 - 1) + 'px',
            );
          }
        }}
        onPointerLeave={() => {
          cat.current?.style.removeProperty('--look-x');
          cat.current?.style.removeProperty('--look-y');
        }}
      >
        <Garden />
        <button
          className={
            'kitten ' + (action ?? (mood === 'busy' ? 'working' : '')) + (held ? ' held' : '')
          }
          ref={cat}
          aria-label={t('拖动或摸摸小猫', 'Drag or pat the cat')}
          style={{
            width: cfg.size,
            left: pos.x * 100 + '%',
            top: pos.y * 100 + '%',
            transform: 'translate(' + -pos.x * 100 + '%,' + -pos.y * 100 + '%)',
          }}
          onPointerDown={(e) => {
            if (e.button !== 0 || drag.current) return;
            const el = e.currentTarget,
              b = el.getBoundingClientRect(),
              r = el.parentElement!.getBoundingClientRect();
            el.setPointerCapture(e.pointerId);
            drag.current = {
              id: e.pointerId,
              x: e.clientX,
              y: e.clientY,
              left: b.left - r.left,
              top: b.top - r.top,
              lastX: e.clientX,
              lastY: e.clientY,
              moved: false,
            };
          }}
          onPointerUp={(e) => {
            const d = drag.current;
            if (d?.id !== e.pointerId) return;
            drag.current = null;
            carry.release();
            setHeld(false);
            if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 5) {
              const b = e.currentTarget.getBoundingClientRect();
              const side = Math.min(b.width, b.height);
              const x = 110 + (220 * (e.clientX - b.left - b.width / 2)) / side;
              const y = 110 + (220 * (e.clientY - b.top - b.height / 2)) / side;
              play(x > 158 && y > 116 ? 'tailTap' : y > 151 ? 'wave' : 'heart');
            }
          }}
          onLostPointerCapture={(e) => {
            if (drag.current?.id === e.pointerId) {
              drag.current = null;
              carry.release();
              setHeld(false);
            }
          }}
          onClick={(e) => {
            if (e.detail === 0) play('heart');
          }}
        >
          <svg
            viewBox="0 0 220 220"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
            ref={svg}
            dangerouslySetInnerHTML={art}
          />
        </button>
        <button
          className="pet-light"
          type="button"
          onClick={() => setSky(next)}
          aria-label={skyLabel}
          title={skyLabel}
        >
          <SkyIcon size={14} />
          {mode}
        </button>
      </div>
      <div className="line pet-actions">
        {actions.map(([id, Icon, label], i) => (
          <button key={id} aria-pressed={action === id} onClick={() => play(id)}>
            <Icon size={16} color={['#ffa9b4', '#86e1d5', '#ffd18b', '#c3b5ff'][i % 4]} />
            {label}
          </button>
        ))}
      </div>
      <p className="hint" aria-live="polite">
        {actions.find(([id]) => id === action)?.[3] ??
          (action
            ? labels[action as Notice]
            : t('点小猫的头、爪子或尾巴试试。', 'Try tapping the head, paws or tail.'))}
      </p>
      <details className="pet-demo">
        <summary>
          {t('试播提醒动作', 'Preview alerts')}
          {cfg.alerts && badge
            ? ' · ' +
              priority
                .filter((k) => counts[k])
                .map((k) => labels[k] + ' ' + counts[k])
                .join(' · ')
            : ''}
        </summary>
        <div className="line">
          {(['dm', 'group', 'waiting', 'task', 'error', 'message'] as const).map((key) => (
            <button key={key} aria-pressed={action === key} onClick={() => play(key)}>
              {labels[key]}
            </button>
          ))}
        </div>
        {!connected && (
          <p className="hint">
            {t(
              '当前宿主仅同步房间状态，其他提醒可试播。',
              'This host only provides room activity.',
            )}
          </p>
        )}
      </details>
    </>
  );
}
