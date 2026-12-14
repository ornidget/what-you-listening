import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';

import en from '../locales/en.json';
import ptBR from '../locales/pt-BR.json';
import ptPT from '../locales/pt-PT.json';
import esES from '../locales/es-ES.json';
import ja from '../locales/ja.json';
import ko from '../locales/ko.json';

export const LANGUAGES = ['en', 'pt-BR', 'pt-PT', 'es-ES', 'ja', 'ko'];

/** Idioma do sistema → um dos idiomas suportados (inglês como fallback). */
export function detectLanguage(preferred = navigator.languages?.length ? navigator.languages : [navigator.language]) {
  for (const raw of preferred ?? []) {
    const l = String(raw).toLowerCase();
    if (l === 'pt' || l === 'pt-br') return 'pt-BR';
    if (l.startsWith('pt')) return 'pt-PT'; // pt-PT, pt-AO, pt-MZ…
    if (l.startsWith('es')) return 'es-ES';
    if (l.startsWith('ja')) return 'ja';
    if (l.startsWith('ko')) return 'ko';
    if (l.startsWith('en')) return 'en';
  }
  return 'en';
}

i18n.use(initReactI18next).init({
  resources: {
    en: { translation: en },
    'pt-BR': { translation: ptBR },
    'pt-PT': { translation: ptPT },
    'es-ES': { translation: esES },
    ja: { translation: ja },
    ko: { translation: ko },
  },
  lng: detectLanguage(),
  fallbackLng: 'en',
  // As chaves usam pontos (ex.: "nav.sources"); o arquivo é plano.
  keySeparator: false,
  nsSeparator: false,
  interpolation: { escapeValue: false },
  returnNull: false,
});

/** Aplica a preferência (`auto` ou um idioma) e devolve o idioma efetivo. */
export function applyLanguage(setting) {
  const effective = LANGUAGES.includes(setting) ? setting : detectLanguage();
  if (i18n.language !== effective) i18n.changeLanguage(effective);
  document.documentElement.lang = effective;
  return effective;
}

export default i18n;
