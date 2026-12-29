import { useCallback, useEffect, useRef, useState } from 'react';
import { Cat, Monitor } from 'lucide-react';
import type { Mood } from './roomies/art';
import { Badge, Frame, translate } from './roomies/panel';
import { Playground } from './roomies/kitten';
import { petStyle } from './roomies/petStyle';
import { preferenceKey, readPreferences, type Preferences } from './roomies/preferences';

type Props = {
  lang: string;
  query: (params: object) => Promise<unknown>;
  active?: boolean;
  localDesktop?: boolean;
  mood?: Mood;
};

export function Panel({ lang, query, active = true, localDesktop = false, mood = 'idle' }: Props) {
  const t = translate(lang);
  const [cfg, setCfg] = useState(readPreferences);
  const [unsaved, setUnsaved] = useState(false);
  const [visible, setVisible] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const seq = useRef(0);
  const { style, coat, size, follow, quiet, alerts } = cfg;
  const english = !lang.startsWith('zh');
  function change(patch: Partial<Preferences>) {
    const next = { ...cfg, ...patch };
    setCfg(next);
    try {
      localStorage.setItem(preferenceKey, JSON.stringify(next));
      setUnsaved(false);
    } catch {
      setUnsaved(true);
    }
  }
  const request = useCallback(
    async (action: string, body: object = {}) => {
      const ticket = ++seq.current;
      try {
        const result = (await query({ action, ...body })) as { visible: boolean };
        if (ticket === seq.current) {
          setVisible(result.visible);
          setError('');
        }
      } catch (e) {
        if (ticket === seq.current) setError(String(e));
      }
    },
    [query],
  );
  useEffect(() => {
    if (localDesktop && active) void request('status');
  }, [active, localDesktop, request]);
  useEffect(() => {
    if (!localDesktop || !active || pending || !visible) return;
    const timer = setInterval(() => {
      if (!document.hidden) void request('status');
    }, 3000);
    return () => clearInterval(timer);
  }, [active, localDesktop, visible, pending, request]);
  useEffect(() => {
    if (!localDesktop || !visible || pending) return;
    // Coalesce slider input before crossing the plugin process boundary.
    const timer = setTimeout(() => {
      void request('update', { style, coat, size, follow, quiet, alerts, mood, english });
    }, 90);
    return () => clearTimeout(timer);
  }, [
    visible,
    localDesktop,
    pending,
    request,
    style,
    coat,
    size,
    follow,
    quiet,
    alerts,
    mood,
    english,
  ]);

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
        mood={mood}
        toggleBackground={() => change({ dark: !cfg.dark })}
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
                else
                  await request('show', {
                    style,
                    coat,
                    size,
                    follow,
                    quiet,
                    alerts,
                    mood,
                    english,
                  });
                setPending(false);
              }}
            >
              <Monitor size={16} />
              {visible ? t('收回桌宠', 'Hide pet') : t('放到桌面', 'Show on desktop')}
            </button>
          </div>
          <p className="hint">
            {t(
              '桌面上左键摸头或拖动，右键玩耍或收回。',
              'Click to pat, drag to move. Right-click to play or hide.',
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
        <div className="line swatches">
          <b style={{ marginRight: 'auto' }}>{t('毛色', 'Coat')}</b>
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
            {t('目光跟随', 'Follow pointer')}
          </label>
          <label>
            <input
              type="checkbox"
              checked={alerts}
              onChange={(e) => change({ alerts: e.currentTarget.checked })}
            />
            {t('审批标记', 'Approval marker')}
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
  );
}
