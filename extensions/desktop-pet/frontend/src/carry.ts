import motion from '../../assets/motion.json' with { type: 'json' };

function smooth(t: number) {
  const x = Math.max(0, Math.min(1, t));
  return x * x * (3 - 2 * x);
}

export class Carry {
  private last = 0;
  private age = 0;
  private released?: number;
  private swing = 0;
  private speed = 0;
  private heave = 0;
  private dx = 0;
  private dy = 0;
  active = false;

  grab(now: number) {
    this.active = true;
    this.last = now;
    this.age = this.swing = this.speed = this.heave = this.dx = this.dy = 0;
    this.released = undefined;
  }

  move(dx: number, dy: number, size: number) {
    if (size <= 0) return;
    this.dx += dx / size;
    this.dy += dy / size;
  }

  release() {
    this.released ??= this.age;
  }

  tick(now: number) {
    if (!this.active) return;
    const dt = Math.max(0, now - this.last) / 1000;
    this.last = now;
    this.age += dt;
    if (this.released !== undefined && this.age - this.released >= 0.45) {
      this.active = false;
      return;
    }
    this.speed = Math.max(-230, Math.min(230, this.speed + 320 * this.dx));
    this.heave = Math.max(-5, Math.min(6, this.heave - 24 * this.dy)) * Math.exp(-10 * dt);
    this.dx = this.dy = 0;
    for (let left = Math.min(dt, 0.25); left > 0; left -= 0.008) {
      const h = Math.min(0.008, left);
      this.speed -= (118 * this.swing + 9 * this.speed) * h;
      this.swing += this.speed * h;
    }
  }

  get phase() {
    return this.age % motion.clips.carry.duration;
  }

  pose(part: string, [x, y, angle, sx, sy, alpha]: number[], base: boolean) {
    const drop = this.released === undefined ? 0 : this.age - this.released;
    const up = smooth(this.age / 0.18) * (1 - smooth(drop / 0.18));
    const impact = smooth((drop - 0.13) / 0.07) - smooth((drop - 0.2) / 0.11)
      - 0.22 * (smooth((drop - 0.22) / 0.09) - smooth((drop - 0.31) / 0.14));
    const tilt = 18 * Math.tanh(this.swing / 18);
    if (part === 'actor') {
      const r = tilt * Math.PI / 180;
      x -= 126 * Math.sin(r);
      y += this.heave + 0.34 * Math.abs(tilt) + 126 * (Math.cos(r) - 1);
      angle += tilt;
    } else if (part === 'face') angle -= tilt * 0.55;
    else if (part === 'tail') angle += tilt * 0.65;
    else if (['handL', 'handR', 'footL', 'footR', 'pad', 'padR'].includes(part)) {
      x -= this.speed * 0.032;
      angle += this.speed * 0.06;
    }
    x *= up;
    y *= up;
    angle *= up;
    sx = 1 + (sx - 1) * up;
    sy = 1 + (sy - 1) * up;
    alpha = (base ? 1 - up : 0) + alpha * up;
    if (part === 'actor') {
      sx += 0.09 * impact;
      sy -= 0.12 * impact;
    } else if (part === 'tail') {
      x -= 10 * Math.max(0, impact);
      angle -= 14 * Math.max(0, impact);
    } else if (part === 'handL' || part === 'handR') {
      sx += 0.13 * impact;
      sy -= 0.16 * impact;
      y += 3 * impact;
    }
    return [x, y, angle, sx, sy, alpha];
  }
}
