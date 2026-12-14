import { Text, UnstyledButton } from '@mantine/core';
import { IconCheck } from '@tabler/icons-react';

import { useMessages } from '../../i18n';
import type { AppThemeDefinition } from '../../theme/themes';
import { ThemeSwatch } from '../atoms/ThemeSwatch';
import classes from './ThemeOption.module.css';

interface ThemeOptionProps {
  theme: AppThemeDefinition;
  isSelected: boolean;
  onSelect: () => void;
}

/** O ✓ fica sobre a miniatura para que selecionar um tema nunca altere a largura do rótulo (nem o layout). */
export function ThemeOption({ theme, isSelected, onSelect }: ThemeOptionProps) {
  const label = theme.label(useMessages());
  return (
    <UnstyledButton className={classes.option} data-selected={isSelected || undefined} onClick={onSelect}>
      <div className={classes.preview}>
        <ThemeSwatch palette={theme.palette} height={64} />
        {isSelected && (
          <span className={classes.check}>
            <IconCheck size={12} stroke={3} />
          </span>
        )}
      </div>
      <Text size="sm" fw={500} mt={6} truncate="end" title={label}>
        {label}
      </Text>
    </UnstyledButton>
  );
}
