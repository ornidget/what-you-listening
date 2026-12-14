import { useTranslation } from 'react-i18next';

// Cada estado tem ícone + texto + cor: a cor nunca é o único sinal.
const STATUS = {
  supported: { icon: '✓', tone: 'ok' },
  supported_with_configuration: { icon: '⚙', tone: 'wait' },
  missing_dependency: { icon: '!', tone: 'error' },
  missing_plugin: { icon: '!', tone: 'error' },
  permission_required: { icon: '🔒', tone: 'warn' },
  partial_support: { icon: '◐', tone: 'warn' },
  experimental: { icon: '⚗', tone: 'wait' },
  not_supported: { icon: '✕', tone: 'error' },
  not_tested: { icon: '?', tone: 'off' },
};

export default function StatusBadge({ status }) {
  const { t } = useTranslation();
  const info = STATUS[status] ?? STATUS.not_tested;
  const label = t(`compat.status.${status}`);
  return (
    <span className={`status-chip status-chip--${info.tone}`} title={t('compat.statusIcon', { status: label })}>
      <span className="status-chip__icon" aria-hidden="true">{info.icon}</span>
      {label}
    </span>
  );
}
