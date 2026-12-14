import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import StatusBadge from '../../components/StatusBadge.jsx';
import { copyText } from '../../app/format.js';
import { useCompatReport } from '../../hooks/useBackend.js';
import { openDocsLink, runCompatCheck } from '../../services/tauri.js';

const CAPS = [
  ['title', 'compat.capTitle'],
  ['artist', 'compat.capArtist'],
  ['album', 'compat.capAlbum'],
  ['cover', 'compat.capCover'],
  ['position', 'compat.capPosition'],
  ['duration', 'compat.capDuration'],
  ['trackId', 'compat.capTrackId'],
];

function Details({ app }) {
  const { t } = useTranslation();
  const [linkNote, setLinkNote] = useState(false);

  async function openLink(url) {
    try {
      await openDocsLink(url);
    } catch {
      // Sem navegador disponível: mostra o endereço para copiar.
      await copyText(url);
      setLinkNote(true);
    }
  }

  return (
    <div className="compat-details">
      <p className="compat-details__reason">{t(`compat.reason.${app.reason}`)}</p>

      <h4>{t('compat.whatWasObserved')}</h4>
      <ul className="compat-list">
        {app.evidence.map((e, i) => (
          <li key={`${e.kind}-${i}`}>
            <span className={`tag${e.confirmed ? '' : ' tag--muted'}`}>{e.confirmed ? t('compat.confirmed') : t('compat.hypothesis')}</span>{' '}
            {t(`compat.evidence.${e.kind}`, { detail: e.kind === 'documented' ? t(`compat.method.${e.detail}`, { defaultValue: e.detail ?? '' }) : (e.detail ?? '') })}
          </li>
        ))}
      </ul>

      {app.requirements.length > 0 && (
        <>
          <h4>{t('compat.requirements')}</h4>
          <ul className="compat-list">
            {app.requirements.map((r) => (
              <li key={r.name}>
                {t(`compat.req.${r.kind}`)}: <strong>{r.name}</strong> —{' '}
                {r.satisfied == null ? t('compat.reqUnknown') : r.satisfied ? t('compat.reqFound') : t('compat.reqNotFound')}
              </li>
            ))}
          </ul>
        </>
      )}

      {app.steps.length > 0 && (
        <>
          <h4>{t('compat.nextSteps')}</h4>
          <ol className="compat-list">
            {app.steps.map((s) => <li key={s}>{t(`compat.step.${s}`)}</li>)}
          </ol>
        </>
      )}

      {app.docsUrl && (
        <p>
          <button type="button" className="link" onClick={() => openLink(app.docsUrl)}>{t('compat.docs')}</button>{' '}
          <code>{app.docsUrl}</code>
          {linkNote && <span className="muted"> — {t('compat.docsHint', { url: app.docsUrl })}</span>}
        </p>
      )}

      {app.observed && (
        <>
          <h4>{t('compat.observedCaps')}</h4>
          <ul className="caps">
            {CAPS.map(([key, label]) => (
              <li key={key} className={app.observed[key] ? 'is-on' : 'is-off'}>
                <span aria-hidden="true">{app.observed[key] ? '✓' : '–'}</span> {t(label)}: {app.observed[key] ? t('compat.yes') : t('compat.no')}
              </li>
            ))}
          </ul>
        </>
      )}

      {app.limitations.length > 0 && (
        <>
          <h4>{t('compat.limitations')}</h4>
          <ul className="compat-list">
            {app.limitations.map((l) => <li key={l}>{t(`compat.limit.${l}`)}</li>)}
          </ul>
        </>
      )}
    </div>
  );
}

function AppRow({ app, open, onToggle }) {
  const { t } = useTranslation();
  return (
    <li className={`compat-app${open ? ' is-open' : ''}`}>
      <div className="compat-app__head">
        <div className="compat-app__name">
          <strong>{app.name}</strong>
          <span className="muted">
            {app.running ? t('compat.running') : t('compat.notRunning')}
            {' · '}
            {app.method ? t(`compat.method.${app.method}`) : t('compat.method.none')}
            {app.level ? ` · ${t('compat.level', { n: app.level })}` : ''}
          </span>
        </div>
        <StatusBadge status={app.status} />
        <button type="button" className="btn btn--ghost" aria-expanded={open} onClick={onToggle}>
          {open ? t('compat.hideDetails') : t('compat.details')}
        </button>
      </div>
      {open && <Details app={app} />}
    </li>
  );
}

export default function CompatibilityPage() {
  const { t, i18n } = useTranslation();
  const report = useCompatReport();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(null);
  const [open, setOpen] = useState(() => new Set());

  async function check() {
    setBusy(true);
    setError(null);
    try {
      await runCompatCheck(); // o resultado chega também pelo evento `compat-report`
    } catch (err) {
      setError(String(err?.message ?? err));
    }
    setBusy(false);
  }

  // Ao abrir a tela e a cada 30 s enquanto ela está aberta (sem polling em segundo plano).
  useEffect(() => {
    check();
    const id = setInterval(check, 30000);
    return () => clearInterval(id);
  }, []);

  // Apps com problema já começam abertos.
  useEffect(() => {
    if (!report) return;
    setOpen((cur) => {
      const next = new Set(cur);
      for (const p of report.problems) next.add(p.appId);
      return next;
    });
  }, [report]);

  if (!report) return null;
  const known = report.apps.filter((a) => a.known);
  const others = report.apps.filter((a) => !a.known);
  const toggle = (id) => setOpen((cur) => {
    const next = new Set(cur);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    return next;
  });
  const time = new Date(report.checkedAt).toLocaleTimeString(i18n.language);
  const os = t(`compat.os.${report.os}`, { defaultValue: report.os });

  return (
    <section className="page page--wide">
      <header className="page__header">
        <h1>{t('nav.compatibility')}</h1>
        <div className="page__actions">
          <span className="muted">{t('compat.checkedAt', { time })}</span>
          <button type="button" className="btn btn--primary" disabled={busy} onClick={check}>
            {busy ? t('compat.checking') : t('compat.recheck')}
          </button>
        </div>
      </header>
      <p className="lead">{t('compat.lead')}</p>
      <p className="muted">{t('compat.noInstall')}</p>
      {error && <div className="alert alert--error">{error}</div>}

      {report.apps.length === 0 && <p className="muted">{t('compat.empty')}</p>}

      {known.length > 0 && (
        <div className="panel">
          <div className="panel__title"><h3>{t('compat.knownPlayers', { os })}</h3></div>
          <ul className="compat-apps">
            {known.map((a) => <AppRow key={a.id} app={a} open={open.has(a.id)} onToggle={() => toggle(a.id)} />)}
          </ul>
        </div>
      )}

      {others.length > 0 && (
        <div className="panel">
          <div className="panel__title"><h3>{t('compat.otherApps')}</h3></div>
          <ul className="compat-apps">
            {others.map((a) => <AppRow key={a.id} app={a} open={open.has(a.id)} onToggle={() => toggle(a.id)} />)}
          </ul>
        </div>
      )}

      {report.discoveryLimits.length > 0 && (
        <div className="panel">
          <div className="panel__title"><h3>{t('compat.discoveryLimits')}</h3></div>
          <ul className="compat-list pad">
            {report.discoveryLimits.map((l) => <li key={l}>{t(`compat.limit.${l}`)}</li>)}
          </ul>
        </div>
      )}
    </section>
  );
}
