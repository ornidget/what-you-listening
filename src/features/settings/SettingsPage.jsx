import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { THEMES } from '../../app/theme.js';
import { copyText } from '../../app/format.js';
import { LANGUAGES } from '../../i18n/index.js';
import { getDiagnostics } from '../../services/tauri.js';

export default function SettingsPage({ settings, onChangeSettings }) {
  const { t } = useTranslation();
  const [error, setError] = useState(null);
  const [saving, setSaving] = useState(false);
  const [diag, setDiag] = useState('idle'); // idle | busy | copied | error

  async function save(next) {
    setSaving(true);
    setError(await onChangeSettings(next));
    setSaving(false);
  }

  async function copyDiagnostics() {
    setDiag('busy');
    try {
      const report = await getDiagnostics();
      const ok = await copyText(JSON.stringify(report, null, 2));
      setDiag(ok ? 'copied' : 'error');
      if (ok) setTimeout(() => setDiag('idle'), 2000);
    } catch (err) {
      setError(String(err?.message ?? err));
      setDiag('error');
    }
  }

  return (
    <section className="page">
      <header className="page__header">
        <h1>{t('nav.settings')}</h1>
      </header>

      <div className="panel">
        <div className="setting">
          <div className="setting__text">
            <h3>{t('settings.themeTitle')}</h3>
            <p>{t('settings.themeDesc')}</p>
          </div>
          <div className="segmented" role="radiogroup" aria-label={t('settings.themeTitle')}>
            {THEMES.map((th) => (
              <button
                key={th.value}
                type="button"
                role="radio"
                aria-checked={settings?.theme === th.value}
                className={`segmented__option${settings?.theme === th.value ? ' is-selected' : ''}`}
                disabled={!settings || saving}
                onClick={() => settings && th.value !== settings.theme && save({ ...settings, theme: th.value })}
              >
                {t(th.labelKey)}
              </button>
            ))}
          </div>
        </div>

        <div className="setting">
          <div className="setting__text">
            <h3>{t('settings.languageTitle')}</h3>
            <p>{t('settings.languageDesc')}</p>
          </div>
          <select
            className="input"
            aria-label={t('settings.languageTitle')}
            value={settings?.language ?? 'auto'}
            disabled={!settings || saving}
            onChange={(e) => save({ ...settings, language: e.target.value })}
          >
            <option value="auto">{t('lang.auto')}</option>
            {LANGUAGES.map((code) => (
              <option key={code} value={code}>{t(`lang.${code}`)}</option>
            ))}
          </select>
        </div>

        <div className="setting">
          <div className="setting__text">
            <h3>{t('settings.startTitle')}</h3>
            <p>{t('settings.startDesc')}</p>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              checked={Boolean(settings?.startWithSystem)}
              disabled={!settings || saving}
              onChange={(e) => save({ ...settings, startWithSystem: e.target.checked })}
            />
            <span className="switch__track" aria-hidden="true" />
            <span className="sr-only">{t('settings.startTitle')}</span>
          </label>
        </div>

        <div className="setting">
          <div className="setting__text">
            <h3>{t('settings.diagTitle')}</h3>
            <p>{t('settings.diagDesc')}</p>
          </div>
          <button type="button" className="btn" disabled={diag === 'busy'} onClick={copyDiagnostics}>
            {diag === 'copied' ? t('settings.diagCopied') : t('settings.diagCopy')}
          </button>
        </div>
        {error && <div className="alert alert--error">{error}</div>}
      </div>
    </section>
  );
}
