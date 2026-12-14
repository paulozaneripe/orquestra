/** Idiomas do app. As chaves são as mesmas do núcleo (preferences.json e JSON-RPC): contrato, não renomear. */
export type Locale = 'pt-BR' | 'en';

/** Escolha do usuário: seguir o Windows ou um idioma fixo. */
export type LanguagePreference = 'system' | Locale;

export const LOCALES: Locale[] = ['pt-BR', 'en'];

/** Nome de cada idioma escrito nele mesmo (assim aparece no seletor, qualquer que seja o idioma em uso). */
export const LOCALE_NATIVE_NAMES: Record<Locale, string> = { 'pt-BR': 'Português (Brasil)', en: 'English' };

/** Locale do Intl (datas, números) de cada idioma do app. */
export const INTL_LOCALES: Record<Locale, string> = { 'pt-BR': 'pt-BR', en: 'en-US' };

/** Mesma regra do núcleo (Locale::from_system_tag): qualquer português abre em português; o resto, em inglês. */
export const localeFromTag = (tag: string | undefined): Locale => (tag?.trim().toLowerCase().startsWith('pt') ? 'pt-BR' : 'en');
