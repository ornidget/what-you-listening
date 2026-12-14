import { useEffect, useState } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import EndpointChip from '../../components/EndpointChip.jsx';
import { copyText, sinceText } from '../../app/format.js';
import { useServerStatus, useTicker } from '../../hooks/useBackend.js';
import { openEndpoint, restartServer } from '../../services/tauri.js';

function UrlRow({ label, url, target }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  async function copy() {
    if (await copyText(url)) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    }
  }
  return (
    <div className="url-row">
      <span className="url-row__label">{label}</span>
      <code className="url-row__url">{url}</code>
      <div className="url-row__actions">
        <button type="button" className="btn btn--ghost" onClick={copy}>{copied ? t('common.copied') : t('common.copy')}</button>
        {target && (
          <button type="button" className="btn btn--ghost" onClick={() => openEndpoint(target).catch(() => {})}>
            {t('common.open')}
          </button>
        )}
      </div>
    </div>
  );
}

/** Quem está conectado, com o que o próprio cliente informou (nada é inventado). */
function Clients({ connections }) {
  const { t } = useTranslation();
  const now = useTicker(connections.length > 0, 1000);
  if (connections.length === 0) return <p className="muted pad">{t('endpoint.noClients')}</p>;
  return (
    <div className="table-wrap">
      <table className="table">
        <thead>
          <tr><th>{t('endpoint.colClient')}</th><th>{t('endpoint.colOrigin')}</th><th>{t('endpoint.colAddress')}</th><th>{t('endpoint.colSince')}</th></tr>
        </thead>
        <tbody>
          {connections.map((c) => (
            <tr key={c.id} title={c.userAgent ?? undefined}>
              <td>{c.client ?? t('common.unknown')}</td>
              <td>{c.origin ?? t('endpoint.originUnavailable')}</td>
              <td>{c.remoteAddr ?? '—'}</td>
              <td>{sinceText(t, c.connectedAt, now)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export default function EndpointPage({ settings, onChangeSettings }) {
  const { t } = useTranslation();
  const status = useServerStatus();
  const [port, setPort] = useState('');
  const [origin, setOrigin] = useState('');
  const [error, setError] = useState(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (settings) setPort(String(settings.endpoint.port));
  }, [settings]);

  if (!status || !settings) return null;
  const base = status.baseUrl;
  const origins = settings.endpoint.allowedOrigins;

  async function saveEndpoint(endpoint) {
    setBusy(true);
    setError(await onChangeSettings({ ...settings, endpoint: { ...settings.endpoint, ...endpoint } }));
    setBusy(false);
  }

  async function restart() {
    setBusy(true);
    await restartServer().catch((e) => setError(String(e)));
    setBusy(false);
  }

  const portValue = Number(port);
  const portValid = Number.isInteger(portValue) && portValue >= 1024 && portValue <= 65535;

  return (
    <section className="page">
      <header className="page__header">
        <h1>{t('nav.endpoint')}</h1>
        <EndpointChip status={status} />
      </header>

      <p className="lead">
        {t('endpoint.lead')}
      </p>

      {status.state === 'error' && status.error && (
        <div className="alert alert--error">
          {t(`endpoint.err.${['port_in_use', 'permission_denied'].includes(status.error.kind) ? status.error.kind : 'other'}`, { port: status.port })}
        </div>
      )}

      <div className="panel">
        <UrlRow label={t('endpoint.rowPlaying')} url={`${base}/api/v1/playing`} target="playing" />
        <UrlRow label={t('endpoint.rowStatus')} url={`${base}/api/v1/status`} target="status" />
        <UrlRow label={t('endpoint.rowHealth')} url={`${base}/api/v1/health`} target="health" />
        <UrlRow label={t('endpoint.rowCover')} url={`${base}/covers/current`} target="cover" />
        <UrlRow label={t('endpoint.rowSocket')} url={base} />
        <p className="muted pad">
          <Trans
            i18nKey="endpoint.socketHint"
            values={{ code: `io("${base}")`, event: 'state-update' }}
            components={{ code: <code />, event: <code /> }}
            shouldUnescape
          />
        </p>
      </div>

      <div className="panel">
        <div className="setting">
          <div className="setting__text">
            <h3>{t('endpoint.clientsTitle')}</h3>
            <p>{t('endpoint.clientsDesc')}</p>
          </div>
          <span className="big-number">{status.clients}</span>
        </div>
        <Clients connections={status.connections} />
        <div className="setting">
          <div className="setting__text">
            <h3>{t('endpoint.restartTitle')}</h3>
            <p>{t('endpoint.restartDesc')}</p>
          </div>
          <button type="button" className="btn" disabled={busy} onClick={restart}>{t('common.restart')}</button>
        </div>
      </div>

      <div className="panel">
        <div className="setting">
          <div className="setting__text">
            <h3>{t('endpoint.portTitle')}</h3>
            <p>{t('endpoint.portDesc')}</p>
          </div>
          <div className="inline-form">
            <input
              className="input input--port"
              type="number"
              min="1024"
              max="65535"
              value={port}
              onChange={(e) => setPort(e.target.value)}
              aria-label={t('endpoint.portAria')}
            />
            <button
              type="button"
              className="btn btn--primary"
              disabled={busy || !portValid || portValue === settings.endpoint.port}
              onClick={() => saveEndpoint({ port: portValue })}
            >
              {t('common.save')}
            </button>
          </div>
        </div>

        <div className="setting setting--column">
          <div className="setting__text">
            <h3>{t('endpoint.sitesTitle')}</h3>
            <p>
              {t('endpoint.sitesDesc')}
            </p>
          </div>
          {origins.length > 0 && (
            <ul className="chips">
              {origins.map((o) => (
                <li key={o} className="chip">
                  {o}
                  <button
                    type="button"
                    aria-label={t('endpoint.removeSite', { name: o })}
                    disabled={busy}
                    onClick={() => saveEndpoint({ allowedOrigins: origins.filter((x) => x !== o) })}
                  >
                    ×
                  </button>
                </li>
              ))}
            </ul>
          )}
          <div className="inline-form">
            <input
              className="input"
              type="url"
              placeholder="https://"
              value={origin}
              onChange={(e) => setOrigin(e.target.value)}
              aria-label={t('endpoint.siteAria')}
            />
            <button
              type="button"
              className="btn"
              disabled={busy || !/^https?:\/\/[^/]+\/?$/i.test(origin.trim())}
              onClick={async () => {
                await saveEndpoint({ allowedOrigins: [...origins, origin.trim()] });
                setOrigin('');
              }}
            >
              {t('common.add')}
            </button>
          </div>
        </div>
        {error && <div className="alert alert--error">{error}</div>}
      </div>
    </section>
  );
}
