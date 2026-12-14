import { useTranslation } from 'react-i18next';

const TONES = { running: 'ok', starting: 'wait', error: 'error', stopped: 'off' };

export default function EndpointChip({ status }) {
  const { t } = useTranslation();
  if (!status) return null;
  const state = TONES[status.state] ? status.state : 'stopped';
  return (
    <span className={`status-chip status-chip--${TONES[state]}`}>
      <span className="status-chip__dot" />
      {t(`endpointChip.${state}`, { port: status.port })}
    </span>
  );
}
