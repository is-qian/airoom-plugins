import type { PanelProps, WorkspaceExtension } from '@airoom/sdk/workspace';
export function workspaceExtension(lang: string): WorkspaceExtension {
  const zh = lang.startsWith('zh');
  return {
    title: zh ? '独立桌宠' : 'Desktop Pet',
    description: zh
      ? '右键桌面上的小猫，调整外观、互动和消息提醒。'
      : 'Right-click the desktop cat for appearance, interactions and alerts.',
    Icon: Cat,
    resident: true,
    sidebar: false,
    workIntervalMs: 15000,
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
  return (
    <Pet
      lang={props.lang}
      query={props.query}
      active={props.active}
      localDesktop={props.localDesktop}
      {...state}
    />
  );
}

function Pet(props: Props) {
  if (props.localDesktop) return <Desktop {...props} />;
  return props.active ? <RemotePreview {...props} /> : null;
}

function Desktop({ lang, query, active = true, notices, mood = 'idle' }: Props) {
  const t = translate(lang);
  const [legacy] = useState(readPreferences);
  const [status, setStatus] = useState<{
    visible: boolean;
    unsaved?: boolean;
    waylandFallback?: boolean;
    movable?: boolean;
  }>();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const seq = useRef(0);
  const desktop = useMemo(
    () => ({
      ...legacy,
      mood,
      english: !lang.startsWith('zh'),
      notices: countsFor(notices, mood === 'waiting', true),
    }),
    [legacy, mood, lang, notices],
  );
  const latest = useRef(desktop);
  latest.current = desktop;
  const request = useCallback(
    async (action: string) => {
      const ticket = ++seq.current;
      try {
        const result = (await query({ action, ...latest.current })) as NonNullable<typeof status>;
        if (ticket !== seq.current) return;
        setStatus(result);
        setError('');
        return result.visible;
      } catch (e) {
        if (ticket === seq.current) setError(String(e));
      }
    },
    [query],
  );

  const visible = status?.visible;
  useEffect(() => {
    if (pending || visible === false) return;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout>;
    let failures = 0;
    const check = async () => {
      const shown = await request('restore');
      if (cancelled || shown === false) return;
      failures = shown === undefined ? failures + 1 : 0;
      timer = setTimeout(
        check,
        failures ? Math.min(15000, 500 * 2 ** Math.min(failures - 1, 5)) : active ? 1250 : 5000,
      );
    };
    void check();
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [pending, visible, active, request]);

  useEffect(() => {
    if (!visible || pending) return;
    const timer = setTimeout(() => void request('sync'), 90);
    return () => clearTimeout(timer);
  }, [visible, pending, request, desktop]);

  if (!active) return null;
  return (
    <div style={{ marginBottom: 10 }}>
      <button
        type="button"
        disabled={pending || (!status && !error)}
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 6,
          padding: '6px 10px',
          borderRadius: 7,
          background: '#234747',
          color: '#a7f3df',
          cursor: pending ? 'wait' : 'pointer',
        }}
        onClick={async () => {
          setPending(true);
          await request(visible ? 'hide' : 'show');
          setPending(false);
        }}
      >
        <Monitor size={15} />
        {visible ? t('收回桌宠', 'Hide pet') : t('放到桌面', 'Show on desktop')}
      </button>
      {status?.waylandFallback && (
        <p role="status">
          {t(
            '目前仅跟随 X11 窗口，请检查 GNOME 的 airoom Desktop Pet Pointer 扩展。',
            'Following is limited to X11. Check the airoom Desktop Pet Pointer extension in GNOME.',
          )}
        </p>
      )}
      {status?.movable === false && (
        <p>{t('移动跟随需要 X11 或 XWayland。', 'Following requires X11 or XWayland.')}</p>
      )}
      {status?.unsaved && (
        <p role="alert">
          {t('无法保存设置，本次仍可使用。', 'Settings could not be saved for next time.')}
        </p>
      )}
      {error && (
        <p role="alert" style={{ overflowWrap: 'anywhere' }}>
          {error}
        </p>
      )}
    </div>
  );
}

function RemotePreview({ lang, mood = 'idle', notices }: Props) {
  const t = translate(lang);
  const [open, setOpen] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  const [cfg, setCfg] = useState(readPreferences);
  const prefs = useRef(cfg);
  const [unsaved, setUnsaved] = useState(false);
  const { style, coat, size, follow, quiet, alerts } = cfg;
  const counts = useMemo(
    () => countsFor(notices, mood === 'waiting', alerts),
    [notices, mood, alerts],
  );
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
  return (
    <>
      <button
        type="button"
        style={{ color: '#89e5ca', cursor: 'pointer', marginBottom: 10 }}
        onClick={() => {
          setOpen(true);
          dialog.current?.showModal();
        }}
      >
        {t('打开桌宠预览', 'Open pet preview')}
      </button>
      <dialog
        ref={dialog}
        onClose={() => setOpen(false)}
        style={{
          margin: 'auto',
          width: 420,
          maxWidth: '94vw',
          borderRadius: 12,
          background: '#131528',
          color: 'white',
        }}
      >
        <form method="dialog" style={{ float: 'right' }}>
          <button style={{ padding: 12, cursor: 'pointer' }}>{t('关闭', 'Close')}</button>
        </form>
        {open && (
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
              act={() => {}}
            />
            <div className="detail pet-settings">
              <b>{t('画风', 'Style')}</b>
              <div className="line pet-styles">
                {[t('奶油软陶', 'Clay'), t('手绘贴纸', 'Sticker'), t('极简线稿', 'Line art')].map(
                  (name, i) => (
                    <button
                      key={name}
                      aria-pressed={style === i}
                      onClick={() => change({ style: i })}
                    >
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
                      onClick={() => change({ coat: i })}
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
              {unsaved && (
                <p role="alert">
                  {t('无法保存设置，本次仍可使用。', 'Settings could not be saved for next time.')}
                </p>
              )}
            </div>
          </Frame>
        )}
      </dialog>
    </>
  );
}
