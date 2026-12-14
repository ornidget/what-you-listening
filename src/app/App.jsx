import { useEffect, useState } from 'react';
import AlertBar from '../components/AlertBar.jsx';
import CompatibilityPage from '../features/compatibility/CompatibilityPage.jsx';
import { useCompatReport } from '../hooks/useBackend.js';
import { applyLanguage } from '../i18n/index.js';
import Sidebar from '../components/Sidebar.jsx';
import TitleBar from '../components/TitleBar.jsx';
import SourcesPage from '../features/sources/SourcesPage.jsx';
import NowPlayingPage from '../features/now-playing/NowPlayingPage.jsx';
import SettingsPage from '../features/settings/SettingsPage.jsx';
import EndpointPage from '../features/endpoint/EndpointPage.jsx';
import AboutPage from '../features/about/AboutPage.jsx';
import { applyTheme } from './theme.js';
import {
  appReady,
  getAppInfo,
  getAppSettings,
  saveAppSettings,
  setTrayLanguage,
} from '../services/tauri.js';

const PAGES = {
  'now-playing': NowPlayingPage,
  sources: SourcesPage,
  compatibility: CompatibilityPage,
  endpoint: EndpointPage,
  settings: SettingsPage,
  about: AboutPage,
};

export default function App() {
  const [page, setPage] = useState('now-playing');
  const [settings, setSettings] = useState(null);
  const [info, setInfo] = useState(null);
  const [bootError, setBootError] = useState(null);
  const compat = useCompatReport();

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [s, i] = await Promise.all([getAppSettings(), getAppInfo()]);
        if (cancelled) return;
        applyTheme(s.theme);
        setSettings(s);
        setInfo(i);
      } catch (err) {
        if (!cancelled) setBootError(String(err?.message ?? err));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  // Idioma: aplica a preferência (ou o idioma do sistema) e informa a bandeja.
  const languageSetting = settings?.language;
  useEffect(() => {
    if (!languageSetting) return;
    const effective = applyLanguage(languageSetting);
    setTrayLanguage(effective).catch(() => {});
  }, [languageSetting]);

  // Pede ao backend para mostrar a janela depois que o React aplicou o tema e
  // montou a tela. Não usar requestAnimationFrame aqui: o WebView não pinta
  // quadros enquanto a janela está oculta, então o callback nunca rodaria.
  const booted = settings !== null || bootError !== null;
  useEffect(() => {
    if (booted) appReady().catch(() => {});
  }, [booted]);

  async function updateSettings(next) {
    const previous = settings;
    setSettings(next);
    applyTheme(next.theme);
    try {
      const saved = await saveAppSettings(next);
      setSettings(saved);
      return null;
    } catch (err) {
      setSettings(previous);
      applyTheme(previous.theme);
      return String(err?.message ?? err);
    }
  }

  const Page = PAGES[page];

  return (
    <div className="window">
      <TitleBar />
      <div className="app-shell">
        <Sidebar current={page} onNavigate={setPage} problemCount={(compat?.problems ?? []).filter((p) => p.severity === 'blocking').length} />
        <main className="app-main">
          <AlertBar problems={compat?.problems} onView={() => setPage('compatibility')} />
          {bootError ? (
            <div className="alert alert--error">{bootError}</div>
          ) : (
            <Page settings={settings} info={info} onChangeSettings={updateSettings} onNavigate={setPage} />
          )}
        </main>
      </div>
    </div>
  );
}
