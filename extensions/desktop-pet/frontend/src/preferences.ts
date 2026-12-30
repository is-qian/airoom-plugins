import type { SkyMode } from './sky';

export const preferenceKey = 'roomies.pet.v2';

export function preferences(raw: unknown, reduced = false) {
  const obj = (typeof raw === 'object' && raw ? raw : {}) as Record<string, unknown>;
  const pick = (n: unknown) => (n === 1 || n === 2 ? n : 0);
  const flag = (key: string, fallback: boolean) =>
    typeof obj[key] === 'boolean' ? obj[key] : fallback;
  return {
    coat: pick(obj.coat) as number,
    style: pick(obj.style) as number,
    size:
      typeof obj.size === 'number' &&
      Number.isInteger(obj.size) &&
      obj.size >= 90 &&
      obj.size <= 280
        ? obj.size
        : 180,
    chase: flag('chase', false),
    follow: flag('follow', true),
    quiet: flag('quiet', reduced),
    alerts: flag('alerts', true),
    sky: (obj.sky === 'day' || obj.sky === 'night' ? obj.sky : 'auto') as SkyMode,
  };
}
export type Preferences = ReturnType<typeof preferences>;

export function readPreferences() {
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  try {
    const raw = localStorage.getItem(preferenceKey);
    return preferences(
      raw ? JSON.parse(raw) : { coat: Number(localStorage.getItem('roomies.pet.coat')) },
      reduced,
    );
  } catch {
    return preferences({}, reduced);
  }
}
