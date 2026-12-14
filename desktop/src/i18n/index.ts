/**
 * Idioma da interface. Os textos ficam em `i18n/<idioma>/<área>.ts`; o português é a referência e o inglês tem a mesma
 * forma. Componentes usam `useMessages()`; código fora do React (stores, utils) usa `messages()` na hora de montar o
 * texto, nunca no carregamento do módulo (o idioma chega do núcleo depois).
 */
import { create } from 'zustand';

import { coreClient } from '../core/coreClient';
import { en } from './en';
import { INTL_LOCALES, localeFromTag, type LanguagePreference, type Locale } from './locales';
import { ptBR, type Messages } from './pt-BR';

export type { LanguagePreference, Locale } from './locales';
export type { Messages } from './pt-BR';

const DICTIONARIES: Record<Locale, Messages> = { 'pt-BR': ptBR, en };

/** Último idioma efetivo, para a primeira pintura antes de o núcleo responder. */
const LOCALE_CACHE_KEY = 'orquestra.locale';

function cachedLocale(): Locale {
  const cached = localStorage.getItem(LOCALE_CACHE_KEY);
  return cached === 'pt-BR' || cached === 'en' ? cached : localeFromTag(navigator.language);
}

interface LocaleState {
  locale: Locale;
  language: LanguagePreference;
  systemLocale: Locale;
  /** Lê a escolha e o idioma efetivo do núcleo (fonte da verdade). */
  load: () => Promise<void>;
  /** Grava a escolha no núcleo e recarrega a tela: agentes, filas e ferramentas vêm do núcleo no novo idioma. */
  setLanguage: (language: LanguagePreference) => Promise<void>;
}

export const useLocaleStore = create<LocaleState>((set) => ({
  locale: cachedLocale(),
  language: 'system',
  systemLocale: localeFromTag(navigator.language),

  load: async () => {
    const preferences = await coreClient.getPreferences();
    localStorage.setItem(LOCALE_CACHE_KEY, preferences.locale);
    document.documentElement.lang = preferences.locale;
    set({ locale: preferences.locale, language: preferences.language, systemLocale: preferences.systemLocale });
  },

  setLanguage: async (language) => {
    const preferences = await coreClient.setLanguage(language);
    localStorage.setItem(LOCALE_CACHE_KEY, preferences.locale);
    window.location.reload();
  },
}));

/** Textos no idioma em uso, fora do React (montar na hora do uso). */
export const messages = (): Messages => DICTIONARIES[useLocaleStore.getState().locale];

/** Textos no idioma em uso; o componente redesenha quando o idioma chega do núcleo. */
export const useMessages = (): Messages => DICTIONARIES[useLocaleStore((s) => s.locale)];

/** Locale do Intl do idioma em uso (datas e números). */
export const intlLocale = (): string => INTL_LOCALES[useLocaleStore.getState().locale];
