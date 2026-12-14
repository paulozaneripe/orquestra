import { Group, Menu, UnstyledButton } from '@mantine/core';
import { IconBrandWindows, IconCheck, IconChevronDown } from '@tabler/icons-react';

import { useLanguageChoice } from '../../hooks/useLanguageChoice';
import { useMessages, type Locale } from '../../i18n';
import { LanguageFlag } from '../atoms/LanguageFlag';
import classes from './LanguageQuickPicker.module.css';

/** Marca a escolha atual sem deslocar o texto das outras opções. */
const checkMark = (isChosen: boolean) => <IconCheck size={14} style={{ visibility: isChosen ? 'visible' : 'hidden' }} />;

/**
 * Troca rápida de idioma no cabeçalho, ao lado do menu de tema: a bandeira do idioma em uso abre os idiomas e, por
 * último, "seguir o Windows". As mesmas opções do seletor das Configurações.
 */
export function LanguageQuickPicker() {
  const m = useMessages();
  const { language, locale, options, isSaving, change } = useLanguageChoice();
  const fixedOptions = options.filter((option) => option.value !== 'system');
  const systemOption = options.find((option) => option.value === 'system');

  return (
    // Sem largura fixa: o menu cresce até caber "Seguir o Windows (...)" numa linha.
    <Menu position="bottom-end" shadow="lg" radius="md" withinPortal styles={{ itemLabel: { whiteSpace: 'nowrap' } }}>
      <Menu.Target>
        <UnstyledButton
          className={`${classes.trigger} no-drag`}
          disabled={isSaving}
          aria-label={m.app.language.label}
          data-testid="language-menu"
        >
          <Group gap={6} wrap="nowrap">
            <LanguageFlag locale={locale} width={20} />
            <IconChevronDown size={14} />
          </Group>
        </UnstyledButton>
      </Menu.Target>
      <Menu.Dropdown className="no-drag" data-testid="language-menu-panel">
        {fixedOptions.map((option) => (
          <Menu.Item
            key={option.value}
            leftSection={<LanguageFlag locale={option.value as Locale} />}
            rightSection={checkMark(language === option.value)}
            onClick={() => change(option.value)}
          >
            {option.label}
          </Menu.Item>
        ))}
        {systemOption && (
          <>
            <Menu.Divider />
            <Menu.Item
              leftSection={<IconBrandWindows size={16} />}
              rightSection={checkMark(language === 'system')}
              onClick={() => change('system')}
            >
              {systemOption.label}
            </Menu.Item>
          </>
        )}
      </Menu.Dropdown>
    </Menu>
  );
}
