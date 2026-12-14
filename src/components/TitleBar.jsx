import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useTranslation } from 'react-i18next';
import mascot from '../assets/ornidget-mascot.png';
import { runningInTauri } from '../services/tauri.js';

const ICONS = {
  min: <path d="M2 6h8" />,
  max: <rect x="2.5" y="2.5" width="7" height="7" rx="1" />,
  restore: <path d="M4 2.5h5.5V8M2.5 4h5.5v5.5H2.5z" />,
  close: <path d="M2.5 2.5l7 7m0-7l-7 7" />,
};

function Glyph({ name }) {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.2"
      strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {ICONS[name]}
    </svg>
  );
}

export default function TitleBar() {
  const { t } = useTranslation();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!runningInTauri) return undefined;
    const win = getCurrentWindow();
    let alive = true;
    const sync = () => win.isMaximized().then((m) => alive && setMaximized(m)).catch(() => {});
    sync();
    const stop = win.onResized(sync);
    return () => {
      alive = false;
      stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  const act = (fn) => () => runningInTauri && fn(getCurrentWindow()).catch(() => {});

  return (
    <header className="titlebar" data-tauri-drag-region>
      <img className="titlebar__icon" src={mascot} alt="" width="20" height="20" draggable="false" />
      <span className="titlebar__name">Ornidget</span>
      <span className="titlebar__slogan">What you listening?</span>
      <span className="beta-badge">{t('titlebar.beta')}</span>
      <div className="titlebar__controls">
        <button type="button" className="tb-btn" aria-label={t('titlebar.minimize')} title={t('titlebar.minimize')} onClick={act((w) => w.minimize())}>
          <Glyph name="min" />
        </button>
        <button type="button" className="tb-btn" aria-label={maximized ? t('titlebar.restore') : t('titlebar.maximize')}
          title={maximized ? t('titlebar.restore') : t('titlebar.maximize')} onClick={act((w) => w.toggleMaximize())}>
          <Glyph name={maximized ? 'restore' : 'max'} />
        </button>
        <button type="button" className="tb-btn tb-btn--close" aria-label={t('titlebar.close')}
          title={t('titlebar.close')} onClick={act((w) => w.close())}>
          <Glyph name="close" />
        </button>
      </div>
    </header>
  );
}
