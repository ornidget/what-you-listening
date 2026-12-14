import { useTranslation } from 'react-i18next';
import mascot from '../../assets/ornidget-mascot.png';
import { openProjectPage } from '../../services/tauri.js';

export default function AboutPage({ info }) {
  const { t } = useTranslation();
  return (
    <section className="page">
      <header className="page__header">
        <h1>{t('nav.about')}</h1>
      </header>
      <div className="panel about">
        <img className="about__mascot" src={mascot} alt={t('about.mascotAlt')} width="96" height="96" />
        <div>
          <h2 className="about__name">Ornidget</h2>
          <p className="about__slogan">What you listening?</p>
          {info && (
            <p className="about__meta">
              {t('about.version', {
                version: info.version,
                platform: t(`compat.os.${info.platform}`, { defaultValue: info.platform }),
                arch: info.arch,
              })}
            </p>
          )}
          <p className="about__meta">
            {t('about.createdBy')}{' '}
            <button type="button" className="link" onClick={() => openProjectPage().catch(() => {})}>
              Clovis Junior
            </button>
          </p>
        </div>
      </div>
      <div className="panel">
        <div className="setting">
          <div className="setting__text">
            <h3>{t('about.creditsTitle')}</h3>
            <p>{t('about.credits')}</p>
          </div>
        </div>
      </div>
    </section>
  );
}
