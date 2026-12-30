import motion from '../../assets/motion.json' with { type: 'json' };

export type Notice = 'waiting' | 'error' | 'task' | 'dm' | 'group' | 'message';
export type Counts = Partial<Record<Notice, number>>;
export type Clip = keyof typeof motion.clips;
export type Action = Exclude<Clip, 'rest' | 'busy' | 'carry'>;
export const priority = motion.notices as Notice[];

export function countsFor(input: Counts | undefined, waiting: boolean, enabled: boolean): Counts {
  if (!enabled) return {};
  const result: Counts = {};
  for (const key of priority) {
    const n = input?.[key] ?? 0;
    if (Number.isSafeInteger(n) && n > 0) result[key] = Math.min(n, 0xffffffff);
  }
  if (waiting && !result.waiting) result.waiting = 1;
  return result;
}

export class Reactions {
  private counts: Counts = {};
  private queue = new Set<Notice>();
  private paused?: number;
  private automatic = false;
  action: Action | null = null;
  started = performance.now();

  play(action: Action | null, now: number) {
    if (action === 'sleep') this.queue.clear();
    this.action = action;
    this.started = now;
    this.automatic = false;
  }

  notify(counts: Counts, quiet: boolean, now: number) {
    if (quiet && (this.action === 'depart' || this.action === 'arrive')) this.play(null, now);
    for (const key of priority) {
      if (quiet || !counts[key]) {
        this.queue.delete(key);
        if (this.automatic && key === this.action) this.play(null, now);
      } else if (counts[key]! > (this.counts[key] ?? 0)) this.queue.add(key);
    }
    this.counts = counts;
    this.tick(now);
  }

  pause(paused: boolean, now: number) {
    if (paused) this.paused ??= now;
    else if (this.paused !== undefined) {
      this.started += now - Math.max(this.started, this.paused);
      this.paused = undefined;
    }
  }

  tick(now: number) {
    if (this.paused !== undefined) return this.action;
    if (this.action && now - this.started >= motion.clips[this.action].duration * 1000)
      this.play(this.action === 'depart' ? 'arrive' : null, now);
    if (!this.action || this.action === 'sleep') {
      const key = priority.find((k) => this.queue.has(k));
      if (key) {
        this.queue.delete(key);
        this.play(key, now);
        this.automatic = true;
      }
    }
    return this.action;
  }
}

function values([, x = 0, y = 0, angle = 0, sx = 1, sy = sx, alpha = 1]: number[]) {
  return [x, y, angle, sx, sy, alpha];
}

export function pose(keys: number[][], time: number) {
  const i = keys.findIndex((k) => k[0] > time);
  if (i < 0) return values(keys[keys.length - 1]);
  if (!i) return values(keys[0]);
  const a = keys[i - 1],
    b = keys[i];
  const u = (time - a[0]) / (b[0] - a[0]);
  const weight = u * u * (3 - 2 * u);
  const to = values(b);
  return values(a).map((v, j) => v + (to[j] - v) * weight);
}

export function frame(
  action: Action | null,
  elapsed: number,
  time: number,
  busy: boolean,
  quiet: boolean,
): [Clip, number] {
  if (action) return [action, quiet ? 1 : elapsed];
  if (!quiet && !busy) {
    for (const [start, name] of [
      [9, 'wash'],
      [28, 'stretch'],
    ] as const) {
      const phase = (elapsed % 42) - start;
      if (phase >= 0 && phase < motion.clips[name].duration) return [name, phase];
    }
  }
  const id = busy ? 'busy' : 'rest';
  return [id, quiet ? 0 : time % motion.clips[id].duration];
}
