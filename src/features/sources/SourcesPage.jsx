import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useMediaState } from '../../hooks/useBackend.js';
import {
  addPriority, detectedApps, ignoreApp, movePriority, removePriority, unignoreApp, selectAuto, selectManual,
} from '../../app/selection.js';

export default function SourcesPage({ settings, onChangeSettings }) {
  const { t } = useTranslation();
  const media = useMediaState();
  const [error, setError] = useState(null);
  const [busy, setBusy] = useState(false);
  const [dragFrom, setDragFrom] = useState(null);

  if (!settings || !media) return null;
  const { selection } = settings;
  const sessions = media.sessions ?? [];
  const ignoredIds = new Set(selection.ignored.map((a) => a.id));
  const apps = detectedApps(sessions).filter((a) => !ignoredIds.has(a.id));
  const priorityIds = new Set(selection.priorities.map((a) => a.id));
  const unlisted = apps.filter((a) => !priorityIds.has(a.id));

  async function apply(next) {
    setBusy(true);
    setError(await onChangeSettings(next));
    setBusy(false);
  }

  return (
    <section className="page">
      <header className="page__header">
        <h1>{t('nav.sources')}</h1>
      </header>
      <p className="lead">
        {t('sources.intro')} <strong>{t(`reason.${media.selection.reason}`)}</strong>.
      </p>
      {error && <div className="alert alert--error">{error}</div>}

      <div className="panel">
        <div className="setting">
          <div className="setting__text">
            <h3>{t('sources.modeTitle')}</h3>
            <p>{t('sources.modeDesc')}</p>
          </div>
          <div className="segmented" role="radiogroup" aria-label={t('sources.modeTitle')}>
            {[['auto', t('sources.auto')], ['manual', t('sources.manual')]].map(([value, label]) => (
              <button
                key={value}
                type="button"
                role="radio"
                aria-checked={selection.mode === value}
                className={`segmented__option${selection.mode === value ? ' is-selected' : ''}`}
                disabled={busy}
                onClick={() => {
                  if (value === 'auto') apply(selectAuto(settings));
                  else apply({ ...settings, selection: { ...selection, mode: 'manual', manualApp: selection.manualApp ?? apps[0]?.id ?? null } });
                }}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="panel">
        <div className="panel__title">
          <h3>{t('sources.detected')}</h3>
          <span className="muted">{sessions.length}</span>
        </div>
        {sessions.length === 0 ? (
          <p className="muted pad">{t('sources.noneDetected')}</p>
        ) : (
          <ul className="rows">
            {sessions.map((s) => {
              const isIgnored = ignoredIds.has(s.appId);
              return (
                <li key={s.id} className={`row${isIgnored ? ' is-ignored' : ''}`}>
                  <span className={`other-source__dot other-source__dot--${s.status}`} aria-hidden="true" />
                  <div className="row__main">
                    <strong>{s.playerName}</strong>
                    <span className="muted">
                      {t(`status.${s.status}`)}
                      {s.title ? ` · ${s.title}` : ''}
                    </span>
                  </div>
                  {s.selected && <span className="tag">{t('sources.inUse')}</span>}
                  {isIgnored && <span className="tag tag--muted">{t('sources.ignoredTag')}</span>}
                  <div className="row__actions">
                    {!isIgnored && !s.selected && (
                      <button type="button" className="btn btn--ghost" disabled={busy} onClick={() => apply(selectManual(settings, s.appId))}>{t('sources.use')}</button>
                    )}
                    {!isIgnored && (
                      <button type="button" className="btn btn--ghost" disabled={busy}
                        onClick={() => apply(ignoreApp(settings, { id: s.appId, name: s.playerName }))}>{t('sources.ignore')}</button>
                    )}
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </div>

      <div className="panel">
        <div className="panel__title">
          <h3>{t('sources.prioritiesTitle')}</h3>
        </div>
        <p className="muted pad">
          {t('sources.prioritiesDesc')}
        </p>
        {selection.priorities.length > 0 && (
          <ul className="rows" onDragOver={(e) => e.preventDefault()}>
            {selection.priorities.map((app, i) => (
              <li
                key={app.id}
                className={`row row--drag${dragFrom === i ? ' is-dragging' : ''}`}
                draggable={!busy}
                onDragStart={() => setDragFrom(i)}
                onDragEnd={() => setDragFrom(null)}
                onDragOver={(e) => e.preventDefault()}
                onDrop={() => {
                  if (dragFrom != null) apply(movePriority(settings, dragFrom, i));
                  setDragFrom(null);
                }}
              >
                <span className="grip" aria-hidden="true">⋮⋮</span>
                <span className="rank">{i + 1}</span>
                <div className="row__main"><strong>{app.name}</strong></div>
                <div className="row__actions">
                  <button type="button" className="btn btn--ghost" aria-label={t('sources.moveUp', { name: app.name })} disabled={busy || i === 0}
                    onClick={() => apply(movePriority(settings, i, i - 1))}>↑</button>
                  <button type="button" className="btn btn--ghost" aria-label={t('sources.moveDown', { name: app.name })} disabled={busy || i === selection.priorities.length - 1}
                    onClick={() => apply(movePriority(settings, i, i + 1))}>↓</button>
                  <button type="button" className="btn btn--ghost" aria-label={t('sources.removePriority', { name: app.name })} disabled={busy}
                    onClick={() => apply(removePriority(settings, app.id))}>×</button>
                </div>
              </li>
            ))}
          </ul>
        )}
        {unlisted.length > 0 && (
          <div className="pad">
            <span className="muted">{t('sources.addToPriorities')} </span>
            <span className="chips chips--inline">
              {unlisted.map((a) => (
                <button key={a.id} type="button" className="chip chip--button" disabled={busy} onClick={() => apply(addPriority(settings, a))}>
                  + {a.name}
                </button>
              ))}
            </span>
          </div>
        )}
        {selection.priorities.length === 0 && unlisted.length === 0 && (
          <p className="muted pad">{t('sources.emptyPriorities')}</p>
        )}
      </div>

      {selection.mode === 'manual' && (
        <div className="panel">
          <div className="setting">
            <div className="setting__text">
              <h3>{t('sources.pinnedTitle')}</h3>
              <p>{t('sources.pinnedDesc')}</p>
            </div>
            <select
              className="input"
              aria-label={t('sources.pinnedTitle')}
              value={selection.manualApp ?? ''}
              disabled={busy}
              onChange={(e) => apply(selectManual(settings, e.target.value))}
            >
              {selection.manualApp && !apps.some((a) => a.id === selection.manualApp) && (
                <option value={selection.manualApp}>{t('sources.notOpen', { name: selection.manualApp })}</option>
              )}
              {apps.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
            </select>
          </div>
        </div>
      )}

      <div className="panel">
        <div className="panel__title">
          <h3>{t('sources.ignoredTitle')}</h3>
        </div>
        {selection.ignored.length === 0 ? (
          <p className="muted pad">{t('sources.ignoredEmpty')}</p>
        ) : (
          <ul className="chips pad">
            {selection.ignored.map((a) => (
              <li key={a.id} className="chip">
                {a.name}
                <button type="button" aria-label={t('sources.stopIgnoring', { name: a.name })} disabled={busy} onClick={() => apply(unignoreApp(settings, a.id))}>×</button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
