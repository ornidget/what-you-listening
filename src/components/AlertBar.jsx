import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';

/** Alertas contextuais: só problemas que impedem a integração, agrupados, dispensáveis
 *  e atualizados sozinhos (some quando o problema deixa de existir). */
export default function AlertBar({ problems, onView }) {
  const { t } = useTranslation();
  const blocking = useMemo(() => (problems ?? []).filter((p) => p.severity === 'blocking'), [problems]);
  const [dismissed, setDismissed] = useState(() => new Set());

  // Problema resolvido e depois repetido deve voltar a avisar.
  useEffect(() => {
    const live = new Set(blocking.map((p) => `${p.appId}:${p.reason}`));
    setDismissed((cur) => new Set([...cur].filter((k) => live.has(k))));
  }, [blocking]);

  const visible = blocking.filter((p) => !dismissed.has(`${p.appId}:${p.reason}`));
  if (visible.length === 0) return null;

  return (
    <div className="alert-bar" role="status">
      <div className="alert-bar__text">
        <strong>{t('alerts.blockingTitle', { count: visible.length })}</strong>
        <span>
          {visible.map((p) => `${p.appName} (${t(p.confirmed ? 'alerts.confirmed' : 'alerts.probable')})`).join(' · ')}
        </span>
      </div>
      <div className="alert-bar__actions">
        <button type="button" className="btn btn--primary" onClick={onView}>{t('alerts.view')}</button>
        <button
          type="button"
          className="btn btn--ghost"
          onClick={() => setDismissed(new Set([...dismissed, ...visible.map((p) => `${p.appId}:${p.reason}`)]))}
        >
          {t('common.dismiss')}
        </button>
      </div>
    </div>
  );
}
