import type { PanelProps, WorkspaceExtension } from '@airoom/sdk/workspace';
export function workspaceExtension(lang: string): WorkspaceExtension {
  const zh = lang.startsWith('zh');
  return {
    title: zh ? '独立桌宠' : 'Desktop Pet',
    description: zh ? '在面板里逗猫，或在本机 Linux 桌面打开悬浮窗。' : 'An interactive desktop cat with three illustration styles and room activity alerts.',
    Icon: Cat, resident: true, fullHeight: true, workIntervalMs: 15000,
  };
}

import { useCallback, useEffect, useRef, useState, useMemo } from 'react';
import { Cat, Monitor } from 'lucide-react';
import type { Mood } from '@airoom/roomies-ui';
import { Badge, Frame, translate } from '@airoom/roomies-ui';
import { Playground } from './kitten';
import { petStyle } from './petStyle';
import { preferenceKey, readPreferences, type Preferences } from './preferences';

import { countsFor, type Counts } from './motion';

type Props = {
  notices?: Counts;
  lang: string;
  query: (params: object) => Promise<unknown>;
  active?: boolean;
  localDesktop?: boolean;
  mood?: Mood;
};

import { petActivity, petNotices } from './activity';

export function Panel(props: PanelProps) {
  const { activity } = props;
  const state = useMemo(() => {
    if (!activity) return {};
    const { mood, waiting } = petActivity(activity.work);
    return { mood, notices: petNotices(activity.unread, waiting, activity.tasks, activity.errors) };
  }, [activity?.work, activity?.unread, activity?.tasks, activity?.errors]);
  return <Pet lang={props.lang} query={props.query} active={props.active} localDesktop={props.localDesktop} {...state} />;
}

