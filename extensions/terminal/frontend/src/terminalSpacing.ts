export const cellWidths = { compact: 6.25, normal: 7.25, wide: 8.25 };
export type Spacing = keyof typeof cellWidths;

const key = 'airoom:terminal:spacing';

export function readSpacing(): Spacing {
  try {
    const value = localStorage.getItem(key);
    if (value === 'normal' || value === 'wide') return value;
  } catch {}
  return 'compact';
}

export function saveSpacing(value: Spacing) {
  try {
    localStorage.setItem(key, value);
  } catch {}
}

// xterm rounds spacing to device pixels, while the screen width is in CSS pixels.
export function letterSpacing(mode: Spacing, cellWidth: number, current: number, dpr: number) {
  if (cellWidth <= 0) return current;
  return current + Math.round((cellWidths[mode] - cellWidth) * dpr);
}
