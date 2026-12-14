import { ActionIcon, Group, Popover, SimpleGrid, Text, UnstyledButton } from '@mantine/core';
import { IconPalette, IconSettings } from '@tabler/icons-react';
import { useState } from 'react';

import { useMessages } from '../../i18n';
import { useSettingsStore } from '../../stores/useSettingsStore';
import { useUiStore } from '../../stores/useUiStore';
import { findTheme, THEMES } from '../../theme/themes';
import { ThemeSwatch } from '../atoms/ThemeSwatch';
import classes from './ThemeQuickPicker.module.css';

interface ThemeQuickPickerProps {
  /** Mostra o atalho para a aba Aparência (na configuração inicial não há Configurações para abrir). */
  showsAppearanceLink?: boolean;
}

/**
 * Menu de tema do cabeçalho: só as miniaturas, em grade. O rodapé diz o nome do tema sob o mouse (sem mouse, o do tema
 * atual) e leva à aba Aparência das Configurações, que mostra as mesmas miniaturas em tamanho maior.
 */
export function ThemeQuickPicker({ showsAppearanceLink = true }: ThemeQuickPickerProps) {
  const [isOpen, setIsOpen] = useState(false);
  const [hoveredThemeId, setHoveredThemeId] = useState<string | null>(null);
  const themeId = useSettingsStore((s) => s.themeId);
  const setTheme = useSettingsStore((s) => s.setTheme);
  const openSettings = useUiStore((s) => s.openSettings);
  const m = useMessages();

  // Ao fechar, o rodapé volta ao tema atual na próxima abertura.
  const changeOpen = (open: boolean) => {
    setIsOpen(open);
    if (!open) setHoveredThemeId(null);
  };

  const openAppearance = () => {
    changeOpen(false);
    openSettings('appearance');
  };

  return (
    <Popover opened={isOpen} onChange={changeOpen} position="bottom-end" width={292} shadow="lg" radius="lg" withinPortal>
      <Popover.Target>
        {/* Sem tooltip: o painel abre no clique e já diz o que é. */}
        <ActionIcon
          variant="subtle"
          color="gray"
          size="lg"
          aria-label={m.settings.appearance.themeMenu}
          data-testid="theme-menu"
          onClick={() => changeOpen(!isOpen)}
          className="no-drag"
        >
          <IconPalette size={20} />
        </ActionIcon>
      </Popover.Target>
      <Popover.Dropdown p={10} className="no-drag" data-testid="theme-menu-panel">
        <SimpleGrid cols={4} spacing={6} verticalSpacing={6}>
          {THEMES.map((theme) => (
            <UnstyledButton
              key={theme.id}
              className={classes.option}
              data-selected={theme.id === themeId || undefined}
              onClick={() => setTheme(theme.id)}
              onMouseEnter={() => setHoveredThemeId(theme.id)}
              onMouseLeave={() => setHoveredThemeId(null)}
              onFocus={() => setHoveredThemeId(theme.id)}
              onBlur={() => setHoveredThemeId(null)}
              aria-label={theme.label(m)}
              aria-pressed={theme.id === themeId}
              data-testid={`theme-option-${theme.id}`}
            >
              <ThemeSwatch palette={theme.palette} height={30} isMini />
            </UnstyledButton>
          ))}
        </SimpleGrid>
        <Group justify="space-between" wrap="nowrap" gap="sm" className={classes.footer}>
          <Text size="sm" truncate="end" data-testid="theme-menu-label">
            {findTheme(hoveredThemeId ?? themeId).label(m)}
          </Text>
          {showsAppearanceLink && (
            <UnstyledButton className={classes.settingsLink} onClick={openAppearance} data-testid="theme-menu-appearance">
              <IconSettings size={14} />
              {m.settings.appearance.openAppearance}
            </UnstyledButton>
          )}
        </Group>
      </Popover.Dropdown>
    </Popover>
  );
}
