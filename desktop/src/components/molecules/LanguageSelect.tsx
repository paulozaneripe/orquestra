import { Group, Select } from '@mantine/core';
import { IconBrandWindows, IconCheck } from '@tabler/icons-react';

import { useLanguageChoice } from '../../hooks/useLanguageChoice';
import { useMessages, type LanguagePreference, type Locale } from '../../i18n';
import { LanguageFlag } from '../atoms/LanguageFlag';

/** Ícone de cada opção: o do Windows para "seguir o Windows", a bandeira para um idioma fixo. */
function OptionIcon({ value }: { value: LanguagePreference }) {
  return value === 'system' ? <IconBrandWindows size={16} style={{ flexShrink: 0 }} /> : <LanguageFlag locale={value as Locale} />;
}

/**
 * Idioma do app: seguir o Windows ou um fixo, com a bandeira de cada um. Fica nas Configurações (Geral) e no topo da
 * configuração inicial. A troca recarrega a tela no novo idioma.
 */
export function LanguageSelect() {
  const m = useMessages();
  const { language, locale, options, isSaving, change } = useLanguageChoice();

  return (
    <Select
      data={options}
      value={language}
      onChange={(value) => value && change(value as LanguagePreference)}
      allowDeselect={false}
      disabled={isSaving}
      placeholder={isSaving ? m.app.language.reloading : undefined}
      // Com a opção "seguir o Windows" escolhida, a bandeira é a do idioma que ela resolve.
      leftSection={<LanguageFlag locale={locale} />}
      renderOption={({ option, checked }) => (
        <Group gap={10} wrap="nowrap">
          <IconCheck size={14} style={{ visibility: checked ? 'visible' : 'hidden', flexShrink: 0 }} />
          <OptionIcon value={option.value as LanguagePreference} />
          {option.label}
        </Group>
      )}
      maw={320}
      aria-label={m.app.language.label}
      data-testid="language-select"
    />
  );
}
