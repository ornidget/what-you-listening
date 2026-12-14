import { useTranslation } from 'react-i18next';
import Icon from './Icon.jsx';

const ITEMS = [
  { id: 'now-playing', labelKey: 'nav.nowPlaying', icon: 'music' },
  { id: 'sources', labelKey: 'nav.sources', icon: 'sources' },
  { id: 'compatibility', labelKey: 'nav.compatibility', icon: 'compat' },
  { id: 'endpoint', labelKey: 'nav.endpoint', icon: 'endpoint' },
  { id: 'settings', labelKey: 'nav.settings', icon: 'settings' },
  { id: 'about', labelKey: 'nav.about', icon: 'info' },
];

export default function Sidebar({ current, onNavigate, problemCount = 0 }) {
  const { t } = useTranslation();
  return (
    <aside className="sidebar">
      <nav className="nav" aria-label={t('nav.label')}>
        {ITEMS.map((item) => (
          <button
            key={item.id}
            type="button"
            className={`nav__item${current === item.id ? ' is-active' : ''}`}
            aria-current={current === item.id ? 'page' : undefined}
            onClick={() => onNavigate(item.id)}
          >
            <Icon name={item.icon} />
            <span>{t(item.labelKey)}</span>
            {item.id === 'compatibility' && problemCount > 0 && <span className="nav__badge">{problemCount}</span>}
          </button>
        ))}
      </nav>
    </aside>
  );
}