function Pet({
  lang,
  query,
  active = true,
  localDesktop = false,
  notices,
  mood = 'idle',
}: Props) {
  const t = translate(lang);
  const [cfg, setCfg] = useState(readPreferences);
  const prefs = useRef(cfg);
  const [waylandFallback, setWaylandFallback] = useState(false);
  const [movable, setMovable] = useState(true);
  const [desktopUnsaved, setDesktopUnsaved] = useState(false);
  const [unsaved, setUnsaved] = useState(false);
  const [visible, setVisible] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const seq = useRef(0);
  const { style, coat, size, follow, chase, quiet, alerts } = cfg;
  const counts = useMemo(
    () => countsFor(notices, mood === 'waiting', alerts),
    [notices, mood, alerts],
  );
  const english = !lang.startsWith('zh');
  const change = useCallback((patch: Partial<Preferences>) => {
    const next = { ...prefs.current, ...patch };
    prefs.current = next;
    setCfg(next);
    try {
      localStorage.setItem(preferenceKey, JSON.stringify(next));
      setUnsaved(false);
    } catch {
      setUnsaved(true);
    }
  }, []);
  const request = useCallback(
    async (action: string, body: object = {}) => {
      const ticket = ++seq.current;
      try {
        const result = (await query({ action, ...body })) as {
          visible: boolean;
          coat?: number;
          chase?: boolean;
          movable?: boolean;
          waylandFallback?: boolean;
          unsaved?: boolean;
        };
        if (ticket === seq.current) {
          setVisible(result.visible);
          setWaylandFallback(!!result.waylandFallback);
          setDesktopUnsaved(!!result.unsaved);
          if (typeof result.movable === 'boolean') setMovable(result.movable);
          if (
            (result.coat === 0 || result.coat === 1 || result.coat === 2) &&
            typeof result.chase === 'boolean' &&
            (result.coat !== prefs.current.coat || result.chase !== prefs.current.chase)
          ) {
            change({ coat: result.coat, chase: result.chase });
          }
          setError('');
          return result.visible;
        }
      } catch (e) {
        if (ticket === seq.current) setError(String(e));
      }
    },
    [query, change],
  );
  const desktop = {
    style,
    coat,
    size,
    follow,
    chase,
    quiet,
    alerts,
    mood,
    english,
    notices: counts,
  };
  const latest = useRef(desktop);
  latest.current = desktop;
  const [restored, setRestored] = useState(false);
  useEffect(() => {
    if (!localDesktop || pending || (restored && !visible)) return;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout>;
    let failures = 0;
    // Restore consults native intent even after a worker restart. Never replay "show".
    const check = async () => {
      const shown = await request('restore', latest.current);
      if (cancelled) return;
      if (shown !== undefined) {
        setRestored(true);
        if (!shown) return;
        failures = 0;
      } else {
        failures++;
      }
      timer = setTimeout(
        check,
        failures ? Math.min(15000, 500 * 2 ** Math.min(failures - 1, 5)) : interval,
      );
    };
    const interval = active ? 1250 : 5000;
    if (!restored) void check();
    else timer = setTimeout(check, interval);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [localDesktop, pending, restored, visible, active, request]);

  useEffect(() => {
    if (!localDesktop || !visible || pending) return;
    // Activity updates must never overwrite a choice made in the desktop menu.
    const timer = setTimeout(() => {
      void request('sync', { style, size, follow, quiet, alerts, mood, english, notices: counts });
    }, 90);
    return () => clearTimeout(timer);
  }, [
    counts,
    visible,
    localDesktop,
    pending,
    request,
    style,
    size,
    follow,
    quiet,
    alerts,
    mood,
    english,
  ]);

  function pick(next: number) {
    if (coat === next) return;
    change({ coat: next });
    if (localDesktop) void request('pick', { coat: next });
  }

  if (!active) return null;
  return (
    <Frame
      title={t('独立桌宠', 'Desktop Pet')}
      icon={<Cat size={19} />}
      extra={<Badge mood={mood} t={t} />}
    >
      <style>{petStyle}</style>
      <Playground
        lang={lang}
        cfg={cfg}
        counts={counts}
        connected={notices !== undefined}
        mood={mood}
        setSky={(sky) => change({ sky })}
        act={(action) => {
          if (localDesktop && visible && !pending) void request(action);
        }}
      />
      {localDesktop ? (
        <>
          <div className="line">
            <button
              className="primary"
              disabled={pending}
              onClick={async () => {
                setPending(true);
                if (visible) await request('hide');
                else await request('show', desktop);
                setPending(false);
              }}
            >
              <Monitor size={16} />
              {visible ? t('收回桌宠', 'Hide pet') : t('放到桌面', 'Show on desktop')}
            </button>
          </div>
          {visible && movable && chase && !quiet && waylandFallback && (
            <p className="hint pet-fallback" role="status">
              {t(
                '目前只能跟随 X11 窗口。请检查 GNOME 的 airoom Desktop Pet Pointer 扩展。首次安装后需注销系统再登录，才能在 airoom 等 Wayland 窗口中跟随。',
                'Following is limited to X11 windows. Check the airoom Desktop Pet Pointer extension in GNOME. After first installing it, sign out and back in to follow over Wayland windows such as airoom.',
              )}
            </p>
          )}
          <p className="hint">
            {t(
              '右键换猫或开启跟随。小猫会先观察，再走路、小跑、骑车或坐纸飞机。重启后自动恢复，收回后不再显示。',
              'Right-click to switch cats or follow the cursor. The cat watches, walks, trots, cycles or flies. Restores on restart until hidden.',
            )}
          </p>
        </>
      ) : (
        <p className="hint">
          {t(
            '在本机 Linux 版 airoom 中可以把小猫放到桌面。',
            'Open the local Linux app to show the cat on your desktop.',
          )}
        </p>
      )}
      {error && (
        <p role="alert" style={{ color: '#ffad9a', overflowWrap: 'anywhere' }}>
          {error}
        </p>
      )}
      <div className="detail pet-settings">
        <b>{t('画风', 'Style')}</b>
        <div className="line pet-styles">
          {[t('奶油软陶', 'Clay'), t('手绘贴纸', 'Sticker'), t('极简线稿', 'Line art')].map(
            (name, i) => (
              <button key={name} aria-pressed={style === i} onClick={() => change({ style: i })}>
                {name}
              </button>
            ),
          )}
        </div>
        <b>{t('切换猫咪', 'Switch cat')}</b>
        <div className="line pet-styles pet-cats">
          {['#f9a457', '#8fa4c6', '#f6dfcd'].map((color, i) => {
            const name = [t('橘子', 'Ginger'), t('蓝莓', 'Blueberry'), t('奶糖', 'Milk')][i];
            return (
              <button
                key={name}
                aria-pressed={coat === i}
                title={name}
                aria-label={name}
                onClick={() => pick(i)}
              >
                <span style={{ background: color }} />
                {name}
              </button>
            );
          })}
        </div>
        <label className="line">
          <b>{t('大小', 'Size')}</b>
          <input
            type="range"
            min="90"
            max="280"
            value={size}
            onChange={(e) => change({ size: e.currentTarget.valueAsNumber })}
          />
          <output>{size} px</output>
        </label>
        <div className="pet-options">
          <label>
            <input
              type="checkbox"
              checked={follow && !quiet}
              disabled={quiet}
              onChange={(e) => change({ follow: e.currentTarget.checked })}
            />
            {t('目光跟随', 'Track with eyes')}
          </label>
          {localDesktop && (
            <label>
              <input
                type="checkbox"
                checked={chase && !quiet && movable}
                disabled={quiet || !movable}
                onChange={(e) => {
                  const chase = e.currentTarget.checked;
                  change({ chase });
                  void request('chase', { chase });
                }}
              />
              {t('跟着鼠标走', 'Follow cursor')}
            </label>
          )}
          <label>
            <input
              type="checkbox"
              checked={alerts}
              onChange={(e) => change({ alerts: e.currentTarget.checked })}
            />
            {t('消息提醒', 'Alerts')}
          </label>
          <label>
            <input
              type="checkbox"
              checked={quiet}
              onChange={(e) => change({ quiet: e.currentTarget.checked })}
            />
            {t('减少动态', 'Reduce motion')}
          </label>
        </div>
        {!movable && (
          <p className="hint">
            {t(
              '当前桌面不支持移动跟随，请使用 X11 或 XWayland。',
              'Cursor following requires X11 or XWayland.',
            )}
          </p>
        )}
        {(unsaved || desktopUnsaved) && (
          <p role="alert">
            {t('无法保存设置，本次仍可使用。', 'Settings could not be saved for next time.')}
          </p>
        )}
      </div>
    </Frame>
  );
}
