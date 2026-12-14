import { Menu, Text } from '@mantine/core';
import { IconCheck, IconChevronDown, IconHandStop, IconListCheck, IconPencil, IconShieldOff } from '@tabler/icons-react';
import type { ReactNode } from 'react';

import { permissionModeDescription, permissionModeLabel, permissionModeOptions } from '../../config/chatSettings';
import type { PermissionMode } from '../../core/types';
import { useMessages } from '../../i18n';
import { ControlButton } from '../atoms/ControlButton';

const MODE_ICON: Record<PermissionMode, ReactNode> = {
  ask: <IconHandStop size={15} />,
  acceptEdits: <IconPencil size={15} />,
  plan: <IconListCheck size={15} />,
  bypassPermissions: <IconShieldOff size={15} />,
};

interface PermissionModeMenuProps {
  value: PermissionMode;
  onChange: (mode: PermissionMode) => void;
  /** Neste chat, escrever no GitLab e no YouTrack pede aprovação em qualquer modo (muda a descrição de ignorar permissões). */
  asksBeforePublishing: boolean;
}

/** Modo de permissão do chat: vale para todos os agentes (e LLMs) que atuam nele. */
export function PermissionModeMenu({ value, onChange, asksBeforePublishing }: PermissionModeMenuProps) {
  const m = useMessages();
  const t = m.richContent.permissionModes;
  const label = permissionModeLabel(value, m);
  return (
    <Menu position="top-start" width={300} shadow="lg" withinPortal>
      <Menu.Target>
        <ControlButton testId="permission-mode" aria-label={t.ariaLabel(label)}>
          {MODE_ICON[value]}
          {label}
          <IconChevronDown size={14} />
        </ControlButton>
      </Menu.Target>
      <Menu.Dropdown>
        <Menu.Label>{t.menuLabel}</Menu.Label>
        {permissionModeOptions(m).map((option) => (
          <Menu.Item
            key={option.mode}
            leftSection={MODE_ICON[option.mode]}
            rightSection={option.mode === value ? <IconCheck size={14} /> : null}
            onClick={() => onChange(option.mode)}
            data-testid={`permission-mode-${option.mode}`}
          >
            <Text size="sm">{option.label}</Text>
            <Text size="xs" c="dimmed">
              {permissionModeDescription(option, asksBeforePublishing)}
            </Text>
          </Menu.Item>
        ))}
      </Menu.Dropdown>
    </Menu>
  );
}
