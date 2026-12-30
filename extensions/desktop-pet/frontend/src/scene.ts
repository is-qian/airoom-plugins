import type { Carry } from './carry';
import art from '../../assets/kitten.json';
import motion from '../../assets/motion.json';
import { pose, type Clip, type Notice } from './motion';

const parts = motion.parts as [string, number, number][];
const expressions = ['eyes', 'dream', 'smile', 'squint', 'wink'];
const idle: Record<string, number[][]> = motion.clips.rest.tracks;

export function layers(style: number, coat: number, prefix: string, badge?: Notice) {
  const source: Record<string, string> = { ...art.styles[style], ...art.effects };
  source.head += art.details[coat];
  let html = source.defs;
  for (const [id] of parts) {
    if (id === '/') {
      html += '</g>';
      continue;
    }
    html += '<g data-layer="' + id + '">';
    if (motion.groups.includes(id)) continue;
    html +=
      id === 'eyes'
        ? expressions
            .map((name) => '<g data-expression="' + name + '">' + source[name] + '</g>')
            .join('')
        : source[id];
    html += '</g>';
  }
  if (badge) html += '<g class="pet-alert" data-notice="' + badge + '">' + source[badge] + '</g>';
  return {
    __html: art.tokens.reduce(
      (s, token, i) => s.split('@' + token).join(art.colors[coat][i]),
      html.split('CAT_').join(prefix),
    ),
  };
}

export function renderer(svg: SVGSVGElement, line: boolean) {
  const elements = new Map(
    Array.from(svg.querySelectorAll<SVGGElement>('[data-layer]'), (g) => [g.dataset.layer, g]),
  );
  const eyes = svg.querySelectorAll<SVGGElement>('[data-expression]');
  const badge = svg.querySelector<SVGGElement>('[data-notice]');
  return (id: Clip, time: number, phase: number, follow: boolean, carry?: Carry) => {
    const clip = motion.clips[id];
    if (badge) {
      badge.style.display = badge.dataset.notice === id ? 'none' : '';
      if (motion.notices.includes(id)) badge.setAttribute('transform', 'translate(-158 -5)');
      else badge.removeAttribute('transform');
    }
    const tracks: Record<string, number[][]> = clip.tracks;
    let expression = 'eyes';
    for (const [at, name] of clip.expression) if (+at <= phase) expression = String(name);
    eyes.forEach((g) => {
      g.style.display = g.dataset.expression === expression ? '' : 'none';
      g.classList.toggle('pet-look', follow && !tracks.eyes && g.dataset.expression === 'eyes');
    });
    for (const [part, cx, cy] of parts) {
      if (part === '/') continue;
      const layer = elements.get(part)!;
      const arm = part === 'armL' || part === 'armR';
      const joint = arm ? 'hand' + part.slice(-1) : part;
      const track = tracks[joint];
      if (!track && !motion.base.includes(part)) {
        layer.style.display = 'none';
        continue;
      }
      const transform = track
        ? pose(track, phase)
        : idle[part]
          ? pose(idle[part], time % motion.clips.rest.duration)
          : [0, 0, 0, 1, 1, 1];
      const [x, dy, turn, sx, height, alpha] = carry ? carry.pose(joint, transform, motion.base.includes(part)) : transform;
      const y =
        dy -
        (line &&
        (['mouth', 'worry', 'fish'].includes(part) ||
          (part === 'eyes' && ['dream', 'squint'].includes(expression)))
          ? 7
          : 0);
      const dx = (part === 'armL' ? -10 : 10) - x;
      const angle = arm ? (Math.atan2(dx, 24 + y) * 180) / Math.PI : turn;
      const sy = arm
        ? Math.max(1, Math.hypot(dx, 24 + y)) / 36
        : part === 'eyes' && expression === 'eyes'
          ? height * (0.08 + 0.92 * Math.min(1, Math.abs(((time % 4.3) - 4.14) / 0.1)))
          : height;
      layer.style.display = '';
      layer.style.opacity = String(alpha);
      layer.setAttribute(
        'transform',
        'translate(' +
          (cx + x) +
          ' ' +
          (cy + y) +
          ') rotate(' +
          angle +
          ') scale(' +
          sx +
          ' ' +
          sy +
          ') translate(' +
          -cx +
          ' ' +
          -cy +
          ')',
      );
    }
  };
}
