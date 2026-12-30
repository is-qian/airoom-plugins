export type SkyMode = 'auto' | 'day' | 'night';

export function skyAt(mode: SkyMode, date: Date) {
  if (mode !== 'auto') return mode;
  const hour = date.getHours();
  if (hour < 5 || hour >= 19) return 'night';
  if (hour < 8) return 'dawn';
  return hour < 17 ? 'day' : 'dusk';
}

export function watchSky(update: () => void) {
  let timer: number;
  function refresh() {
    window.clearTimeout(timer);
    if (document.hidden) return;
    update();
    timer = window.setTimeout(refresh, 60000 - (Date.now() % 60000));
  }
  refresh();
  window.addEventListener('focus', refresh);
  document.addEventListener('visibilitychange', refresh);
  return () => {
    window.clearTimeout(timer);
    window.removeEventListener('focus', refresh);
    document.removeEventListener('visibilitychange', refresh);
  };
}
