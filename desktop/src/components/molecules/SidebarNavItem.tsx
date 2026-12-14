import { Group, Text, UnstyledButton } from '@mantine/core';
import type { ReactNode } from 'react';

import classes from './SidebarNavItem.module.css';

interface SidebarNavItemProps {
  icon?: ReactNode;
  label: string;
  isActive?: boolean;
  rightSection?: ReactNode;
  onClick?: () => void;
  testId?: string;
}

export function SidebarNavItem({ icon, label, isActive, rightSection, onClick, testId }: SidebarNavItemProps) {
  return (
    <UnstyledButton className={classes.item} data-active={isActive || undefined} onClick={onClick} data-testid={testId}>
      <Group gap={10} wrap="nowrap" style={{ flex: 1, minWidth: 0 }}>
        {icon}
        <Text size="sm" truncate="end" style={{ flex: 1 }}>
          {label}
        </Text>
      </Group>
      {rightSection}
    </UnstyledButton>
  );
}
