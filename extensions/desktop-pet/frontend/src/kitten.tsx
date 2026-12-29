import { useId, useRef, useState, useEffect } from 'react';
import art from '../../assets/kitten.json';
import type { Preferences } from './preferences';
import type { Mood } from '@airoom/roomies-ui';
import { translate } from '@airoom/roomies-ui';
import { Heart, Fish, Moon, Volleyball, Sun } from 'lucide-react';

type Action = keyof Pick<typeof art.effects, 'heart' | 'fish' | 'toy' | 'sleep'>;
type Props = {
  cfg: Preferences;
  lang: string;
  mood: Mood;
  act: (a: Action) => void;
  toggleBackground: () => void;
};
type Drag = { id: number; x: number; y: number; left: number; top: number; moved: boolean };

export function Playground({ cfg, lang, mood, act, toggleBackground }: Props) {
  const t = translate(lang);
  const prefix = 'pet' + useId().replace(/[^a-zA-Z0-9]/g, '') + '_';
  const style = art.styles[cfg.style];
  const svg = (part: string) => ({
    __html: art.tokens.reduce(
      (source, token, i) => source.split('@' + token).join(art.colors[cfg.coat][i]),
      part.split('CAT_').join(prefix),
    ),
  });
  const [action, setAction] = useState<Action | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const [pos, setPos] = useState({ x: 0.5, y: 0.68 });
  const [held, setHeld] = useState(false);
  const drag = useRef<Drag | null>(null);
  const cat = useRef<HTMLButtonElement>(null);
  useEffect(() => () => clearTimeout(timer.current), []);
  function play(a: Action) {
    clearTimeout(timer.current);
    setAction(a);
    timer.current = window.setTimeout(() => setAction(null), a === 'sleep' ? 12000 : 2100);
    act(a);
  }
  const busy = mood === 'busy' && !action;
  const smile = action === 'heart' || action === 'sleep';
  const actions = [
    ['heart', Heart, t('摸摸', 'Pat'), t('呼噜噜……再摸一下？', 'Purrr… one more pat?')],
    ['fish', Fish, t('喂鱼', 'Feed'), t('小鱼干收到啦，喵！', 'Thanks for the fish!')],
    ['toy', Volleyball, t('抛球', 'Ball'), t('看我一爪接住！', 'Watch me catch it!')],
    ['sleep', Moon, t('打盹', 'Nap'), t('嘘，正在做梦。', 'Shh… dreaming.')],
  ] as const;
  const follow = cfg.follow && !cfg.quiet;
  return (
    <>
      <div
        className={'scene pet-garden' + (cfg.dark ? ' night' : '') + (cfg.quiet ? ' still' : '')}
        onPointerMove={(e) => {
          const el = cat.current;
          if (!el) return;
          const b = el.getBoundingClientRect(),
            d = drag.current;
          if (d?.id === e.pointerId) {
            const dx = e.clientX - d.x,
              dy = e.clientY - d.y;
            if (!d.moved && Math.hypot(dx, dy) < 5) return;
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
        <div className="pet-orb" />
        <button
          className={'kitten ' + (action ?? (busy ? 'working' : '')) + (held ? ' held' : '')}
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
              moved: false,
            };
          }}
          onPointerUp={(e) => {
            const d = drag.current;
            if (d?.id !== e.pointerId) return;
            drag.current = null;
            setHeld(false);
            if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 5) play('heart');
          }}
          onLostPointerCapture={(e) => {
            if (drag.current?.id === e.pointerId) {
              drag.current = null;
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
          >
            <g dangerouslySetInnerHTML={svg(style.defs)} />
            <g className="pet-tail" dangerouslySetInnerHTML={svg(style.tail)} />
            <g dangerouslySetInnerHTML={svg(style.body)} />
            <g className="pet-paw" dangerouslySetInnerHTML={svg(style.paw)} />
            <g className="pet-head">
              <g dangerouslySetInnerHTML={svg(style.head)} />
              <g className={follow ? 'pet-look' : ''}>
                <g
                  className={smile ? 'pet-invisible' : 'pet-blink'}
                  dangerouslySetInnerHTML={svg(style.eyes)}
                />
              </g>
              <g className={smile ? '' : 'pet-lids'} dangerouslySetInnerHTML={svg(style.smile)} />
              {action === 'fish' && <g dangerouslySetInnerHTML={svg(art.effects.fish)} />}
            </g>
            {action && action !== 'fish' && (
              <g className={'pet-' + action} dangerouslySetInnerHTML={svg(art.effects[action])} />
            )}
            {busy && <g dangerouslySetInnerHTML={svg(art.effects.busy)} />}
            {cfg.alerts && mood === 'waiting' && (
              <g className="pet-alert" dangerouslySetInnerHTML={svg(art.effects.waiting)} />
            )}
          </svg>
        </button>
        <button
          className="pet-light"
          onClick={toggleBackground}
          aria-label={t('切换昼夜背景', 'Toggle day or night')}
          aria-pressed={cfg.dark}
        >
          {cfg.dark ? <Sun size={16} /> : <Moon size={16} />}
        </button>
      </div>
      <div className="line pet-actions">
        {actions.map(([id, Icon, label], i) => (
          <button key={id} aria-pressed={action === id} onClick={() => play(id)}>
            <Icon size={16} color={['#ffa9b4', '#86e1d5', '#ffd18b', '#c3b5ff'][i]} />
            {label}
          </button>
        ))}
      </div>
      <p className="hint" aria-live="polite">
        {actions.find(([id]) => id === action)?.[3] ??
          t('轻点摸头，按住拖动可以换个位置。', 'Tap to pat, or drag to move.')}
      </p>
    </>
  );
}
