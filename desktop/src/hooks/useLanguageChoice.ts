import { useState } from 'react';

import { useLocaleStore, useMessages, type LanguagePreference } from '../i18n';
import { LOCALE_NATIVE_NAMES, LOCALES } from '../i18n/locales';
import { notifyError } from '../utils/notify';

export interface LanguageOption {
  value: LanguagePreference;
  label: string;
}

/**
 * Escolha de idioma compartilhada pelo seletor (Configurações e configuração inicial) e pelo menu do cabeçalho: as
 * opções (seguir o Windows ou um idioma fixo) e a troca, que recarrega a tela no novo idioma.
 */
export function useLanguageChoice() {
  const m = useMessages();
  const language = useLocaleStore((s) => s.language);
  const locale = useLocaleStore((s) => s.locale);
  const systemLocale = useLocaleStore((s) => s.systemLocale);
  const setLanguage = useLocaleStore((s) => s.setLanguage);
  const [isSaving, setIsSaving] = useState(false);

  const options: LanguageOption[] = [
    { value: 'system', label: m.app.language.followSystem(LOCALE_NATIVE_NAMES[systemLocale]) },
    ...LOCALES.map((option) => ({ value: option, label: LOCALE_NATIVE_NAMES[option] })),
  ];

  const change = (value: LanguagePreference) => {
    if (value === language) return;
    setIsSaving(true);
    setLanguage(value).catch((e) => {
      setIsSaving(false);
      notifyError(m.app.language.saveFailed, e);
    });
  };

  return { language, locale, systemLocale, options, isSaving, change };
}
