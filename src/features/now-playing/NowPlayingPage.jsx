import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import EndpointChip from '../../components/EndpointChip.jsx';
import { formatTime, livePosition } from '../../app/format.js';
import { selectAuto, selectManual } from '../../app/selection.js';
import { useMediaState, useServerStatus, useTicker } from '../../hooks/useBackend.js';

const SOURCE_MESSAGE_KEYS = {
  connecting: 'nowPlaying.connecting',
  connection_error: 'nowPlaying.connectionError',
  not_supported: 'nowPlaying.notSupported',
};

/** Capa com troca suave: a anterior só sai quando a nova terminou de carregar. */
function Cover({ url }) {
  const [shown, setShown] = useState(url);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    setFailed(false);
    if (!url) {
      setShown(null);
      return;
    }
    const img = new Image();
    img.onload = () => setShown(url);
    img.onerror = () => setFailed(true);
    img.src = url;
  }, [url]);
  return (
    <div className="cover">
      {shown && !failed ? (
        <img key={shown} className="cover__img" src={shown} alt="" draggable="false" />
      ) : (
        <div className="cover__empty" aria-hidden="true">♪</div>
      )}
    </div>
  );
}

function Equalizer() {
  return (
    <span className="equalizer" aria-hidden="true">
      <span /><span /><span /><span />
    </span>
  );
}

export default function NowPlayingPage({ settings, onChangeSettings, onNavigate }) {
  const { t } = useTranslation();
  const media = useMediaState();
  const server = useServerStatus();
  const playing = media?.status === 'playing';
  const now = useTicker(playing);
  const track = media?.track;
  const position = livePosition(track, media?.status, now);
  const progress = track?.durationMs && position != null ? Math.min(100, (position / track.durationMs) * 100) : 0;

  const ignored = new Set((settings?.selection.ignored ?? []).map((a) => a.id));
  const others = (media?.sessions ?? []).filter((s) => !s.selected && !ignored.has(s.appId));
  const manual = settings?.selection.mode === 'manual';

  return (
    <section className="page">
      <header className="page__header">
        <h1>{t('nav.nowPlaying')}</h1>
        <EndpointChip status={server} />
      </header>

      {manual && settings && (
        <div className="notice">
          <span>
            {t('nowPlaying.pinned')} {media?.selection.reason === 'manual_unavailable' && t('nowPlaying.pinnedClosed')}
          </span>
          <button type="button" className="btn btn--ghost" onClick={() => onChangeSettings(selectAuto(settings))}>
            {t('nowPlaying.backToAuto')}
          </button>
        </div>
      )}

      {media?.hasMedia && track ? (
        <div className="now-playing">
          <Cover url={track.artwork?.url ?? null} />
          <div className="now-playing__info">
            <div className="now-playing__state">
              {playing && <Equalizer />}
              <span>{t(`status.${media.status}`)}</span>
              {media.session?.playerName && <span className="dot-sep">{media.session.playerName}</span>}
            </div>
            <h2 className="now-playing__title" title={track.title ?? undefined}>
              {track.title ?? <span className="missing">{t('nowPlaying.noTitle')}</span>}
            </h2>
            {track.artists.length > 0 && <p className="now-playing__artists">{track.artists.join(', ')}</p>}
            {track.album && <p className="now-playing__album">{track.album}</p>}

            <div className="progress" aria-hidden={track.durationMs == null}>
              <div className="progress__bar">
                <div className="progress__fill" style={{ width: `${progress}%` }} />
              </div>
              <div className="progress__times">
                <span>{formatTime(position)}</span>
                <span>{formatTime(track.durationMs)}</span>
              </div>
            </div>
            <p className="now-playing__reason">{t(`reason.${media.selection.reason}`)}</p>
          </div>
        </div>
      ) : (
        <div className="empty-state">
          <div className="empty-state__art" aria-hidden="true">
            <span /><span /><span /><span /><span />
          </div>
          <h2>{t('nowPlaying.noMedia')}</h2>
          <p>
            {media && media.source.state !== 'connected' && SOURCE_MESSAGE_KEYS[media.source.state]
              ? t(SOURCE_MESSAGE_KEYS[media.source.state])
              : media
                ? t(`reason.${media.selection.reason}`)
                : ''}
          </p>
        </div>
      )}

      {others.length > 0 && (
        <div className="others">
          <div className="others__header">
            <h3>{t('nowPlaying.otherSources')}</h3>
            <button type="button" className="link" onClick={() => onNavigate('sources')}>{t('nowPlaying.manage')}</button>
          </div>
          <ul className="others__list">
            {others.map((s) => (
              <li key={s.id}>
                <button
                  type="button"
                  className="other-source"
                  disabled={!settings}
                  title={t('nowPlaying.useSource')}
                  onClick={() => onChangeSettings(selectManual(settings, s.appId))}
                >
                  <span className={`other-source__dot other-source__dot--${s.status}`} aria-hidden="true" />
                  <span className="other-source__main">
                    <strong>{s.playerName}</strong>
                    <span>
                      {s.title ? `${s.title}${s.artist ? ` — ${s.artist}` : ''}` : s.hasMetadata ? '' : t('nowPlaying.noMetadata')}
                    </span>
                  </span>
                  <span className="other-source__status">{t(`status.${s.status}`)}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
